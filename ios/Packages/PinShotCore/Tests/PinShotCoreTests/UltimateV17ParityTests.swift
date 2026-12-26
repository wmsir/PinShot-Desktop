import Foundation
import PinShotCore
import XCTest

final class UltimateV17ParityTests: XCTestCase {

    private func makeMinimalVectorPdf() -> Data {
        var s = "%PDF-1.7\n"
        let off1 = s.utf8.count
        s += "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n"
        let off2 = s.utf8.count
        s += "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n"
        let off3 = s.utf8.count
        s += "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>\nendobj\n"
        let stream = "BT /F1 12 Tf 72 720 Td (Original Vector Text) Tj ET"
        let off4 = s.utf8.count
        s += "4 0 obj\n<< /Length \(stream.utf8.count) >>\nstream\n\(stream)\nendstream\nendobj\n"
        let xref = s.utf8.count
        s += "xref\n0 5\n0000000000 65535 f \n"
        s += String(format: "%010d 00000 n \n", off1)
        s += String(format: "%010d 00000 n \n", off2)
        s += String(format: "%010d 00000 n \n", off3)
        s += String(format: "%010d 00000 n \n", off4)
        s += "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n\(xref)\n%%EOF\n"
        return Data(s.utf8)
    }

    func testSevenZipRar5AndEncryptedZipUnlock() throws {
        let payloads: [String: Data] = [
            "01.png": Data("PNG-01".utf8),
            "02.jpg": Data("JPEG-02-CONTENT".utf8)
        ]
        for useLzma2 in [false, true] {
            let sz = PhotoUltimateV17Core.buildSynthetic7zArchive(entries: payloads, useLzma2: useLzma2)
            XCTAssertEqual(PhotoUltimateV17Core.detectArchiveKind(sz), .sevenZ)
            let insp = try PhotoUltimateV17Core.inspectUniversalArchive(sz, archiveName: "book.7z").get()
            XCTAssertEqual(insp.entries.count, 2)
            let ex = try PhotoUltimateV17Core.extract7zEntries(sz).get()
            XCTAssertEqual(ex["01.png"], payloads["01.png"])
            XCTAssertEqual(ex["02.jpg"], payloads["02.jpg"])
        }

        let rar5 = PhotoUltimateV17Core.buildSyntheticRar5Archive(entries: payloads)
        XCTAssertEqual(PhotoUltimateV17Core.detectArchiveKind(rar5), .rar5)
        let rarOut = try PhotoUltimateV17Core.extractRarEntries(rar5).get()
        XCTAssertEqual(rarOut["01.png"], payloads["01.png"])

        let secret: [String: Data] = ["note.txt": Data("PinShot Encrypted Secret".utf8)]
        let zc = PhotoUltimateV17Core.buildEncryptedZipCrypto(entries: secret, password: "Pass123!")
        XCTAssertThrowsError(try PhotoUltimateV17Core.unlockEncryptedZip(zc, password: "Wrong").get())
        let zcOk = try PhotoUltimateV17Core.unlockEncryptedZip(zc, password: "Pass123!").get()
        XCTAssertEqual(zcOk.schemeLabel, "ZipCrypto")
        XCTAssertEqual(zcOk.unlockedEntries["note.txt"], secret["note.txt"])

        let aes = PhotoUltimateV17Core.buildEncryptedWinZipAes256(entries: secret, password: "AesKey#2026")
        XCTAssertThrowsError(try PhotoUltimateV17Core.unlockEncryptedZip(aes, password: "Bad").get())
        let aesOk = try PhotoUltimateV17Core.unlockEncryptedZip(aes, password: "AesKey#2026").get()
        XCTAssertEqual(aesOk.schemeLabel, "WinZip AES-256")
        XCTAssertEqual(aesOk.unlockedEntries["note.txt"], secret["note.txt"])
    }

