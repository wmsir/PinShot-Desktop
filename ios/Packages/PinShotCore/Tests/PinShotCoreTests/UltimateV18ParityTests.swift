import Foundation
import PinShotCore
import XCTest

final class UltimateV18ParityTests: XCTestCase {

    // MARK: - #18 Multi-Cloud Sources, OAuth PKCE & Emby/Jellyfin Download URLs

    func testCloudSourceKindsOAuthAndRestCodecsV18() throws {
        let newKinds: [MediaSourceKind] = [.quarkDrive, .tianyiCloud, .drive115, .googleDrive, .dropbox]
        let decoder = JSONDecoder()
        let encoder = JSONEncoder()
        for kind in newKinds {
            XCTAssertTrue(kind.supportsDocCloudBrowse)
            let encoded = try encoder.encode(kind)
            XCTAssertEqual(try decoder.decode(MediaSourceKind.self, from: encoded), kind)
            let oauth = try XCTUnwrap(CloudOAuthProvider.from(sourceKind: kind))
            let authURL = CloudOAuthPkceCodec.buildAuthorizationURL(
                provider: oauth,
                clientId: "cid_test",
                state: "st_123",
                codeChallenge: "ch_abc"
            )
            XCTAssertNotNil(authURL)
            XCTAssertNotNil(CloudOAuthPkceCodec.buildTokenExchangeRequest(
                provider: oauth, clientId: "cid_test", code: "code1", codeVerifier: "ver1"
            ))
            XCTAssertNotNil(CloudOAuthPkceCodec.buildTokenRefreshRequest(
                provider: oauth, clientId: "cid_test", refreshToken: "ref1"
            ))
        }

        // All sources including SMB / Emby / Jellyfin now allow document browse & download
        XCTAssertTrue(MediaSourceKind.smb.supportsDocCloudBrowse)
        XCTAssertTrue(MediaSourceKind.emby.supportsDocCloudBrowse)
        XCTAssertTrue(MediaSourceKind.jellyfin.supportsDocCloudBrowse)

        let embyDl = try XCTUnwrap(MediaSourceScraper.buildEmbyDownloadURL(
            baseEndpoint: "https://media.example.com",
            itemId: "item_42",
            apiKey: "secret_key"
        ))
        XCTAssertTrue(embyDl.absoluteString.contains("/Items/item_42/Download"))
        XCTAssertTrue(embyDl.absoluteString.contains("api_key=secret_key"))

        let gdJson = Data(#"{"files":[{"id":"f1","name":"plan.pdf","mimeType":"application/pdf","size":"2048"}]}"#.utf8)
        let gdItems = try DocUltimateV18Core.parseGoogleDriveFilesJSON(gdJson, sourceId: "s1", currentDir: "/").get()
        XCTAssertEqual(gdItems.count, 1)
        XCTAssertEqual(gdItems[0].remoteFileId, "f1")

        let dbxJson = Data(#"{"entries":[{".tag":"file","name":"notes.docx","path_display":"/notes.docx","id":"id:123","size":512}]}"#.utf8)
        let dbxItems = try DocUltimateV18Core.parseDropboxListFolderJSON(dbxJson, sourceId: "s2", currentDir: "/").get()
        XCTAssertEqual(dbxItems.count, 1)
        XCTAssertEqual(dbxItems[0].name, "notes.docx")

        let qkJson = Data(#"{"data":{"list":[{"fid":"q1","file_name":"budget.xlsx","dir":false,"size":4096}]}}"#.utf8)
        let qkItems = try DocUltimateV18Core.parseQuarkListJSON(qkJson, sourceId: "s3", currentDir: "/").get()
        XCTAssertEqual(qkItems.first?.remoteFileId, "q1")

        let tyJson = Data(#"{"fileListAO":{"folderList":[{"id":"d1","name":"Docs"}],"fileList":[{"id":"f9","name":"a.pdf","size":100}]}}"#.utf8)
        let tyItems = try DocUltimateV18Core.parseTianyiListJSON(tyJson, sourceId: "s4", currentDir: "/").get()
        XCTAssertEqual(tyItems.count, 2)

        let p115Json = Data(#"{"data":[{"fid":"100","fn":"spec.pptx","pc":"pick123","fs":8192}]}"#.utf8)
        let p115Items = try DocUltimateV18Core.parse115ListJSON(p115Json, sourceId: "s5", currentDir: "/").get()
        XCTAssertEqual(p115Items.first?.remoteFileId, "pick123")
    }

    // MARK: - #11 Modern PDF 1.6/1.7/2.0 Password Unlock (V=4 AES-128, V=5 R=6 AES-256, Inline /Encrypt)

    func testModernPdfUnlockV4Aes128AndV5R6Aes256AndInlineEncrypt() throws {
        let pdfV4 = DocUltimateV18Core.buildSyntheticEncryptedPdfV18(
            text: "Confidential V4 AES-128",
            password: "PassV4!",
            useAes256R6: false,
            inlineEncryptDict: true
        )
        let infoV4 = try XCTUnwrap(DocUltimateV18Core.inspectPdfEncryptionV18(pdfV4))
        XCTAssertEqual(infoV4.version, 4)
        XCTAssertEqual(infoV4.cipher, .aes128)
        XCTAssertTrue(infoV4.isInlineEncryptDict)
        XCTAssertThrowsError(try DocUltimateV18Core.unlockModernPdfV18(pdfV4, password: "Wrong").get())
        let unlockedV4 = try DocUltimateV18Core.unlockModernPdfV18(pdfV4, password: "PassV4!").get()
        XCTAssertEqual(unlockedV4.decryptedObjectCount, 1)
        XCTAssertTrue(String(data: unlockedV4.decryptedPdfData, encoding: .isoLatin1)?.contains("Confidential V4 AES-128") == true)

        let pdfV5 = DocUltimateV18Core.buildSyntheticEncryptedPdfV18(
            text: "PDF 2.0 AES-256 R6 Payload",
            password: "SecretR6#2026",
            useAes256R6: true,
            inlineEncryptDict: false
        )
        let infoV5 = try XCTUnwrap(DocUltimateV18Core.inspectPdfEncryptionV18(pdfV5))
        XCTAssertEqual(infoV5.version, 5)
        XCTAssertEqual(infoV5.revision, 6)
        XCTAssertEqual(infoV5.cipher, .aes256R6)
        let unlockedV5 = try DocUltimateV18Core.unlockModernPdfV18(pdfV5, password: "SecretR6#2026").get()
        XCTAssertTrue(String(data: unlockedV5.decryptedPdfData, encoding: .isoLatin1)?.contains("PDF 2.0 AES-256 R6 Payload") == true)
    }

    // MARK: - #12 Lossless Incremental AcroForm Update for XRef-Stream (PDF 1.5+) & Encrypted PDFs

    func testXRefStreamAndEncryptedLosslessAcroFormUpdate() throws {
        let xrefPdf = DocUltimateV18Core.buildSyntheticXRefStreamPdfV18(sampleText: "XRef Stream Base")
        let offsets = DocUltimateV18Core.decodePdfXRefStreamOffsetsV18(xrefPdf)
        XCTAssertNotNil(offsets[1])
        XCTAssertNotNil(offsets[4])

        let updated = try DocUltimateV18Core.appendLosslessAcroFormUpdateV18(
            originalPdf: xrefPdf,
            fields: [IncrementalAcroFieldSpecV17(fieldName: "contract_no", value: "HT-2026-001")]
        ).get()
        XCTAssertEqual(updated.prefix(xrefPdf.count), xrefPdf)
        let updatedStr = String(data: updated, encoding: .isoLatin1) ?? ""
        XCTAssertTrue(updatedStr.contains("/Type /XRef"))
        XCTAssertTrue(updatedStr.contains("/Prev "))
        XCTAssertTrue(updatedStr.contains("HT-2026-001"))

        let encPdf = DocUltimateV18Core.buildSyntheticEncryptedPdfV18(
            text: "Encrypted Form",
            password: "FormPass",
            useAes256R6: false
        )
        let encFilled = try DocUltimateV18Core.appendLosslessAcroFormUpdateV18(
            originalPdf: encPdf,
            fields: [IncrementalAcroFieldSpecV17(fieldName: "signer", value: "Wang")],
            password: "FormPass"
        ).get()
        XCTAssertEqual(encFilled.prefix(encPdf.count), encPdf)
        XCTAssertTrue(encFilled.count > encPdf.count)
    }

    // MARK: - #13 Legacy Binary Office (OLE2/CFB), RTF, EPUB, HTML <-> PDF Bidirectional Converter

    func testOle2CfbLegacyOfficeRtfEpubHtmlBidirectionalConversion() throws {
        // Synthetic OLE2/CFB .doc
        let docCfb = DocUltimateV18Core.buildSyntheticOle2CfbV18(streams: [
            ("WordDocument", "PinShot Legacy Word Paragraph\nSecond Line".data(using: .utf16LittleEndian)!)
        ])
        let docPdf = try DocUltimateV18Core.convertDocumentToPdfV18(data: docCfb, fileName: "legacy.doc").get()
        XCTAssertTrue(String(data: docPdf.prefix(8), encoding: .ascii)?.hasPrefix("%PDF-") == true)

        // Synthetic OLE2/CFB .ppt with TextCharsAtom (0x0FA0)
        let txtUtf16 = "Slide One Title".data(using: .utf16LittleEndian)!
        var pptStream = Data([0x00, 0x00, 0xA0, 0x0F])
        let len32 = UInt32(txtUtf16.count)
        pptStream.append(contentsOf: [UInt8(len32 & 0xFF), UInt8((len32 >> 8) & 0xFF), UInt8((len32 >> 16) & 0xFF), UInt8((len32 >> 24) & 0xFF)])
        pptStream.append(txtUtf16)
        let pptCfb = DocUltimateV18Core.buildSyntheticOle2CfbV18(streams: [("PowerPoint Document", pptStream)])
        let slides = try DocUltimateV18Core.extractLegacyPptOrDpsSlidesV18(pptCfb).get()
        XCTAssertEqual(slides.first?.first, "Slide One Title")

        // RTF -> PDF & PDF -> RTF / HTML / EPUB round-trip
        let rtfIn = Data(#"{\rtf1\ansi{\fonttbl{\f0 Arial;}}Hello \u30636?World\par Line Two}"#.utf8)
        let rtfParas = DocUltimateV18Core.parseRtfToParagraphsV18(rtfIn)
        XCTAssertEqual(rtfParas.count, 2)
        let rtfPdf = try DocUltimateV18Core.convertDocumentToPdfV18(data: rtfIn, fileName: "note.rtf").get()

        let htmlOut = try DocUltimateV18Core.convertPdfToRichDocV18(pdfData: rtfPdf, targetFormat: .html, title: "TestHTML").get()
        XCTAssertTrue(String(data: htmlOut, encoding: .utf8)?.contains("<!DOCTYPE html>") == true)

        let rtfOut = try DocUltimateV18Core.convertPdfToRichDocV18(pdfData: rtfPdf, targetFormat: .rtf, title: "TestRTF").get()
        XCTAssertTrue(String(data: rtfOut, encoding: .utf8)?.hasPrefix("{\\rtf1") == true)

        let epubOut = try DocUltimateV18Core.convertPdfToRichDocV18(pdfData: rtfPdf, targetFormat: .epub, title: "TestEPUB").get()
        let epubChapters = try DocUltimateV18Core.extractEpubChaptersV18(epubOut).get()
        XCTAssertFalse(epubChapters.isEmpty)
    }

    // MARK: - #14 ECDSA P-256/P-384, Guomi SM2 + SM3 Seal & Legacy .p12 PBES1 (3DES/RC2)

    func testSm3Sm2EcdsaP384SealsAndLegacyP12Pbes1Decryption() throws {
        // Standard GB/T 32905-2016 SM3 vector for "abc"
        let sm3Abc = GuomiSm2Sm3CoreV18.sm3Hex(Data("abc".utf8))
        XCTAssertEqual(sm3Abc, "66c7f0f462eeedd9d1f2d46bdc10e4e24167c4875cf2f7a2297da02b8f4ba8e0")

        let basePdf = DocUltimateV18Core.buildVectorTextPdfV18(title: "Contract", pages: [["Agreement Body"]])
        for alg in PdfSignAlgorithmV18.allCases {
            let id = DocUltimateV18Core.createSealSignerIdentityV18(algorithm: alg, commonName: "PinShot \(alg.rawValue)")
            let signed = try DocUltimateV18Core.signPdfSealV18(originalPdf: basePdf, signer: id).get()
            let verified = DocUltimateV18Core.verifyPdfSealV18(signed)
            XCTAssertTrue(verified.hasSignature)
            XCTAssertTrue(verified.cryptoVerified, "Failed verify for \(alg.rawValue)")
            XCTAssertTrue(verified.integrityValid)
            XCTAssertEqual(verified.algorithm, alg)

            var tampered = [UInt8](signed)
            tampered[15] ^= 0x01
            XCTAssertFalse(DocUltimateV18Core.verifyPdfSealV18(Data(tampered)).integrityValid)
        }

        // Legacy PKCS#12 PBES1 (3DES, 128-bit RC2, 40-bit RC2) & PBES2 (DES-EDE3-CBC)
        let secretKey = Data("PRIVATE-KEY-MATERIAL-PKCS8".utf8)
        let salt = Data([0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88])
        for cipher in LegacyP12CipherV18.allCases {
            let enc = DocUltimateV18Core.encryptLegacyP12PayloadV18(
                plaintext: secretKey, password: "P12Pass!", salt: salt, iterations: 128, cipher: cipher
            )
            let dec = try DocUltimateV18Core.decryptLegacyP12PayloadV18(
                ciphertext: enc.ciphertext, password: "P12Pass!", salt: salt, iterations: 128, cipher: cipher, explicitIv: enc.iv
            ).get()
            XCTAssertEqual(dec, secretKey, "Mismatch for \(cipher.rawValue)")
        }
    }

    // MARK: - #15 Book Curve Mesh Dewarp, Edge Finger Removal & #16 Multi-Table .xlsx Merge

    func testBookDewarpFingerRemovalAndMultiTableXlsxMerge() throws {
        let w = 24, h = 24
        var rgba = [UInt8](repeating: 245, count: w * h * 4)
        for i in 0..<(w * h) { rgba[i * 4 + 3] = 255 }
        // Place skin-tone finger intrusion along left margin (x = 0..2, y = 8..15)
        for y in 8..<16 {
            for x in 0..<3 {
                let o = (y * w + x) * 4
                rgba[o] = 215; rgba[o + 1] = 158; rgba[o + 2] = 122; rgba[o + 3] = 255
            }
        }
        let buf = RgbaBufferV17(rgba: rgba, width: w, height: h)
        let dewarp = DocUltimateV18Core.dewarpCurvedBookPageV18(buf, curvatureHintPx: 4.0)
        XCTAssertTrue(dewarp.flattened)
        XCTAssertEqual(dewarp.dewarped.width, w)

        let fingerRes = DocUltimateV18Core.removeEdgeFingersV18(buf, marginRatio: 0.20)
        XCTAssertGreaterThan(fingerRes.detectedFingerPixels, 10)
        XCTAssertGreaterThanOrEqual(fingerRes.removedRegionsCount, 1)
        // Finger pixel at (0, 10) should be inpainted near bright paper (>210 G/B)
        let healedO = (10 * w + 0) * 4
        XCTAssertGreaterThan(fingerRes.cleaned.rgba[healedO + 2], 180)

        let t1 = NamedTableInputV18(sheetName: "一月", rows: [["科目", "金额"], ["云服务", "100"]])
        let t2 = NamedTableInputV18(sheetName: "二月", rows: [["科目", "金额"], ["存储", "200"]])
        let multiSheet = try DocUltimateV18Core.exportMergedTablesToXlsxV18(tables: [t1, t2], mode: .multiSheet).get()
        let msInsp = try PhotoUltimateV17Core.inspectUniversalArchive(multiSheet, archiveName: "multi.xlsx").get()
        let msPaths = Set(msInsp.entries.map(\.path))
        XCTAssertTrue(msPaths.contains("xl/worksheets/sheet1.xml"))
        XCTAssertTrue(msPaths.contains("xl/worksheets/sheet2.xml"))

        let appended = try DocUltimateV18Core.exportMergedTablesToXlsxV18(tables: [t1, t2], mode: .appendSameHeader).get()
        let apInsp = try PhotoUltimateV17Core.inspectUniversalArchive(appended, archiveName: "append.xlsx").get()
        XCTAssertEqual(apInsp.entries.filter { $0.path.hasPrefix("xl/worksheets/sheet") }.count, 1)
    }

    // MARK: - #5, #6, #7, #8, #9, #10 Photo Ultimate v1.18

    func testPhotoV18FormatsLosslessHdrArchivesGridAndCad() throws {
        // #5 Multi-page TIFF & Multi-size ICO pack/unpack
        let red = RgbaBufferV17(rgba: [UInt8](repeating: 200, count: 8 * 8 * 4), width: 8, height: 8)
        let blue = RgbaBufferV17(rgba: [UInt8](repeating: 100, count: 8 * 8 * 4), width: 8, height: 8)
        let tiff = PhotoUltimateV18Core.buildSyntheticMultiPageTiffV18(pages: [red, blue])
        let unpackedTiff = try PhotoUltimateV18Core.unpackMultiPageTiffV18(tiff).get()
        XCTAssertEqual(unpackedTiff.frames.count, 2)

        let icoData = try PhotoUltimateV18Core.packMultiSizeIcoV18(rgba: red, sizes: [16, 32, 64, 256]).get()
        let unpackedIco = try PhotoUltimateV18Core.unpackIcoOrCurV18(icoData).get()
        XCTAssertEqual(unpackedIco.frames.count, 4)
        XCTAssertEqual(unpackedIco.frames.last?.width, 256)

        // #6 Lossless Rotate, Strip Privacy & Timestamp Edit across PNG / WebP / TIFF / HEIC
        let png = PhotoUltimateV18Core.encodeRgbaToPngV18(red)
        let stampedPng = try PhotoUltimateV18Core.editCaptureTimestampLosslessV18(png, exifDateTime: "2026:08:18 12:00:00").get()
        XCTAssertTrue(String(data: stampedPng, encoding: .isoLatin1)?.contains("2026:08:18 12:00:00") == true)
        let cleanPng = try PhotoUltimateV18Core.stripPrivacyMetadataLosslessV18(stampedPng).get()
        XCTAssertFalse(String(data: cleanPng, encoding: .isoLatin1)?.contains("eXIf") == true)

        var webpStub = Data("RIFF".utf8)
        webpStub.append(contentsOf: [20, 0, 0, 0])
        webpStub.append(Data("WEBPVP8 ".utf8))
        webpStub.append(contentsOf: [8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8])
        let rotWebp = try PhotoUltimateV18Core.applyLosslessOrientationV18(webpStub, rotateClockwiseDegrees: 90).get()
        XCTAssertTrue(String(data: rotWebp, encoding: .isoLatin1)?.contains("EXIF") == true)
        let stripWebp = try PhotoUltimateV18Core.stripPrivacyMetadataLosslessV18(rotWebp).get()
        XCTAssertFalse(String(data: stripWebp, encoding: .isoLatin1)?.contains("EXIF") == true)

        let rotTiff = try PhotoUltimateV18Core.applyLosslessOrientationV18(tiff, rotateClockwiseDegrees: 90).get()
        XCTAssertEqual(PhotoUltimateV18Core.detectLosslessFormatV18(rotTiff), .tiff)

        let heicStub = Data([0, 0, 0, 16]) + Data("ftypheic".utf8) + Data([0, 0, 0, 0])
        let rotHeic = try PhotoUltimateV18Core.applyLosslessOrientationV18(heicStub, rotateClockwiseDegrees: 90).get()
        XCTAssertTrue(String(data: rotHeic, encoding: .isoLatin1)?.contains("irot") == true)

        // #7 32-bit Float HDR PSD & OpenEXR PXR24 / B44A / DWAA
        let hdrPsd = PhotoUltimateV18Core.buildSynthetic32BitHdrPsdV18(width: 4, height: 4, rgbFloat: (2.0, 1.0, 0.5))
        let decPsd = try PhotoUltimateV18Core.decodeHdr32BitPsdOrPsbV18(hdrPsd).get()
        XCTAssertEqual(decPsd.bitDepth, 32)
        XCTAssertGreaterThan(decPsd.toneMappedSrgb.rgba[0], decPsd.toneMappedSrgb.rgba[2])

        for mode in [UInt8(5), UInt8(7), UInt8(8)] {
            let exr = PhotoUltimateV18Core.buildSyntheticExrV18(width: 4, height: 4, compression: mode, rgb: (1.5, 0.8, 0.2))
            let decExr = try PhotoUltimateV18Core.decodeOpenExrV18(exr).get()
            XCTAssertEqual(decExr.width, 4)
            XCTAssertGreaterThan(decExr.toneMappedSrgb.rgba[0], decExr.toneMappedSrgb.rgba[2])
        }

        // #8 Extended Archive Direct Reader (Zstd, BCJ, TAR, TAR.GZ, TAR.ZST)
        let zstdFrame = ExtendedArchiveDecoderV18.buildSyntheticZstdRawFrame(Data("Zstd Image Data".utf8))
        let zstdOut = try ExtendedArchiveDecoderV18.decodeZstd(zstdFrame).get()
        XCTAssertEqual(zstdOut, Data("Zstd Image Data".utf8))

        let x86Code = Data([0x90, 0xE8, 0x10, 0x00, 0x00, 0x00, 0xC3])
        let bcjFwd = ExtendedArchiveDecoderV18.applyX86BcjForwardFilterV18(x86Code)
        XCTAssertEqual(ExtendedArchiveDecoderV18.applyX86BcjInverseFilterV18(bcjFwd), x86Code)

        let tar = ExtendedArchiveDecoderV18.buildSyntheticTarV18(entries: [("page1.png", png)])
        let tarImgs = try ExtendedArchiveDecoderV18.readExtendedImageArchiveV18(tar, fileName: "comic.tar").get()
        XCTAssertEqual(tarImgs.count, 1)
        let tgz = ExtendedArchiveDecoderV18.buildSyntheticGzipV18(tar)
        let tgzImgs = try ExtendedArchiveDecoderV18.readExtendedImageArchiveV18(tgz, fileName: "comic.tar.gz").get()
        XCTAssertEqual(tgzImgs.count, 1)

        // #9 Custom N×M Grid Slicing & Smart Seam-Aware Long-Image Auto-Paging Cutter
        let gridImg = RgbaBufferV17(rgba: [UInt8](repeating: 220, count: 40 * 40 * 4), width: 40, height: 40)
        let gridRes = PhotoUltimateV18Core.sliceCustomGridV18(
            rgba: gridImg,
            config: CustomGridSliceConfigV18(rows: 4, cols: 5, cornerRadiusPx: 4, outerPaddingPx: 6, gapPx: 4)
        )
        XCTAssertEqual(gridRes.tiles.count, 20)
        XCTAssertGreaterThan(gridRes.posterFrame.width, 40)

        let tallImg = RgbaBufferV17(rgba: [UInt8](repeating: 250, count: 20 * 120 * 4), width: 20, height: 120)
        let longRes = PhotoUltimateV18Core.sliceLongImageSmartPagesV18(rgba: tallImg, aspect: .ratio3x4)
        XCTAssertGreaterThanOrEqual(longRes.pages.count, 3)

        // #10 CAD Multi-Layout Tabs & Lossless Vector SVG/PDF Export
        let dxf = """
        0
        SECTION
        2
        ENTITIES
        0
        LINE
        8
        WALLS
        67
        0
        410
        Model
        10
        0
        20
        0
        11
        100
        21
        50
        0
        LINE
        8
        TITLE
        67
        1
        410
        Layout1
        10
        0
        20
        0
        11
        80
        21
        20
        0
        ENDSEC
        0
        EOF
        """
        let cadEnh = try PhotoUltimateV18Core.parseCadWithLayoutsV18(Data(dxf.utf8)).get()
        XCTAssertEqual(cadEnh.layouts.count, 2)
        let svg = PhotoUltimateV18Core.exportCadToSvgV18(scene: cadEnh, activeLayout: "Model", visibleLayers: ["WALLS"])
        XCTAssertTrue(svg.contains("<svg") && svg.contains("<line"))
        let cadPdf = PhotoUltimateV18Core.exportCadToVectorPdfV18(scene: cadEnh, activeLayout: "Model", visibleLayers: ["WALLS"])
        XCTAssertTrue(String(data: cadPdf, encoding: .isoLatin1)?.hasPrefix("%PDF-1.4") == true)
    }

    // MARK: - #17, #19, #21 Cloud Vault Whitelist, Collection Share API & Multi-Format Audio

    func testVaultWhitelistCollectionShareAndMultiFormatAudioV18() throws {
        XCTAssertTrue(CloudVaultAndKaraokeV17Core.isVaultExtensionAllowedV18("design.psd"))
        XCTAssertTrue(CloudVaultAndKaraokeV17Core.isVaultExtensionAllowedV18("plan.dwg"))
        XCTAssertTrue(CloudVaultAndKaraokeV17Core.isVaultExtensionAllowedV18("book.epub"))
        XCTAssertTrue(CloudVaultAndKaraokeV17Core.isVaultExtensionAllowedV18("audio.opus"))
        XCTAssertFalse(CloudVaultAndKaraokeV17Core.isVaultExtensionAllowedV18("script.exe"))

        let req = try XCTUnwrap(CloudVaultAndKaraokeV17Core.buildCreateCollectionShareRequest(
            accessToken: "tok_abc",
            spec: VaultCollectionShareSpecV18(folderPath: "/Contracts", title: "Q3", password: "8888", expiresInHours: 48)
        ))
        XCTAssertEqual(req.httpMethod, "POST")
        XCTAssertTrue(req.url?.absoluteString.hasSuffix("/api/v1/vault/collections/share") == true)

        let shareRespJson = Data(#"{"shareId":"col_99","shareUrl":"https://fwpt.cn/pinshot-vault.html?collection=col_99","hasPassword":true,"expiresAt":1999999999,"itemCount":4}"#.utf8)
        let parsedShare = try CloudVaultAndKaraokeV17Core.parseCollectionShareResponse(shareRespJson).get()
        XCTAssertEqual(parsedShare.shareId, "col_99")
        XCTAssertEqual(parsedShare.itemCount, 4)

        let zipURL = try XCTUnwrap(CloudVaultAndKaraokeV17Core.buildCollectionArchiveZipURL(shareId: "col_99", unlockToken: "utok"))
        XCTAssertTrue(zipURL.absoluteString.contains("/collections/col_99/archive.zip?token=utok"))

        // #21 Multi-format WAV (8/16/24/32-bit PCM & 32-bit Float) Vocal Isolation
        let toneSamples: [(Double, Double)] = (0..<1200).map { i in
            let v = sin(2.0 * .pi * 1000.0 * Double(i) / 44_100.0) * 0.6
            return (v, v)
        }
        for (bits, isFloat, ext) in [(8, false, false), (16, false, false), (24, false, false), (32, false, false), (32, true, true)] {
            let wav = CloudVaultAndKaraokeV17Core.buildSyntheticWavV18(
                stereoSamples: toneSamples, bitsPerSample: bits, asFloat: isFloat, extensible: ext
            )
            let iso = try CloudVaultAndKaraokeV17Core.isolateVocalsFromWavDataV18(wav, mode: .karaokeAccompaniment, strength: 0.95).get()
            XCTAssertGreaterThan(iso.count, 44)
        }

        // #21 Offline Audio Tag & LRC Lyrics Writer across .ogg, .opus, .wav, .ape, .wv
        let tags = AudioMetadataTagsV17(format: "OGG", title: "青花瓷", artist: "瞬贴乐队", album: "测试专辑", year: "2026", lyrics: "[00:02.00]天青色等烟雨")
        let ogg = CloudVaultAndKaraokeV17Core.writeAudioTags(CloudVaultAndKaraokeV17Core.buildSyntheticOggOrOpusV18(isOpus: false), tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(ogg).lyrics, "[00:02.00]天青色等烟雨")

        let opus = CloudVaultAndKaraokeV17Core.writeAudioTags(CloudVaultAndKaraokeV17Core.buildSyntheticOggOrOpusV18(isOpus: true), tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(opus).format, "OPUS")
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(opus).title, "青花瓷")

        let wavBase = CloudVaultAndKaraokeV17Core.buildSyntheticWavV18(stereoSamples: [(0.1, 0.1)], bitsPerSample: 16)
        let wavTagged = CloudVaultAndKaraokeV17Core.writeAudioTags(wavBase, tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(wavTagged).lyrics, "[00:02.00]天青色等烟雨")

        let apeTagged = CloudVaultAndKaraokeV17Core.writeAudioTags(Data("MAC 0000".utf8), tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(apeTagged).artist, "瞬贴乐队")

        let wvTagged = CloudVaultAndKaraokeV17Core.writeAudioTags(Data("wvpk0000".utf8), tags: tags)
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(wvTagged).format, "WV")
        XCTAssertEqual(CloudVaultAndKaraokeV17Core.readAudioTags(wvTagged).lyrics, "[00:02.00]天青色等烟雨")
    }
}
