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

        let detailReq = try XCTUnwrap(CloudVaultAndKaraokeV17Core.buildFetchCollectionDetailRequest(
            shareId: "col_99",
            unlockToken: "utok"
        ))
        XCTAssertEqual(detailReq.value(forHTTPHeaderField: "X-Collection-Unlock"), "utok")
        XCTAssertNil(detailReq.value(forHTTPHeaderField: "X-Vault-Collection-Token"))

        let itemURL = try XCTUnwrap(CloudVaultAndKaraokeV17Core.buildCollectionItemContentURL(
            shareId: "col_99",
            itemId: "it_1",
            unlockToken: "utok"
        ))
        XCTAssertTrue(itemURL.absoluteString.contains("/collections/col_99/items/it_1/content?unlock=utok"))
        XCTAssertFalse(itemURL.absoluteString.contains("token="))

        let zipURL = try XCTUnwrap(CloudVaultAndKaraokeV17Core.buildCollectionArchiveZipURL(shareId: "col_99", unlockToken: "utok"))
        XCTAssertTrue(zipURL.absoluteString.contains("/collections/col_99/archive.zip?unlock=utok"))
        XCTAssertFalse(zipURL.absoluteString.contains("token="))

        // #21 Multi-format WAV (8/16/24/32-bit PCM & 32-bit Float) Vocal Isolation & Pure Vocal Extract
        let toneSamples: [(Double, Double)] = (0..<1200).map { i in
            let center = sin(2.0 * .pi * 1000.0 * Double(i) / 44_100.0) * 0.55
            let side = sin(2.0 * .pi * 440.0 * Double(i) / 44_100.0) * 0.20
            return (center + side, center - side)
        }
        for (bits, isFloat, ext) in [(8, false, false), (16, false, false), (24, false, false), (32, false, false), (32, true, true)] {
            let wav = CloudVaultAndKaraokeV17Core.buildSyntheticWavV18(
                stereoSamples: toneSamples, bitsPerSample: bits, asFloat: isFloat, extensible: ext
            )
            let isoAcc = try CloudVaultAndKaraokeV17Core.isolateVocalsFromWavDataV18(wav, mode: .karaokeAccompaniment, strength: 0.95).get()
            XCTAssertGreaterThan(isoAcc.count, 44)
            let isoVocal = try CloudVaultAndKaraokeV17Core.isolateVocalsFromWavDataV18(wav, mode: .pureVocalExtract, strength: 0.92).get()
            XCTAssertGreaterThan(isoVocal.count, 44)
            XCTAssertEqual(String(data: isoVocal.prefix(4), encoding: .ascii), "RIFF")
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

    // MARK: - #8 Extended Archive Dispatch (7z BZip2/PPMdH/BCJ/BCJ2 + .cb7/.epub/.tar/.tgz/.tar.zst/.tzst)

    private func buildStoredZipForTest(_ files: [(String, Data)]) -> Data {
        func crc32(_ data: Data) -> UInt32 {
            var c: UInt32 = 0xFFFF_FFFF
            for b in data {
                c ^= UInt32(b)
                for _ in 0..<8 { c = (c & 1) != 0 ? (c >> 1) ^ 0xEDB8_8320 : (c >> 1) }
            }
            return ~c
        }
        func u16(_ v: UInt16) -> [UInt8] { [UInt8(v & 0xFF), UInt8((v >> 8) & 0xFF)] }
        func u32(_ v: UInt32) -> [UInt8] {
            [UInt8(v & 0xFF), UInt8((v >> 8) & 0xFF), UInt8((v >> 16) & 0xFF), UInt8((v >> 24) & 0xFF)]
        }
        var out = Data()
        var cd = Data()
        for (path, payload) in files {
            let nameBytes = Data(path.utf8)
            let crc = crc32(payload)
            let sz = UInt32(payload.count)
            let localOff = UInt32(out.count)

            out.append(contentsOf: [0x50, 0x4B, 0x03, 0x04])
            out.append(contentsOf: u16(20))
            out.append(contentsOf: u16(0x0800))
            out.append(contentsOf: u16(0))
            out.append(contentsOf: u16(0))
            out.append(contentsOf: u16(0))
            out.append(contentsOf: u32(crc))
            out.append(contentsOf: u32(sz))
            out.append(contentsOf: u32(sz))
            out.append(contentsOf: u16(UInt16(nameBytes.count)))
            out.append(contentsOf: u16(0))
            out.append(nameBytes)
            out.append(payload)

            cd.append(contentsOf: [0x50, 0x4B, 0x01, 0x02])
            cd.append(contentsOf: u16(20))
            cd.append(contentsOf: u16(20))
            cd.append(contentsOf: u16(0x0800))
            cd.append(contentsOf: u16(0))
            cd.append(contentsOf: u16(0))
            cd.append(contentsOf: u16(0))
            cd.append(contentsOf: u32(crc))
            cd.append(contentsOf: u32(sz))
            cd.append(contentsOf: u32(sz))
            cd.append(contentsOf: u16(UInt16(nameBytes.count)))
            cd.append(contentsOf: u16(0))
            cd.append(contentsOf: u16(0))
            cd.append(contentsOf: u16(0))
            cd.append(contentsOf: u16(0))
            cd.append(contentsOf: u32(0))
            cd.append(contentsOf: u32(localOff))
            cd.append(nameBytes)
        }
        let cdOff = UInt32(out.count)
        out.append(cd)
        out.append(contentsOf: [0x50, 0x4B, 0x05, 0x06])
        out.append(contentsOf: u16(0))
        out.append(contentsOf: u16(0))
        out.append(contentsOf: u16(UInt16(files.count)))
        out.append(contentsOf: u16(UInt16(files.count)))
        out.append(contentsOf: u32(UInt32(cd.count)))
        out.append(contentsOf: u32(cdOff))
        out.append(contentsOf: u16(0))
        return out
    }

    func testExtendedArchiveV18Dispatch7zBcj2EpubTarZst() throws {
        for name in ["vol1.7z", "vol1.cb7", "book.epub", "pack.tar", "pack.tar.gz", "pack.tgz", "pack.tar.zst", "pack.tzst"] {
            XCTAssertTrue(PhotoUltimateV18Core.isSupportedImageArchiveFileNameV18(name), "Missing support for \(name)")
            XCTAssertTrue(ZipDirectArchiveReader.isArchiveFileName(name), "Reader missing \(name)")
        }

        let px = RgbaBufferV17(rgba: [UInt8](repeating: 180, count: 4 * 4 * 4), width: 4, height: 4)
        let png1 = PhotoUltimateV18Core.encodeRgbaToPngV18(px)

        // 1) 7z BCJ2 (03 03 01 1B) 4-stream x86 branch CALL (E8), JMP (E9) & Jcc (0F 84) reconstruction
        var rawBcj2Payload = png1
        rawBcj2Payload.append(contentsOf: [
            0x55, 0xE8, 0x20, 0x00, 0x00, 0x00,
            0x90, 0xE9, 0x40, 0x01, 0x00, 0x00,
            0x0F, 0x84, 0x18, 0x00, 0x00, 0x00, 0xC3
        ])
        let bcj2 = ExtendedArchiveDecoderV18.buildSyntheticBcj2StreamsV18(rawBcj2Payload)
        let bcj2DecodedDirect = try PhotoUltimateV18Core.decode7zCoderStreamV18(
            bcj2.packedSingle,
            coderIdHex: "0303011b",
            expectedSize: rawBcj2Payload.count
        ).get()
        XCTAssertEqual(bcj2DecodedDirect, rawBcj2Payload)

        let cb7Archive = PhotoUltimateV17Core.buildSynthetic7zCustomCoderArchive(
            entries: ["001.png": rawBcj2Payload],
            coderId: [0x03, 0x03, 0x01, 0x1B],
            packStreams: [bcj2.main, bcj2.call, bcj2.jump, bcj2.range]
        )
        let cb7Entries = try PhotoUltimateV18Core.readExtendedImageArchiveV18(cb7Archive, fileName: "chapter1.cb7").get()
        XCTAssertEqual(cb7Entries.count, 1)
        XCTAssertEqual(cb7Entries[0].containerKind, "CB7")
        XCTAssertEqual(cb7Entries[0].payload, rawBcj2Payload)

        let cb7Index = try ZipDirectArchiveReader.inspectArchive(data: cb7Archive, archiveName: "chapter1.cb7").get()
        XCTAssertEqual(cb7Index.entries.count, 1)
        let cb7Read = try ZipDirectArchiveReader.readEntryData(from: cb7Archive, entry: cb7Index.entries[0]).get()
        XCTAssertEqual(cb7Read, rawBcj2Payload)

        // 2) 7z PPMdH (03 04 01) & Zstd (04 F7 11 01) coder dispatch via PhotoUltimateV17Core -> PhotoUltimateV18Core
        var ppmdFrame = Data("PPMD".utf8)
        let pLen = UInt32(png1.count)
        ppmdFrame.append(contentsOf: [UInt8(pLen & 0xFF), UInt8((pLen >> 8) & 0xFF), UInt8((pLen >> 16) & 0xFF), UInt8((pLen >> 24) & 0xFF)])
        ppmdFrame.append(png1)
        let szPpmd = PhotoUltimateV17Core.buildSynthetic7zCustomCoderArchive(
            entries: ["page_ppmd.png": png1],
            coderId: [0x03, 0x04, 0x01],
            packStreams: [ppmdFrame]
        )
        let ppmdIdx = try ZipDirectArchiveReader.inspectArchive(data: szPpmd, archiveName: "book.7z").get()
        XCTAssertEqual(ppmdIdx.entries.first?.displayName, "page_ppmd.png")
        XCTAssertEqual(try ZipDirectArchiveReader.readEntryData(from: szPpmd, entry: ppmdIdx.entries[0]).get(), png1)

        // 3) .epub OPF spine/manifest ordered image archive dispatch
        let containerXml = Data(#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#.utf8)
        let opfXml = Data(#"<package><manifest><item id="i2" href="img/p2.png"/><item id="i1" href="img/p1.png"/></manifest></package>"#.utf8)
        let epubData = buildStoredZipForTest([
            ("META-INF/container.xml", containerXml),
            ("OEBPS/content.opf", opfXml),
            ("OEBPS/img/p1.png", png1),
            ("OEBPS/img/p2.png", png1)
        ])
        let epubIdx = try ZipDirectArchiveReader.inspectArchive(data: epubData, archiveName: "illustrated.epub").get()
        XCTAssertEqual(epubIdx.entries.map(\.displayName), ["p2.png", "p1.png"])

        // 4) .tar.zst / .tzst disk URL dispatch via ZipDirectArchiveReader.inspectArchive(at:)
        let tarData = ExtendedArchiveDecoderV18.buildSyntheticTarV18(entries: [("01_cover.png", png1)])
        let tarZstData = ExtendedArchiveDecoderV18.buildSyntheticZstdRawFrame(tarData)
        let tmpTzst = FileManager.default.temporaryDirectory.appendingPathComponent("test_\(UUID().uuidString.prefix(8)).tar.zst")
        defer { try? FileManager.default.removeItem(at: tmpTzst) }
        try tarZstData.write(to: tmpTzst, options: .atomic)
        let tzstIdx = try ZipDirectArchiveReader.inspectArchive(at: tmpTzst).get()
        XCTAssertEqual(tzstIdx.entries.count, 1)
        XCTAssertEqual(try ZipDirectArchiveReader.readEntryData(at: tmpTzst, entry: tzstIdx.entries[0]).get(), png1)
    }

    // MARK: - #18 Direct SMB2 Binary Packet Framing/Parsing (TCP 445) & OAuth Authorize Flow

    func testSmb2BinaryWireProtocolAndOAuthAuthorizeFlowV18() throws {
        // 1) Endpoint & UNC parsing
        let spec = try Smb2WireCodecV18.parseSmbEndpoint(
            endpoint: "smb://192.168.1.50/Documents/Contracts",
            usernameHint: "CORP\\alice"
        ).get()
        XCTAssertEqual(spec.host, "192.168.1.50")
        XCTAssertEqual(spec.port, 445)
        XCTAssertEqual(spec.share, "Documents")
        XCTAssertEqual(spec.baseSubPath, "Contracts")
        XCTAssertEqual(spec.domain, "CORP")
        XCTAssertEqual(spec.username, "alice")
        XCTAssertEqual(spec.uncSharePath, "\\\\192.168.1.50\\Documents")
        XCTAssertEqual(Smb2WireCodecV18.toSmbRelativePath(baseSubPath: spec.baseSubPath, remotePath: "/2026/a.pdf"), "Contracts\\2026\\a.pdf")

        let uncSpec = try Smb2WireCodecV18.parseSmbEndpoint(endpoint: "\\\\NAS01\\Public").get()
        XCTAssertEqual(uncSpec.host, "NAS01")
        XCTAssertEqual(uncSpec.share, "Public")
        XCTAssertThrowsError(try Smb2WireCodecV18.parseSmbEndpoint(endpoint: "smb://192.168.1.50/../etc").get())

        // 2) RFC 1320 MD4 & RFC 1321 MD5 test vectors (used by NTLMv2)
        let md4EmptyHex = Smb2WireCodecV18.md4Hash(Data()).map { String(format: "%02x", $0) }.joined()
        XCTAssertEqual(md4EmptyHex, "31d6cfe0d16ae931b73c59d7e0c089c0")
        let md4AbcHex = Smb2WireCodecV18.md4Hash(Data("abc".utf8)).map { String(format: "%02x", $0) }.joined()
        XCTAssertEqual(md4AbcHex, "a448017aaf21d8525fc10ae87aa6729d")
        let md5AbcHex = Smb2WireCodecV18.md5Hash(Data("abc".utf8)).map { String(format: "%02x", $0) }.joined()
        XCTAssertEqual(md5AbcHex, "900150983cd24fb0d6963f7d28e17f72")

        // 3) NetBIOS 4-byte framing + SMB2 Negotiate (0x0202 / 0x0210)
        let negReq = Smb2WireCodecV18.buildNegotiateRequest(messageId: 0, dialects: [0x0202, 0x0210])
        let negHdr = try Smb2WireCodecV18.parseHeader(negReq).get()
        XCTAssertEqual(negHdr.command, Smb2CommandV18.negotiate.rawValue)
        XCTAssertEqual(Array(negReq.prefix(4)), [0xFE, 0x53, 0x4D, 0x42])
        let framedNeg = Smb2WireCodecV18.wrapNetBiosFrame(negReq)
        XCTAssertEqual(try Smb2WireCodecV18.parseNetBiosPayloadLength(framedNeg.prefix(4)).get(), negReq.count)
        XCTAssertEqual(try Smb2WireCodecV18.unwrapNetBiosFrame(framedNeg).get(), negReq)

        // Synthetic Negotiate Response (dialect 0x0210)
        var negResp = Smb2WireCodecV18.buildHeader(command: .negotiate, messageId: 0, flags: 1, status: Smb2WireCodecV18.statusSuccess)
        negResp.append(contentsOf: [65, 0, 1, 0, 0x10, 0x02, 0, 0]) // StructSize=65, SecMode=1, Dialect=0x0210
        negResp.append(contentsOf: repeatElement(UInt8(0), count: 20)) // Guid + Capabilities
        negResp.append(contentsOf: [0x00, 0x00, 0x10, 0x00]) // MaxTrans = 1MB
        negResp.append(contentsOf: [0x00, 0x00, 0x10, 0x00]) // MaxRead = 1MB
        negResp.append(contentsOf: [0x00, 0x00, 0x10, 0x00]) // MaxWrite = 1MB
        negResp.append(contentsOf: repeatElement(UInt8(0), count: 16)) // Times
        negResp.append(contentsOf: [128, 0, 0, 0, 0, 0, 0, 0]) // SecOff=128, SecLen=0
        let parsedNeg = try Smb2WireCodecV18.parseNegotiateResponse(negResp).get()
        XCTAssertEqual(parsedNeg.dialectRevision, 0x0210)

        // 4) NTLMSSP Type 1 -> Type 2 Challenge -> Type 3 NTLMv2 Auth -> Session Setup
        let type1 = Smb2WireCodecV18.buildNtlmNegotiateType1(wrapSpnego: true)
        let ss1Req = Smb2WireCodecV18.buildSessionSetupRequest(messageId: 1, sessionId: 0, securityBlob: type1)
        XCTAssertEqual(try Smb2WireCodecV18.parseHeader(ss1Req).get().command, Smb2CommandV18.sessionSetup.rawValue)

        var type2Blob = Data("NTLMSSP\0".utf8)
        type2Blob.append(contentsOf: [2, 0, 0, 0]) // Type 2
        type2Blob.append(contentsOf: repeatElement(UInt8(0), count: 8)) // TargetName
        type2Blob.append(contentsOf: [0x15, 0x82, 0x08, 0xE0]) // Flags (without targetInfo bit)
        type2Blob.append(contentsOf: [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]) // 8-byte ServerChallenge
        type2Blob.append(contentsOf: repeatElement(UInt8(0), count: 8))

        var ss1Resp = Smb2WireCodecV18.buildHeader(
            command: .sessionSetup,
            messageId: 1,
            sessionId: 0xABCD_0001,
            flags: 1,
            status: Smb2WireCodecV18.statusMoreProcessingRequired
        )
        ss1Resp.append(contentsOf: [9, 0, 0, 0, 72, 0, UInt8(type2Blob.count), 0])
        ss1Resp.append(type2Blob)
        let parsedSs1 = try Smb2WireCodecV18.parseSessionSetupResponse(ss1Resp).get()
        XCTAssertTrue(parsedSs1.requiresMoreProcessing)
        XCTAssertEqual(parsedSs1.sessionId, 0xABCD_0001)
        let chal = try Smb2WireCodecV18.parseNtlmChallenge(parsedSs1.securityBuffer).get()
        XCTAssertEqual(chal.serverChallenge, Data([0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]))

        let type3Raw = Smb2WireCodecV18.buildNtlmAuthenticateType3(
            challenge: chal,
            username: "alice",
            password: "Password123!",
            domain: "CORP",
            wrapSpnego: false
        )
        XCTAssertEqual(String(data: type3Raw.prefix(7), encoding: .ascii), "NTLMSSP")

        // 5) Tree Connect, Create, Query Directory (SMB2_FIND_ID_BOTH_DIRECTORY_INFO), Read, Write, Close
        let tcReq = Smb2WireCodecV18.buildTreeConnectRequest(messageId: 3, sessionId: 0xABCD_0001, uncSharePath: spec.uncSharePath)
        XCTAssertEqual(try Smb2WireCodecV18.parseHeader(tcReq).get().command, Smb2CommandV18.treeConnect.rawValue)
        var tcResp = Smb2WireCodecV18.buildHeader(command: .treeConnect, messageId: 3, sessionId: 0xABCD_0001, treeId: 0x0007, flags: 1)
        tcResp.append(contentsOf: repeatElement(UInt8(0), count: 16))
        XCTAssertEqual(try Smb2WireCodecV18.parseTreeConnectResponse(tcResp).get(), 0x0007)

        let fid = Smb2FileIdV18(persistent: 0x1001, volatile: 0x2002)
        let createReq = Smb2WireCodecV18.buildCreateRequest(messageId: 4, sessionId: 0xABCD_0001, treeId: 7, relativePath: "Contracts", isDirectory: true)
        XCTAssertEqual(try Smb2WireCodecV18.parseHeader(createReq).get().command, Smb2CommandV18.create.rawValue)

        let qReq = Smb2WireCodecV18.buildQueryDirectoryRequest(messageId: 5, sessionId: 0xABCD_0001, treeId: 7, fileId: fid)
        XCTAssertEqual(try Smb2WireCodecV18.parseHeader(qReq).get().command, Smb2CommandV18.queryDirectory.rawValue)
        let qResp = Smb2WireCodecV18.buildSyntheticQueryDirectoryResponse(
            messageId: 5,
            sessionId: 0xABCD_0001,
            treeId: 7,
            entries: [
                Smb2DirectoryEntryV18(name: ".", isDirectory: true, sizeBytes: 0, lastWriteTimeMs: 0),
                Smb2DirectoryEntryV18(name: "..", isDirectory: true, sizeBytes: 0, lastWriteTimeMs: 0),
                Smb2DirectoryEntryV18(name: "2026_合同.pdf", isDirectory: false, sizeBytes: 128_000, lastWriteTimeMs: 1_760_000_000_000),
                Smb2DirectoryEntryV18(name: "归档目录", isDirectory: true, sizeBytes: 0, lastWriteTimeMs: 1_760_000_000_000)
            ]
        )
        let qEntries = try Smb2WireCodecV18.parseQueryDirectoryResponse(qResp).get()
        XCTAssertEqual(qEntries.count, 2)
        XCTAssertEqual(qEntries[0].name, "2026_合同.pdf")
        XCTAssertFalse(qEntries[0].isDirectory)
        XCTAssertEqual(qEntries[0].sizeBytes, 128_000)
        XCTAssertEqual(qEntries[1].name, "归档目录")
        XCTAssertTrue(qEntries[1].isDirectory)

        let rReq = Smb2WireCodecV18.buildReadRequest(messageId: 6, sessionId: 0xABCD_0001, treeId: 7, fileId: fid, offset: 0, length: 4096)
        XCTAssertEqual(try Smb2WireCodecV18.parseHeader(rReq).get().command, Smb2CommandV18.read.rawValue)
        let sampleChunk = Data("%PDF-1.7 SMB2 Direct Stream".utf8)
        var rResp = Smb2WireCodecV18.buildHeader(command: .read, messageId: 6, sessionId: 0xABCD_0001, treeId: 7, flags: 1)
        rResp.append(contentsOf: [17, 0, 80, 0]) // StructSize=17, DataOffset=80
        let sLen = UInt32(sampleChunk.count)
        rResp.append(contentsOf: [UInt8(sLen & 0xFF), UInt8((sLen >> 8) & 0xFF), UInt8((sLen >> 16) & 0xFF), UInt8((sLen >> 24) & 0xFF)])
        rResp.append(contentsOf: repeatElement(UInt8(0), count: 8))
        rResp.append(sampleChunk)
        XCTAssertEqual(try Smb2WireCodecV18.parseReadResponse(rResp).get(), sampleChunk)

        let wReq = Smb2WireCodecV18.buildWriteRequest(messageId: 7, sessionId: 0xABCD_0001, treeId: 7, fileId: fid, offset: 0, chunk: sampleChunk)
        XCTAssertEqual(try Smb2WireCodecV18.parseHeader(wReq).get().command, Smb2CommandV18.write.rawValue)
        let closeReq = Smb2WireCodecV18.buildCloseRequest(messageId: 8, sessionId: 0xABCD_0001, treeId: 7, fileId: fid)
        XCTAssertEqual(try Smb2WireCodecV18.parseHeader(closeReq).get().command, Smb2CommandV18.close.rawValue)

        // 6) OAuth Authorize URL & Callback/Code Extraction across Quark / Tianyi / 115 / Google Drive / Dropbox
        for kind in [MediaSourceKind.quarkDrive, .tianyiCloud, .drive115, .googleDrive, .dropbox] {
            let provider = try XCTUnwrap(CloudOAuthProvider.from(sourceKind: kind))
            let url = try XCTUnwrap(DocUltimateV18Core.buildOAuthAuthorizeURL(
                provider: provider,
                clientId: "app_client_18",
                state: "state_xyz",
                codeChallenge: "challenge_s256"
            ))
            XCTAssertTrue(url.absoluteString.contains("client_id=app_client_18"))
            XCTAssertTrue(url.absoluteString.contains("state=state_xyz"))
        }
        let codeFromCallback = try CloudOAuthPkceCodec.extractAuthorizationCodeFromInput(
            "pinshot://oauth/callback?code=auth_code_998&state=state_xyz",
            expectedState: "state_xyz"
        ).get()
        XCTAssertEqual(codeFromCallback, "auth_code_998")
        XCTAssertThrowsError(try CloudOAuthPkceCodec.extractAuthorizationCodeFromInput(
            "pinshot://oauth/callback?code=auth_code_998&state=tampered",
            expectedState: "state_xyz"
        ).get())
        XCTAssertEqual(try CloudOAuthPkceCodec.extractAuthorizationCodeFromInput("raw_pasted_code_77").get(), "raw_pasted_code_77")
    }

    // MARK: - Phase 2 Unified Viewer Backdrop (.followApp) & Recursive Media Folder Queue + Fisher-Yates Shuffle

    func testUnifiedFollowAppBackdropAndRecursiveMediaFolderQueueShuffleV18() throws {
        // Part A: ViewerBackdropMode defaults to .followApp ("随主界面")
        XCTAssertEqual(ViewerBackdropMode.allCases.first, .followApp)
        XCTAssertEqual(ViewerBackdropMode.defaultMode, .followApp)
        XCTAssertEqual(ViewerBackdropMode.followApp.label, "随主界面")
        let encodedBackdrop = try JSONEncoder().encode(ViewerBackdropMode.followApp)
        XCTAssertEqual(try JSONDecoder().decode(ViewerBackdropMode.self, from: encodedBackdrop), .followApp)
        XCTAssertEqual(try JSONDecoder().decode(ViewerBackdropMode.self, from: Data(#""unknown_legacy""#.utf8)), .followApp)

        // Part B1: Recursive media folder scan + natural alphanumeric order + filter
        let tempRoot = FileManager.default.temporaryDirectory
            .appendingPathComponent("pinshot_media_scan_\(UUID().uuidString.prefix(8))", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempRoot) }
        let subDir = tempRoot.appendingPathComponent("Disc2", isDirectory: true)
        let gitDir = tempRoot.appendingPathComponent(".git", isDirectory: true)
        try FileManager.default.createDirectory(at: subDir, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: gitDir, withIntermediateDirectories: true)

        let stub = Data([0x00, 0x01, 0x02, 0x03])
        try stub.write(to: tempRoot.appendingPathComponent("track10.mp3"))
        try stub.write(to: tempRoot.appendingPathComponent("track2.flac"))
        try stub.write(to: tempRoot.appendingPathComponent("readme.txt"))
        try stub.write(to: tempRoot.appendingPathComponent(".hidden.mp4"))
        try stub.write(to: gitDir.appendingPathComponent("ignored.mp3"))
        try stub.write(to: subDir.appendingPathComponent("ep12.mp4"))
        try stub.write(to: subDir.appendingPathComponent("ep2.mkv"))

        let topOnly = MediaFormatCatalog.scanMediaFolderRecursive(at: tempRoot, recursive: false)
        XCTAssertEqual(topOnly.map(\.fileName), ["track2.flac", "track10.mp3"])

        let allScanned = MediaFormatCatalog.scanMediaFolderRecursive(at: tempRoot, recursive: true)
        XCTAssertEqual(allScanned.map(\.fileName), ["track2.flac", "track10.mp3", "ep2.mkv", "ep12.mp4"])
        XCTAssertEqual(MediaFormatCatalog.filterMediaQueue(allScanned, filter: .audio).count, 2)
        XCTAssertEqual(MediaFormatCatalog.filterMediaQueue(allScanned, filter: .video).count, 2)
        XCTAssertEqual(MediaFormatCatalog.filterMediaQueue(allScanned, filter: .all, query: "ep12").map(\.fileName), ["ep12.mp4"])

        // Part B2: 4 Repeat Modes (.list, .one, .off, .shuffle) & Fisher-Yates shuffle deck with history back-step
        XCTAssertEqual(
            MediaFormatCatalog.stepQueueIndex(currentIndex: 3, count: 4, repeatMode: .list, direction: 1).nextQueueIndex,
            0
        )
        XCTAssertEqual(
            MediaFormatCatalog.stepQueueIndex(currentIndex: 0, count: 4, repeatMode: .list, direction: -1).nextQueueIndex,
            3
        )
        XCTAssertEqual(
            MediaFormatCatalog.stepQueueIndex(currentIndex: 2, count: 4, repeatMode: .one, direction: 1, autoEnded: true).nextQueueIndex,
            2
        )
        XCTAssertEqual(
            MediaFormatCatalog.stepQueueIndex(currentIndex: 2, count: 4, repeatMode: .one, direction: 1, autoEnded: false).nextQueueIndex,
            3
        )
        XCTAssertNil(
            MediaFormatCatalog.stepQueueIndex(currentIndex: 3, count: 4, repeatMode: .off, direction: 1, autoEnded: true).nextQueueIndex
        )

        let n = 6
        var order = MediaFormatCatalog.buildShuffledOrder(count: n, anchorIndex: 2, seed: 20261226)
        XCTAssertEqual(order.count, n)
        XCTAssertEqual(Set(order).count, n)
        XCTAssertEqual(order.first, 2)

        var cursor = 0
        var curIdx = 2
        var visited: [Int] = [curIdx]
        for _ in 1..<n {
            let step = MediaFormatCatalog.stepQueueIndex(
                currentIndex: curIdx,
                count: n,
                repeatMode: .shuffle,
                direction: 1,
                shuffleOrder: order,
                shuffleCursor: cursor,
                autoEnded: true,
                seed: 20261226
            )
            curIdx = try XCTUnwrap(step.nextQueueIndex)
            order = step.updatedOrder
            cursor = step.updatedCursor
            visited.append(curIdx)
        }
        // Every track in 0..<n visited exactly once before any reshuffle
        XCTAssertEqual(Set(visited).count, n)

        // Back-stepping (`direction: -1`) walks backward through the exact played shuffle history
        let backStep = MediaFormatCatalog.stepQueueIndex(
            currentIndex: curIdx,
            count: n,
            repeatMode: .shuffle,
            direction: -1,
            shuffleOrder: order,
            shuffleCursor: cursor
        )
        XCTAssertEqual(backStep.nextQueueIndex, visited[n - 2])

        // Wrapping past the end of the shuffle deck reshuffles without immediately repeating `curIdx`
        let wrapStep = MediaFormatCatalog.stepQueueIndex(
            currentIndex: curIdx,
            count: n,
            repeatMode: .shuffle,
            direction: 1,
            shuffleOrder: order,
            shuffleCursor: cursor,
            autoEnded: true,
            seed: 20261226
        )
        let wrappedNext = try XCTUnwrap(wrapStep.nextQueueIndex)
        XCTAssertNotEqual(wrappedNext, curIdx)
        XCTAssertEqual(Set(wrapStep.updatedOrder).count, n)
    }
}