    func testApngPsdBlendCmykTyShCr3AndDwg() throws {
        let f0 = [UInt8](repeating: 140, count: 4 * 4 * 4)
        var f1 = [UInt8](repeating: 255, count: 4 * 4 * 4)
        f1[0] = 240; f1[1] = 30; f1[2] = 20
        let apng = try PhotoUltimateV17Core.encodeApngRgba(frames: [
            ApngFrameSpecV17(width: 4, height: 4, rgba: f0, delayNum: 100, delayDen: 1000),
            ApngFrameSpecV17(width: 4, height: 4, rgba: f1, delayNum: 150, delayDen: 1000, disposeOp: .background, blendOp: .over)
        ]).get()
        let dec = try PhotoUltimateV17Core.decodeApngRgba(apng).get()
        XCTAssertEqual(dec.frames.count, 2)
        XCTAssertEqual(dec.compositedFrames[1].rgba[0], 240)

        XCTAssertGreaterThanOrEqual(PsdBlendModeV17.allCases.count, 27)
        let mul = PhotoUltimateV17Core.blendPsdPixel(base: (0.5, 0.5, 0.5), src: (0.5, 0.5, 0.5), mode: .multiply)
        XCTAssertEqual(mul.0, 0.25, accuracy: 0.01)
        let rgb = PhotoUltimateV17Core.convertAdobeCmykToSrgb(c: 0, m: 255, y: 255, k: 255)
        XCTAssertEqual(rgb.0, 0)
        XCTAssertEqual(rgb.1, 255)

        var tySh = Data("/EngineDict << /Txt (".utf8)
        tySh.append(contentsOf: [0xFE, 0xFF])
        tySh.append("瞬贴图层文字".data(using: .utf16BigEndian)!)
        tySh.append(Data(") /FontSize 22.0 >>".utf8))
        let txt = PhotoUltimateV17Core.parsePsdTyShBlock(tySh)
        XCTAssertEqual(txt?.text, "瞬贴图层文字")

        let jpegStub = Data([0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xFF, 0xD9])
        var cr3 = Data([0, 0, 0, 16]) + Data("ftypcrx ".utf8) + Data([0, 0, 0, 0])
        let mdatSz = UInt32(8 + jpegStub.count)
        cr3.append(contentsOf: [UInt8((mdatSz >> 24) & 0xFF), UInt8((mdatSz >> 16) & 0xFF), UInt8((mdatSz >> 8) & 0xFF), UInt8(mdatSz & 0xFF)])
        cr3.append(Data("mdat".utf8))
        cr3.append(jpegStub)
        let cr3Info = try PhotoUltimateV17Core.inspectCr3IsoBmff(cr3).get()
        XCTAssertEqual(cr3Info.majorBrand, "crx")
        XCTAssertEqual(cr3Info.embeddedJpegData, jpegStub)

        var dwg = Data(repeating: 0, count: 64)
        dwg.replaceSubrange(0..<6, with: Data("AC1032".utf8))
        let dwgRes = try PhotoUltimateV17Core.parseDwgOrDxfV17(dwg).get()
        XCTAssertTrue(dwgRes.isAc1018OrNewer)

        let dxf = "0\nINSERT\n2\nCHAIR\n8\nFURN\n10\n10\n20\n20\n0\nDIMENSION\n13\n0\n23\n0\n14\n30\n24\n40\n0\nHATCH\n2\nANSI31\n52\n45\n41\n5\n10\n0\n20\n0\n10\n20\n20\n0\n10\n20\n20\n20\n10\n0\n20\n20\n0\nEOF\n"
        let cad = try PhotoUltimateV17Core.parseDwgOrDxfV17(Data(dxf.utf8)).get()
        XCTAssertEqual(cad.inserts.count, 1)
        XCTAssertEqual(cad.dimensions[0].measuredDistance, 50.0, accuracy: 0.01)
        XCTAssertTrue(cad.expandedSegments.contains(where: { $0.sourceKind == "HATCH_FILL" }))
    }

    func testLosslessPdfAcroFormPkcs7TablesFormulaHeaderFooterBoardAndBookReorder() throws {
        let base = makeMinimalVectorPdf()
        let updated = try DocUltimateV17Core.appendLosslessAcroFormUpdate(
            originalPdf: base,
            fields: [IncrementalAcroFieldSpecV17(fieldName: "buyer", value: "Li Si")]
        ).get()
        XCTAssertEqual(updated.prefix(base.count), base)
        XCTAssertTrue(String(data: updated, encoding: .isoLatin1)?.contains("/AcroForm") == true)

        let identity = try DocUltimateV17Core.createSelfSignedSignerIdentity(commonName: "PinShot iOS Signer").get()
        let signed = try DocUltimateV17Core.signPdfWithPkcs7(originalPdf: updated, signer: identity).get()
        let verifyOk = DocUltimateV17Core.verifyPdfDigitalSignature(signed)
        XCTAssertTrue(verifyOk.hasSignature)
        XCTAssertTrue(verifyOk.cryptoVerified)
        XCTAssertTrue(verifyOk.integrityValid)
        XCTAssertEqual(verifyOk.signerName, "PinShot iOS Signer")

        var tampered = [UInt8](signed)
        tampered[20] ^= 0x01
        let verifyBad = DocUltimateV17Core.verifyPdfDigitalSignature(Data(tampered))
        XCTAssertFalse(verifyBad.integrityValid)

        let p1 = [
            PositionedTextBoxV17(text: "项目", left: 0.1, top: 0.1, right: 0.25, bottom: 0.14, pageIndex: 0),
            PositionedTextBoxV17(text: "金额", left: 0.6, top: 0.1, right: 0.8, bottom: 0.14, pageIndex: 0),
            PositionedTextBoxV17(text: "云服务", left: 0.1, top: 0.2, right: 0.25, bottom: 0.24, pageIndex: 0),
            PositionedTextBoxV17(text: "99.5", left: 0.6, top: 0.2, right: 0.8, bottom: 0.24, pageIndex: 0)
        ]
        let p2 = [
            PositionedTextBoxV17(text: "项目", left: 0.1, top: 0.1, right: 0.25, bottom: 0.14, pageIndex: 1),
            PositionedTextBoxV17(text: "金额", left: 0.6, top: 0.1, right: 0.8, bottom: 0.14, pageIndex: 1),
            PositionedTextBoxV17(text: "授权费", left: 0.1, top: 0.2, right: 0.25, bottom: 0.24, pageIndex: 1),
            PositionedTextBoxV17(text: "199.0", left: 0.6, top: 0.2, right: 0.8, bottom: 0.24, pageIndex: 1)
        ]
        let t1 = try XCTUnwrap(DocUltimateV17Core.detectBorderlessThreeLineTables(boxes: p1, pageIndex: 0))
        let t2 = try XCTUnwrap(DocUltimateV17Core.detectBorderlessThreeLineTables(boxes: p2, pageIndex: 1))
        let merged = DocUltimateV17Core.mergeMultiPageContinuationTables([t1, t2])
        XCTAssertEqual(merged.count, 1)
        XCTAssertEqual(merged[0].rows.count, 3)

        let fBoxes = [
            PositionedTextBoxV17(text: "x", left: 0.10, top: 0.40, right: 0.16, bottom: 0.56),
            PositionedTextBoxV17(text: "2", left: 0.17, top: 0.34, right: 0.21, bottom: 0.44),
            PositionedTextBoxV17(text: "a", left: 0.40, top: 0.32, right: 0.46, bottom: 0.42),
            PositionedTextBoxV17(text: "—", left: 0.36, top: 0.45, right: 0.52, bottom: 0.47),
            PositionedTextBoxV17(text: "b", left: 0.40, top: 0.50, right: 0.46, bottom: 0.60)
        ]
        let fRes = DocUltimateV17Core.recognizeHandwrittenFormulaTopology(fBoxes)
        XCTAssertTrue(fRes.latex.contains("x^{2}"))
        XCTAssertTrue(fRes.latex.contains("\\frac{a}{b}"))

        let docx = DocUltimateV17Core.buildDocxWithHeaderFooter(
            title: "年度报告",
            pagesLines: [["瞬贴报告", "正文一", "第 1 页"], ["瞬贴报告", "正文二", "第 2 页"]]
        )
        let docxInsp = try PhotoUltimateV17Core.inspectUniversalArchive(docx, archiveName: "out.docx").get()
        let entryPaths = Set(docxInsp.entries.map(\.path))
        XCTAssertTrue(entryPaths.contains("word/header1.xml"))
        XCTAssertTrue(entryPaths.contains("word/footer1.xml"))

        let dark = RgbaBufferV17(rgba: [UInt8](repeating: 25, count: 4 * 4 * 4), width: 4, height: 4)
        let slide = DocUltimateV17Core.purifyBoardCapture(dark, ocrLines: ["线性代数", "特征值分解"])
        XCTAssertEqual(slide.detectedMode, .darkBlackboard)
        XCTAssertGreaterThanOrEqual(slide.purifiedRgba.rgba[0], 240)
        XCTAssertGreaterThan(DocUltimateV17Core.buildPurifiedBoardPptx(slides: [slide]).count, 200)

        let reorder = DocUltimateV17Core.reorderScannedBookPages(["内容\n第 4 页", "序言\nii", "开始\n第 1 页", "续\n第 2 页"])
        XCTAssertEqual(reorder.orderedOriginalIndices, [1, 2, 3, 0])
        XCTAssertEqual(reorder.missingPageNumbers, [3])
    }

    func testCloudVaultChunkingKaraokeDspAudioTagsPgsAndHdrToneMapping() {
        let big = Data(repeating: 0x5A, count: pinShotVaultChunkSizeBytes + 128 * 1024)
        let plan = CloudVaultAndKaraokeV17Core.planChunkedUpload(fileName: "big.pdf", data: big)
        XCTAssertEqual(plan.chunks.count, 2)
        XCTAssertEqual(plan.fileSha256Hex.count, 64)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.computeRemainingChunks(plan: plan, uploadedIndices: [0]).count, 1)

        let versions = (1...7).map { VaultVersionItemV17(versionId: "v\($0)", versionNumber: $0, sizeBytes: 100, sha256: "h", createdAtMs: Int64($0)) }
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.pruneToMaxFiveVersions(versions).count, 5)

        var pcm = [Int16](repeating: 0, count: 4000)
        for s in 0..<2000 {
            let v = Int16(sin(2.0 * .pi * 1000.0 * Double(s) / 44_100.0) * 18_000.0)
            pcm[s * 2] = v; pcm[s * 2 + 1] = v
        }
        let acc = CloudVaultAndKaraokeV17Core.processStereoPcm16(interleaved: pcm, mode: .karaokeAccompaniment, strength: 0.95)
        let e0 = pcm.dropFirst(400).map { abs(Int($0)) }.reduce(0, +)
        let e1 = acc.dropFirst(400).map { abs(Int($0)) }.reduce(0, +)
        XCTAssertLessThan(Double(e1), Double(e0) * 0.25)

        let lines = CloudVaultAndKaraokeV17Core.parseEnhancedKaraokeLyrics("[00:01.00]<00:01.00>Pin<00:01.50>Shot<00:02.00>Go")
        XCTAssertEqual(lines.count, 1)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.adjustLyricsOffsetMs(0, deltaStepsOf100Ms: -2), -200)
        let sweep = CloudVaultAndKaraokeV17Core.evaluateKaraokeSweep(lines: lines, positionMs: 1550, offsetMs: 0)
        XCTAssertEqual(sweep.activeWordIndex, 1)

        let tags = AudioMetadataTagsV17(format: "MP3", title: "星海", artist: "瞬贴", album: "专辑", year: "2026", lyrics: "[00:01.00]歌词")
        let mp3 = CloudVaultAndKaraokeV17Core.writeAudioTags(Data([0xFF, 0xFB, 0x90, 0x00]), tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(mp3).lyrics, "[00:01.00]歌词")

        let flac = CloudVaultAndKaraokeV17Core.writeAudioTags(Data([0x66, 0x4C, 0x61, 0x43, 0x80, 0, 0, 4, 1, 2, 3, 4]), tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(flac).artist, "瞬贴")

        let m4a = CloudVaultAndKaraokeV17Core.writeAudioTags(Data([0, 0, 0, 12]) + Data("ftypM4A ".utf8), tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(m4a).album, "专辑")

        let sup = CloudVaultAndKaraokeV17Core.buildSyntheticSupPacket(ptsMs: 2500, width: 12, height: 4)
        let pgs = CloudVaultAndKaraokeV17Core.parsePgsSupStream(sup)
        XCTAssertEqual(pgs.count, 1)
        XCTAssertEqual(pgs[0].ptsMs, 2500)

        let lut = CloudVaultAndKaraokeV17Core.buildToneMappingLut1D(transfer: .hdr10Pq, curve: .acesFilmic)
        XCTAssertEqual(lut.count, 256)
        XCTAssertGreaterThan(lut[180], lut[90])
    }
}
