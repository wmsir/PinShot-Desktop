import CryptoKit
import Foundation

// ============================================================================
// 1. Lossless PDF Incremental Update AcroForm & X.509/PKCS#7 Digital Sign Models
// ============================================================================

public struct IncrementalAcroFieldSpecV17: Equatable, Sendable {
    public let fieldName: String
    public let value: String
    public let pageIndex: Int
    public let xPt: Double
    public let yPt: Double
    public let widthPt: Double
    public let heightPt: Double
    public let isCheckbox: Bool
    public let checked: Bool
    public let fontSizePt: Double

    public init(
        fieldName: String,
        value: String,
        pageIndex: Int = 0,
        xPt: Double = 72,
        yPt: Double = 680,
        widthPt: Double = 180,
        heightPt: Double = 24,
        isCheckbox: Bool = false,
        checked: Bool = false,
        fontSizePt: Double = 11
    ) {
        self.fieldName = fieldName
        self.value = value
        self.pageIndex = pageIndex
        self.xPt = xPt
        self.yPt = yPt
        self.widthPt = widthPt
        self.heightPt = heightPt
        self.isCheckbox = isCheckbox
        self.checked = checked
        self.fontSizePt = fontSizePt
    }
}

public struct PdfDigitalSignerIdentityV17: Sendable {
    public let commonName: String
    public let organization: String
    public let reason: String
    public let location: String
    public let privateKeyRaw: Data
    public let x509Der: Data

    public init(commonName: String, organization: String, reason: String, location: String, privateKeyRaw: Data, x509Der: Data) {
        self.commonName = commonName
        self.organization = organization
        self.reason = reason
        self.location = location
        self.privateKeyRaw = privateKeyRaw
        self.x509Der = x509Der
    }
}

public struct PdfSignatureVerifyResultV17: Equatable, Sendable {
    public let hasSignature: Bool
    public let integrityValid: Bool
    public let cryptoVerified: Bool
    public let signerName: String
    public let reason: String
    public let signingTime: String
    public let byteRange: [Int]
    public let digestHex: String
    public let summary: String
}

// ============================================================================
// 2. Borderless Three-Line Table, Continuation Merger, Formula, Header/Footer, Board PPTX & Book Reorder
// ============================================================================

public struct PositionedTextBoxV17: Equatable, Sendable {
    public let text: String
    public let left: Double
    public let top: Double
    public let right: Double
    public let bottom: Double
    public let pageIndex: Int

    public init(text: String, left: Double, top: Double, right: Double, bottom: Double, pageIndex: Int = 0) {
        self.text = text
        self.left = left
        self.top = top
        self.right = right
        self.bottom = bottom
        self.pageIndex = pageIndex
    }

    public var centerX: Double { (left + right) * 0.5 }
    public var centerY: Double { (top + bottom) * 0.5 }
    public var width: Double { max(0.0001, right - left) }
    public var height: Double { max(0.0001, bottom - top) }
}

public struct BorderlessTableResultV17: Equatable, Sendable {
    public let isThreeLineAcademic: Bool
    public let columnCount: Int
    public let columnCenters: [Double]
    public let headers: [String]
    public let rows: [[String]]
    public let pageIndex: Int
}

public struct FormulaTopologyResultV17: Equatable, Sendable {
    public let latex: String
    public let mathMl: String
    public let detectedStructures: [String]
}

public struct RunningHeaderFooterSplitV17: Equatable, Sendable {
    public let detectedHeader: String
    public let detectedFooter: String
    public let cleanedPageBodies: [[String]]
}

public enum BoardCaptureModeV17: String, CaseIterable, Equatable, Sendable {
    case auto = "智能识别"
    case darkBlackboard = "黑板/绿板反色提纯"
    case projectorSlide = "投影幕布去眩光提纯"
}

public struct PurifiedBoardSlideV17: Equatable, Sendable {
    public let title: String
    public let bullets: [String]
    public let detectedMode: BoardCaptureModeV17
    public let purifiedRgba: RgbaBufferV17
}

public struct BookPageReorderEntryV17: Equatable, Sendable {
    public let originalIndex: Int
    public let detectedPageNumber: Int?
    public let isRoman: Bool
    public let rawMarker: String
}

public struct BookReorderResultV17: Equatable, Sendable {
    public let orderedOriginalIndices: [Int]
    public let entries: [BookPageReorderEntryV17]
    public let missingPageNumbers: [Int]
    public let swappedCount: Int
}

// ============================================================================
// Unified Document Ultimate v1.17 Core Engine
// ============================================================================

public enum DocUltimateV17Core {

    // ------------------------------------------------------------------------
    // 1. Lossless PDF Incremental Update AcroForm Writer
    // ------------------------------------------------------------------------

    public static func appendLosslessAcroFormUpdate(
        originalPdf: Data,
        fields: [IncrementalAcroFieldSpecV17]
    ) -> Result<Data, Error> {
        guard originalPdf.count > 32,
              let ascii = String(data: originalPdf, encoding: .isoLatin1),
              ascii.hasPrefix("%PDF-"),
              !fields.isEmpty else {
            return .failure(makeErr("无效的 PDF 文档或空表单字段"))
        }

        let prevXref = extractLastStartXref(ascii)
        let rootObjNum = extractTrailerRef(ascii, key: "/Root") ?? 1
        let origSize = extractTrailerInt(ascii, key: "/Size") ?? (findMaxObjNum(ascii) + 1)
        let pageObjs = findPageObjNums(ascii)
        let fallbackPageObj = pageObjs.first ?? 3

        var out = Data(originalPdf)
        if originalPdf.last != UInt8(ascii: "\n") { out.append(UInt8(ascii: "\n")) }

        var nextObj = max(origSize, findMaxObjNum(ascii) + 1)
        var newXref: [Int: Int] = [:]
        var widgetObjs: [Int] = []
        var pageWidgets: [Int: [Int]] = [:]

        for f in fields {
            let apObj = nextObj; nextObj += 1
            let wObj = nextObj; nextObj += 1
            widgetObjs.append(wObj)
            let pObj = f.pageIndex < pageObjs.count ? pageObjs[f.pageIndex] : fallbackPageObj
            pageWidgets[pObj, default: []].append(wObj)

            let apBody: String
            if f.isCheckbox {
                apBody = f.checked
                    ? "q 0.1 0.38 0.92 RG 1.8 w 3 8 m 7 4 l 14 13 l S Q"
                    : "q 0.5 0.5 0.5 RG 1 w 1 1 \(fmtPt(f.widthPt - 2)) \(fmtPt(f.heightPt - 2)) re S Q"
            } else {
                apBody = "q 0.96 0.98 1 rg 0 0 \(fmtPt(f.widthPt)) \(fmtPt(f.heightPt)) re f "
                    + "0.2 0.35 0.6 RG 0.75 w 0.5 0.5 \(fmtPt(f.widthPt - 1)) \(fmtPt(f.heightPt - 1)) re S "
                    + "BT /Helv \(fmtPt(f.fontSizePt)) Tf 0.08 0.12 0.2 rg 4 \(fmtPt(max(4, (f.heightPt - f.fontSizePt) * 0.5))) Td (\(escapePdf(f.value))) Tj ET Q"
            }
            let apData = Data(apBody.utf8)
            newXref[apObj] = out.count
            appendLatin1(&out, "\(apObj) 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 \(fmtPt(f.widthPt)) \(fmtPt(f.heightPt))] /Resources << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Length \(apData.count) >>\nstream\n")
            out.append(apData)
            appendLatin1(&out, "\nendstream\nendobj\n")

            let rect = "[\(fmtPt(f.xPt)) \(fmtPt(f.yPt)) \(fmtPt(f.xPt + f.widthPt)) \(fmtPt(f.yPt + f.heightPt))]"
            let ft = f.isCheckbox ? "/Btn" : "/Tx"
            let val = f.isCheckbox ? (f.checked ? "/Yes" : "/Off") : "(\(escapePdf(f.value)))"
            let asStr = f.isCheckbox ? (f.checked ? " /AS /Yes" : " /AS /Off") : ""
            newXref[wObj] = out.count
            appendLatin1(&out, "\(wObj) 0 obj\n<< /Type /Annot /Subtype /Widget /FT \(ft) /T (\(escapePdf(f.fieldName))) /V \(val)\(asStr) /Rect \(rect) /F 4 /P \(pObj) 0 R /DA (/Helv \(fmtPt(f.fontSizePt)) Tf 0 g) /AP << /N \(apObj) 0 R >> >>\nendobj\n")
        }

        for pObj in pageWidgets.keys.sorted() {
            let refs = (pageWidgets[pObj] ?? []).map { "\($0) 0 R" }.joined(separator: " ")
            let origDict = extractObjDict(ascii, objNum: pObj) ?? "/Type /Page /MediaBox [0 0 595 842]"
            let updated: String
            if origDict.contains("/Annots"),
               let re = try? NSRegularExpression(pattern: #"/Annots\s*\[([^\]]*)\]"#) {
                updated = re.stringByReplacingMatches(in: origDict, range: NSRange(origDict.startIndex..<origDict.endIndex, in: origDict), withTemplate: "/Annots [$1 \(refs)]")
            } else {
                updated = "\(origDict) /Annots [\(refs)]"
            }
            newXref[pObj] = out.count
            appendLatin1(&out, "\(pObj) 0 obj\n<< \(updated) >>\nendobj\n")
        }

        let acroObj = nextObj; nextObj += 1
        let fieldRefs = widgetObjs.map { "\($0) 0 R" }.joined(separator: " ")
        newXref[acroObj] = out.count
        appendLatin1(&out, "\(acroObj) 0 obj\n<< /Fields [\(fieldRefs)] /NeedAppearances false /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /DA (/Helv 11 Tf 0 g) >>\nendobj\n")

        let origRoot = extractObjDict(ascii, objNum: rootObjNum) ?? "/Type /Catalog /Pages 2 0 R"
        let updatedRoot = origRoot.contains("/AcroForm") ? origRoot : "\(origRoot) /AcroForm \(acroObj) 0 R"
        newXref[rootObjNum] = out.count
        appendLatin1(&out, "\(rootObjNum) 0 obj\n<< \(updatedRoot) >>\nendobj\n")

        writeIncrementalTrailer(&out, entries: newXref, newSize: nextObj, rootObj: rootObjNum, prevXref: prevXref)
        return .success(out)
    }

    // ------------------------------------------------------------------------
    // 2. X.509 / PKCS#7 /ByteRange Digital PDF Signer & Verifier (P-256 ECDSA)
    // ------------------------------------------------------------------------

    public static func createSelfSignedSignerIdentity(
        commonName: String,
        organization: String = "PinShot Trust",
        reason: String = "已确认文档内容完整并签署",
        location: String = "CN"
    ) -> Result<PdfDigitalSignerIdentityV17, Error> {
        do {
            let key = P256.Signing.PrivateKey()
            let certDer = try buildSelfSignedX509Der(privateKey: key, cn: commonName, org: organization)
            return .success(PdfDigitalSignerIdentityV17(
                commonName: commonName,
                organization: organization,
                reason: reason,
                location: location,
                privateKeyRaw: key.rawRepresentation,
                x509Der: certDer
            ))
        } catch {
            return .failure(error)
        }
    }

    public static func signPdfWithPkcs7(
        originalPdf: Data,
        signer: PdfDigitalSignerIdentityV17
    ) -> Result<Data, Error> {
        do {
            guard let ascii = String(data: originalPdf, encoding: .isoLatin1), ascii.hasPrefix("%PDF-") else {
                return .failure(makeErr("无效的 PDF 文件"))
            }
            let prevXref = extractLastStartXref(ascii)
            let rootObjNum = extractTrailerRef(ascii, key: "/Root") ?? 1
            let origSize = extractTrailerInt(ascii, key: "/Size") ?? (findMaxObjNum(ascii) + 1)
            let pageObj = findPageObjNums(ascii).first ?? 3
            var nextObj = max(origSize, findMaxObjNum(ascii) + 1)
            let sigObj = nextObj; nextObj += 1
            let wObj = nextObj; nextObj += 1

            var out = Data(originalPdf)
            if originalPdf.last != UInt8(ascii: "\n") { out.append(UInt8(ascii: "\n")) }

            let df = DateFormatter()
            df.locale = Locale(identifier: "en_US_POSIX")
            df.timeZone = TimeZone(secondsFromGMT: 0)
            df.dateFormat = "yyyyMMddHHmmss"
            let signTime = "D:\(df.string(from: Date()))Z"

            let hexCap = 4096
            let brPlaceholder = "[0 0000000000 0000000000 0000000000]"
            var newXref: [Int: Int] = [:]
            newXref[sigObj] = out.count
            appendLatin1(&out, "\(sigObj) 0 obj\n<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /Name (\(escapePdf(signer.commonName))) /Reason (\(escapePdf(signer.reason))) /Location (\(escapePdf(signer.location))) /M (\(signTime)) /ByteRange ")
            let brPos = out.count
            appendLatin1(&out, brPlaceholder)
            appendLatin1(&out, " /Contents <")
            let hexStart = out.count
            appendLatin1(&out, String(repeating: "0", count: hexCap))
            let hexEnd = out.count
            appendLatin1(&out, "> >>\nendobj\n")

            newXref[wObj] = out.count
            appendLatin1(&out, "\(wObj) 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Sig /T (PinShotDigitalSig) /V \(sigObj) 0 R /Rect [0 0 0 0] /F 132 /P \(pageObj) 0 R >>\nendobj\n")

            let origRoot = extractObjDict(ascii, objNum: rootObjNum) ?? "/Type /Catalog /Pages 2 0 R"
            let updatedRoot = origRoot.contains("/AcroForm") ? origRoot : "\(origRoot) /AcroForm << /Fields [\(wObj) 0 R] /SigFlags 3 >>"
            newXref[rootObjNum] = out.count
            appendLatin1(&out, "\(rootObjNum) 0 obj\n<< \(updatedRoot) >>\nendobj\n")

            writeIncrementalTrailer(&out, entries: newXref, newSize: nextObj, rootObj: rootObjNum, prevXref: prevXref)

            var bytes = [UInt8](out)
            let p1Len = hexStart - 1
            let p2Start = hexEnd + 1
            let p2Len = bytes.count - p2Start
            let brStr = "[0 \(p1Len) \(p2Start) \(p2Len)]"
            let brPadded = brStr + String(repeating: " ", count: max(0, brPlaceholder.count - brStr.count))
            let brBytes = [UInt8](brPadded.utf8)
            for i in 0..<min(brBytes.count, brPlaceholder.count) { bytes[brPos + i] = brBytes[i] }

            var covered = Data()
            covered.append(contentsOf: bytes[0..<p1Len])
            covered.append(contentsOf: bytes[p2Start..<(p2Start + p2Len)])

            let pkcs7Der = try buildPkcs7DetachedSignedData(covered: covered, signer: signer)
            let hexSig = pkcs7Der.map { String(format: "%02X", $0) }.joined()
            guard hexSig.count <= hexCap else { return .failure(makeErr("PKCS#7 载荷超限")) }
            let hexPadded = hexSig + String(repeating: "0", count: hexCap - hexSig.count)
            let hexBytes = [UInt8](hexPadded.utf8)
            for i in 0..<hexCap { bytes[hexStart + i] = hexBytes[i] }
            return .success(Data(bytes))
        } catch {
            return .failure(error)
        }
    }

    public static func verifyPdfDigitalSignature(_ pdfData: Data) -> PdfSignatureVerifyResultV17 {
        guard let ascii = String(data: pdfData, encoding: .isoLatin1),
              let brRe = try? NSRegularExpression(pattern: #"/ByteRange\s*\[\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s*\]"#),
              let m = brRe.firstMatch(in: ascii, range: NSRange(ascii.startIndex..<ascii.endIndex, in: ascii)) else {
            return PdfSignatureVerifyResultV17(hasSignature: false, integrityValid: false, cryptoVerified: false, signerName: "", reason: "", signingTime: "", byteRange: [], digestHex: "", summary: "文档未包含数字签名")
        }
        func g(_ idx: Int) -> Int {
            Range(m.range(at: idx), in: ascii).flatMap { Int(ascii[$0]) } ?? -1
        }
        let r0 = g(1); let r1 = g(2); let r2 = g(3); let r3 = g(4)
        let ranges = [r0, r1, r2, r3]
        let bytes = [UInt8](pdfData)
        guard r0 == 0, r1 > 0, r2 > r1, r2 + r3 <= bytes.count else {
            return PdfSignatureVerifyResultV17(hasSignature: true, integrityValid: false, cryptoVerified: false, signerName: "", reason: "", signingTime: "", byteRange: ranges, digestHex: "", summary: "签名 ByteRange 异常")
        }
        let coversEnd = (r2 + r3 == bytes.count)
        let contentSlice = String(bytes: bytes[r1..<r2], encoding: .isoLatin1) ?? ""
        guard let hexRe = try? NSRegularExpression(pattern: #"<([0-9A-Fa-f\s]+)>"#),
              let hm = hexRe.firstMatch(in: contentSlice, range: NSRange(contentSlice.startIndex..<contentSlice.endIndex, in: contentSlice)),
              let hr = Range(hm.range(at: 1), in: contentSlice) else {
            return PdfSignatureVerifyResultV17(hasSignature: true, integrityValid: false, cryptoVerified: false, signerName: "", reason: "", signingTime: "", byteRange: ranges, digestHex: "", summary: "未找到 PKCS#7 签名载荷")
        }
        let hexClean = contentSlice[hr].replacingOccurrences(of: " ", with: "").replacingOccurrences(of: "\n", with: "")
        let pkcs7 = hexToBytes(hexClean)

        var covered = Data()
        covered.append(contentsOf: bytes[0..<r1])
        covered.append(contentsOf: bytes[r2..<(r2 + r3)])
        let digestHex = SHA256.hash(data: covered).map { String(format: "%02x", $0) }.joined()

        let nameMeta = extractParenMeta(ascii, key: "/Name")
        let reasonMeta = extractParenMeta(ascii, key: "/Reason")
        let timeMeta = extractParenMeta(ascii, key: "/M")

        let (cryptoOk, certCn) = parseAndVerifyPkcs7(pkcs7, covered: covered)
        let finalSigner = certCn.isEmpty ? nameMeta : certCn
        let valid = coversEnd && cryptoOk
        let summary = valid
            ? "数字签名校验通过（签署人：\(finalSigner)，文档未被篡改）"
            : (!coversEnd ? "签名后存在未覆盖改动" : "签名验签失败，文档可能已被篡改")
        return PdfSignatureVerifyResultV17(
            hasSignature: true, integrityValid: valid, cryptoVerified: cryptoOk,
            signerName: finalSigner, reason: reasonMeta, signingTime: timeMeta,
            byteRange: ranges, digestHex: digestHex, summary: summary
        )
    }

    // ASN.1 DER & PKCS#7 SignedData pure-Swift codec
    private static func derLen(_ n: Int) -> [UInt8] {
        if n < 0x80 { return [UInt8(n)] }
        if n < 0x100 { return [0x81, UInt8(n)] }
        return [0x82, UInt8((n >> 8) & 0xFF), UInt8(n & 0xFF)]
    }

    private static func derWrap(_ tag: UInt8, _ content: [UInt8]) -> [UInt8] {
        [tag] + derLen(content.count) + content
    }

    private static func derSeq(_ items: [[UInt8]]) -> [UInt8] { derWrap(0x30, items.flatMap { $0 }) }
    private static func derSet(_ items: [[UInt8]]) -> [UInt8] { derWrap(0x31, items.flatMap { $0 }) }
    private static func derInt(_ val: UInt8) -> [UInt8] { derWrap(0x02, [val]) }
    private static func derUtf8(_ s: String) -> [UInt8] { derWrap(0x0C, [UInt8](s.utf8)) }
    private static func derBitString(_ b: [UInt8]) -> [UInt8] { derWrap(0x03, [0x00] + b) }

    private static func derOid(_ arcs: [Int]) -> [UInt8] {
        var out: [UInt8] = [UInt8(arcs[0] * 40 + arcs[1])]
        for i in 2..<arcs.count {
            var v = arcs[i]
            var tmp: [UInt8] = [UInt8(v & 0x7F)]
            v >>= 7
            while v > 0 { tmp.append(UInt8((v & 0x7F) | 0x80)); v >>= 7 }
            out.append(contentsOf: tmp.reversed())
        }
        return derWrap(0x06, out)
    }

    private static func derDn(cn: String, org: String) -> [UInt8] {
        let orgAttr = derSet([derSeq([derOid([2, 5, 4, 10]), derUtf8(org)])])
        let cnAttr = derSet([derSeq([derOid([2, 5, 4, 3]), derUtf8(cn)])])
        return derSeq([orgAttr, cnAttr])
    }

    private static func buildSelfSignedX509Der(privateKey: P256.Signing.PrivateKey, cn: String, org: String) throws -> Data {
        let ver = derWrap(0xA0, derInt(2))
        let serial = derWrap(0x02, [0x01, 0x17])
        let sigAlg = derSeq([derOid([1, 2, 840, 10045, 4, 3, 2])])
        let dn = derDn(cn: cn, org: org)
        let nb = derWrap(0x17, [UInt8]("260101000000Z".utf8))
        let na = derWrap(0x17, [UInt8]("280101000000Z".utf8))
        let validity = derSeq([nb, na])
        let ecAlg = derSeq([derOid([1, 2, 840, 10045, 2, 1]), derOid([1, 2, 840, 10045, 3, 1, 7])])
        let spki = derSeq([ecAlg, derBitString([UInt8](privateKey.publicKey.x963Representation))])
        let tbs = derSeq([ver, serial, sigAlg, dn, validity, dn, spki])
        let sig = try privateKey.signature(for: Data(tbs)).derRepresentation
        return Data(derSeq([tbs, sigAlg, derBitString([UInt8](sig))]))
    }

    private static func buildPkcs7DetachedSignedData(covered: Data, signer: PdfDigitalSignerIdentityV17) throws -> [UInt8] {
        let key = try P256.Signing.PrivateKey(rawRepresentation: signer.privateKeyRaw)
        let sigDer = [UInt8](try key.signature(for: covered).derRepresentation)
        let oidSignedData = derOid([1, 2, 840, 113549, 1, 7, 2])
        let oidData = derOid([1, 2, 840, 113549, 1, 7, 1])
        let sha256Alg = derSeq([derOid([2, 16, 840, 1, 101, 3, 4, 2, 1]), derWrap(0x05, [])])
        let sigAlg = derSeq([derOid([1, 2, 840, 10045, 4, 3, 2])])
        let issuerSerial = derSeq([derDn(cn: signer.commonName, org: signer.organization), derWrap(0x02, [0x01, 0x17])])
        let signerInfo = derSeq([derInt(1), issuerSerial, sha256Alg, sigAlg, derWrap(0x04, sigDer)])
        let signedData = derSeq([derInt(1), derSet([sha256Alg]), derSeq([oidData]), derWrap(0xA0, [UInt8](signer.x509Der)), derSet([signerInfo])])
        return derSeq([oidSignedData, derWrap(0xA0, signedData)])
    }

    private struct DerNode { let tag: UInt8; let start: Int; let end: Int; let next: Int }

    private static func readDer(_ b: [UInt8], _ pos: Int) -> DerNode? {
        guard pos + 2 <= b.count else { return nil }
        let tag = b[pos]
        var p = pos + 1
        let fl = Int(b[p]); p += 1
        let len: Int
        if (fl & 0x80) == 0 { len = fl }
        else {
            let cnt = fl & 0x7F
            guard cnt > 0, cnt <= 4, p + cnt <= b.count else { return nil }
            var v = 0
            for _ in 0..<cnt { v = (v << 8) | Int(b[p]); p += 1 }
            len = v
        }
        guard p + len <= b.count else { return nil }
        return DerNode(tag: tag, start: p, end: p + len, next: p + len)
    }

    private static func derChildren(_ b: [UInt8], _ start: Int, _ end: Int) -> [DerNode] {
        var out: [DerNode] = []; var p = start
        while p < end, let n = readDer(b, p) { out.append(n); p = n.next }
        return out
    }

    private static func parseAndVerifyPkcs7(_ pkcs7: [UInt8], covered: Data) -> (Bool, String) {
        guard let root = readDer(pkcs7, 0) else { return (false, "") }
        let rKids = derChildren(pkcs7, root.start, root.end)
        guard let exp0 = rKids.first(where: { $0.tag == 0xA0 }),
              let sdSeq = readDer(pkcs7, exp0.start) else { return (false, "") }
        let sdKids = derChildren(pkcs7, sdSeq.start, sdSeq.end)
        guard let certsNode = sdKids.first(where: { $0.tag == 0xA0 }),
              let certSeq = readDer(pkcs7, certsNode.start),
              let tbsSeq = readDer(pkcs7, certSeq.start),
              let siSet = sdKids.last(where: { $0.tag == 0x31 }),
              let siSeq = readDer(pkcs7, siSet.start) else { return (false, "") }

        let siKids = derChildren(pkcs7, siSeq.start, siSeq.end)
        guard let sigOctet = siKids.last(where: { $0.tag == 0x04 }) else { return (false, "") }
        let sigDer = Data(pkcs7[sigOctet.start..<sigOctet.end])

        let tbsKids = derChildren(pkcs7, tbsSeq.start, tbsSeq.end)
        guard tbsKids.count >= 7 else { return (false, "") }
        // Extract CN UTF8String from subject DN (index 5) & SPKI public key (index 6)
        let subjectNode = tbsKids[5]
        let cnStr = extractCnFromDn(pkcs7, subjectNode.start, subjectNode.end)
        let spkiKids = derChildren(pkcs7, tbsKids[6].start, tbsKids[6].end)
        guard spkiKids.count >= 2, spkiKids[1].end - spkiKids[1].start > 1 else { return (false, cnStr) }
        let pubRaw = Data(pkcs7[(spkiKids[1].start + 1)..<spkiKids[1].end])
        guard let pubKey = try? P256.Signing.PublicKey(x963Representation: pubRaw),
              let ecdsaSig = try? P256.Signing.ECDSASignature(derRepresentation: sigDer) else {
            return (false, cnStr)
        }
        return (pubKey.isValidSignature(ecdsaSig, for: covered), cnStr)
    }

    private static func extractCnFromDn(_ b: [UInt8], _ start: Int, _ end: Int) -> String {
        let cnOid = derOid([2, 5, 4, 3])
        for setNode in derChildren(b, start, end) {
            for seqNode in derChildren(b, setNode.start, setNode.end) {
                let kids = derChildren(b, seqNode.start, seqNode.end)
                if kids.count >= 2 && Array(b[seqNode.start..<kids[0].next]) == cnOid {
                    return String(bytes: b[kids[1].start..<kids[1].end], encoding: .utf8) ?? ""
                }
            }
        }
        return ""
    }

    // ------------------------------------------------------------------------
    // 3. Borderless Three-Line Table, Continuation Merger & Formula Topology
    // ------------------------------------------------------------------------

    public static func detectBorderlessThreeLineTables(boxes: [PositionedTextBoxV17], pageIndex: Int = 0) -> BorderlessTableResultV17? {
        let clean = boxes.filter { !$0.text.trimmingCharacters(in: .whitespaces).isEmpty }
            .sorted { ($0.top, $0.left) < ($1.top, $1.left) }
        guard clean.count >= 4 else { return nil }

        var rows: [[PositionedTextBoxV17]] = []
        for b in clean {
            if let idx = rows.firstIndex(where: { r in
                let avgY = r.map(\.centerY).reduce(0, +) / Double(r.count)
                let avgH = r.map(\.height).reduce(0, +) / Double(r.count)
                return abs(b.centerY - avgY) <= max(0.014, avgH * 0.65)
            }) {
                rows[idx].append(b)
            } else {
                rows.append([b])
            }
        }
        let multi = rows.filter { $0.count >= 2 }
        guard multi.count >= 2 else { return nil }

        let centers = multi.flatMap { $0.map(\.centerX) }.sorted()
        var clusters: [[Double]] = []
        for cx in centers {
            if let idx = clusters.firstIndex(where: { abs(($0.reduce(0, +) / Double($0.count)) - cx) <= 0.085 }) {
                clusters[idx].append(cx)
            } else {
                clusters.append([cx])
            }
        }
        let colCenters = clusters.map { $0.reduce(0, +) / Double($0.count) }.sorted()
        guard colCenters.count >= 2 else { return nil }

        let grid: [[String]] = rows.map { r in
            var cells = Array(repeating: "", count: colCenters.count)
            for b in r.sorted(by: { $0.left < $1.left }) {
                let cIdx = colCenters.indices.min(by: { abs(colCenters[$0] - b.centerX) < abs(colCenters[$1] - b.centerX) }) ?? 0
                let txt = b.text.trimmingCharacters(in: .whitespaces)
                cells[cIdx] = cells[cIdx].isEmpty ? txt : "\(cells[cIdx]) \(txt)"
            }
            return cells
        }
        let hasNumeric = grid.dropFirst().contains { r in
            r.contains { $0.range(of: #"[-+]?\d+(?:\.\d+)?%?"#, options: .regularExpression) != nil }
        }
        return BorderlessTableResultV17(
            isThreeLineAcademic: hasNumeric,
            columnCount: colCenters.count,
            columnCenters: colCenters,
            headers: grid.first ?? [],
            rows: grid,
            pageIndex: pageIndex
        )
    }

    public static func mergeMultiPageContinuationTables(_ tables: [BorderlessTableResultV17]) -> [BorderlessTableResultV17] {
        guard tables.count > 1 else { return tables }
        var merged: [BorderlessTableResultV17] = []
        var cur = tables[0]
        for next in tables.dropFirst() {
            let aligned = next.columnCount == cur.columnCount
                && next.pageIndex <= cur.pageIndex + 1
                && zip(cur.columnCenters, next.columnCenters).allSatisfy { abs($0 - $1) <= 0.09 }
            if aligned {
                let dupHeader = next.rows.first?.map { $0.trimmingCharacters(in: .whitespaces) } == cur.headers.map { $0.trimmingCharacters(in: .whitespaces) }
                let toAppend = dupHeader ? Array(next.rows.dropFirst()) : next.rows
                cur = BorderlessTableResultV17(
                    isThreeLineAcademic: cur.isThreeLineAcademic,
                    columnCount: cur.columnCount,
                    columnCenters: cur.columnCenters,
                    headers: cur.headers,
                    rows: cur.rows + toAppend,
                    pageIndex: next.pageIndex
                )
            } else {
                merged.append(cur)
                cur = next
            }
        }
        merged.append(cur)
        return merged
    }

    public static func recognizeHandwrittenFormulaTopology(_ boxes: [PositionedTextBoxV17]) -> FormulaTopologyResultV17 {
        guard !boxes.isEmpty else {
            return FormulaTopologyResultV17(latex: "", mathMl: "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"/>", detectedStructures: [])
        }
        var used = Array(repeating: false, count: boxes.count)
        var structures: [String] = []
        var tokens: [(left: Double, latex: String, mathMl: String)] = []

        for i in boxes.indices {
            let b = boxes[i]
            let t = b.text.trimmingCharacters(in: .whitespaces)
            let isBar = (t == "-" || t == "—" || t == "_" || t == "─") && b.width >= max(b.height * 2.2, 0.06)
            guard isBar else { continue }
            let numIdx = boxes.indices.filter { j in
                j != i && !used[j] && boxes[j].bottom <= b.centerY + 0.01
                    && boxes[j].centerX >= b.left - 0.03 && boxes[j].centerX <= b.right + 0.03
                    && (b.top - boxes[j].bottom) <= max(b.width * 0.8, 0.16)
            }
            let denIdx = boxes.indices.filter { j in
                j != i && !used[j] && boxes[j].top >= b.centerY - 0.01
                    && boxes[j].centerX >= b.left - 0.03 && boxes[j].centerX <= b.right + 0.03
                    && (boxes[j].top - b.bottom) <= max(b.width * 0.8, 0.16)
            }
            if !numIdx.isEmpty && !denIdx.isEmpty {
                used[i] = true
                for j in numIdx { used[j] = true }
                for j in denIdx { used[j] = true }
                let num = numIdx.sorted { boxes[$0].left < boxes[$1].left }.map { boxes[$0].text.trimmingCharacters(in: .whitespaces) }.joined()
                let den = denIdx.sorted { boxes[$0].left < boxes[$1].left }.map { boxes[$0].text.trimmingCharacters(in: .whitespaces) }.joined()
                tokens.append((b.left, "\\frac{\(num)}{\(den)}", "<mfrac><mrow><mi>\(xmlEsc(num))</mi></mrow><mrow><mi>\(xmlEsc(den))</mi></mrow></mfrac>"))
                structures.append("fraction")
            }
        }

        let rem = boxes.indices.filter { !used[$0] }.sorted { boxes[$0].left < boxes[$1].left }
        var idx = 0
        while idx < rem.count {
            let cur = boxes[rem[idx]]
            let ct = cur.text.trimmingCharacters(in: .whitespaces)
            if (ct == "√" || ct == "sqrt") && idx + 1 < rem.count {
                let inner = boxes[rem[idx + 1]].text.trimmingCharacters(in: .whitespaces)
                structures.append("sqrt")
                tokens.append((cur.left, "\\sqrt{\(inner)}", "<msqrt><mi>\(xmlEsc(inner))</mi></msqrt>"))
                idx += 2
                continue
            }
            if idx + 1 < rem.count {
                let nxt = boxes[rem[idx + 1]]
                let nt = nxt.text.trimmingCharacters(in: .whitespaces)
                let dx = nxt.left - cur.right
                let closeX = dx >= -0.02 && dx <= max(0.06, cur.width * 1.1)
                let smaller = nxt.height <= cur.height * 0.88
                if closeX && smaller && nxt.centerY < cur.centerY - cur.height * 0.22 {
                    structures.append("superscript")
                    tokens.append((cur.left, "\(ct)^{\(nt)}", "<msup><mi>\(xmlEsc(ct))</mi><mn>\(xmlEsc(nt))</mn></msup>"))
                    idx += 2
                    continue
                } else if closeX && smaller && nxt.centerY > cur.centerY + cur.height * 0.22 {
                    structures.append("subscript")
                    tokens.append((cur.left, "\(ct)_{\(nt)}", "<msub><mi>\(xmlEsc(ct))</mi><mi>\(xmlEsc(nt))</mi></msub>"))
                    idx += 2
                    continue
                }
            }
            tokens.append((cur.left, ct, "<mi>\(xmlEsc(ct))</mi>"))
            idx += 1
        }

        let ordered = tokens.sorted { $0.left < $1.left }
        let latex = ordered.map(\.latex).joined(separator: " ")
        let mathMl = "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mrow>\(ordered.map(\.mathMl).joined())</mrow></math>"
        return FormulaTopologyResultV17(latex: latex, mathMl: mathMl, detectedStructures: Array(Set(structures)).sorted())
    }

    // ------------------------------------------------------------------------
    // 4. PDF -> Word header1.xml / footer1.xml + Blackboard PPTX + Book Reorder
    // ------------------------------------------------------------------------

    public static func detectRunningHeaderFooter(_ pagesLines: [[String]]) -> RunningHeaderFooterSplitV17 {
        guard pagesLines.count >= 2 else {
            return RunningHeaderFooterSplitV17(detectedHeader: "", detectedFooter: "", cleanedPageBodies: pagesLines)
        }
        func norm(_ s: String) -> String {
            var t = s.trimmingCharacters(in: .whitespacesAndNewlines)
            t = t.replacingOccurrences(of: #"第\s*\d+\s*页"#, with: "#PAGE#", options: .regularExpression)
            t = t.replacingOccurrences(of: #"(?i)page\s+\d+"#, with: "#PAGE#", options: .regularExpression)
            t = t.replacingOccurrences(of: #"^[-—\s]*\d+[-—\s]*$"#, with: "#PAGE#", options: .regularExpression)
            return t
        }
        let tops = pagesLines.compactMap { $0.first?.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        let bots = pagesLines.compactMap { $0.last?.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        var topCounts: [String: Int] = [:]; for x in tops { topCounts[norm(x), default: 0] += 1 }
        var botCounts: [String: Int] = [:]; for x in bots { botCounts[norm(x), default: 0] += 1 }
        let thresh = max(2, Int((Double(pagesLines.count) * 0.6).rounded()))
        let topWin = topCounts.keys.sorted().max(by: { (topCounts[$0] ?? 0) < (topCounts[$1] ?? 0) }).flatMap { (topCounts[$0] ?? 0) >= thresh ? $0 : nil }
        let botWin = botCounts.keys.sorted().max(by: { (botCounts[$0] ?? 0) < (botCounts[$1] ?? 0) }).flatMap { (botCounts[$0] ?? 0) >= thresh ? $0 : nil }

        let hdr = topWin.flatMap { w in tops.first(where: { norm($0) == w }) } ?? ""
        let ftr = botWin.flatMap { w in bots.first(where: { norm($0) == w }) } ?? ""
        let cleaned = pagesLines.map { lines -> [String] in
            var m = lines
            if let tw = topWin, !m.isEmpty, norm(m[0]) == tw { m.removeFirst() }
            if let bw = botWin, !m.isEmpty, norm(m[m.count - 1]) == bw { m.removeLast() }
            return m
        }
        return RunningHeaderFooterSplitV17(detectedHeader: hdr, detectedFooter: ftr, cleanedPageBodies: cleaned)
    }

    public static func buildDocxWithHeaderFooter(title: String, pagesLines: [[String]], explicitHeader: String = "", explicitFooter: String = "") -> Data {
        let split = detectRunningHeaderFooter(pagesLines)
        let hdr = explicitHeader.isEmpty ? (split.detectedHeader.isEmpty ? title : split.detectedHeader) : explicitHeader
        let ftr = explicitFooter.isEmpty ? (split.detectedFooter.isEmpty ? "第 " : split.detectedFooter) : explicitFooter

        var bodyXml = ""
        for (pIdx, lines) in split.cleanedPageBodies.enumerated() {
            if pIdx > 0 { bodyXml += "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>" }
            for line in lines {
                bodyXml += "<w:p><w:r><w:t xml:space=\"preserve\">\(xmlEsc(line))</w:t></w:r></w:p>"
            }
        }
        let headerXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t xml:space="preserve">\(xmlEsc(hdr))</w:t></w:r></w:p></w:hdr>
        """
        let footerXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t xml:space="preserve">\(xmlEsc(ftr))</w:t></w:r><w:fldSimple w:instr=" PAGE "/></w:p></w:ftr>
        """
        let ct = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/></Types>
        """
        let rootRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>
        """
        let docRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdHdr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rIdFtr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/></Relationships>
        """
        let docXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>\(bodyXml)<w:sectPr><w:headerReference w:type="default" r:id="rIdHdr1"/><w:footerReference w:type="default" r:id="rIdFtr1"/></w:sectPr></w:body></w:document>
        """
        return ZipDirectArchiveReader.buildDeflatedZipArchive(entries: [
            ("[Content_Types].xml", Data(ct.utf8)),
            ("_rels/.rels", Data(rootRels.utf8)),
            ("word/_rels/document.xml.rels", Data(docRels.utf8)),
            ("word/header1.xml", Data(headerXml.utf8)),
            ("word/footer1.xml", Data(footerXml.utf8)),
            ("word/document.xml", Data(docXml.utf8))
        ])
    }

    public static func purifyBoardCapture(_ rgba: RgbaBufferV17, ocrLines: [String], mode: BoardCaptureModeV17 = .auto) -> PurifiedBoardSlideV17 {
        let total = rgba.width * rgba.height
        var lumaSum = 0.0
        for i in 0..<total {
            lumaSum += 0.299 * Double(rgba.rgba[i * 4]) + 0.587 * Double(rgba.rgba[i * 4 + 1]) + 0.114 * Double(rgba.rgba[i * 4 + 2])
        }
        let avg = total > 0 ? lumaSum / Double(total) : 128.0
        let resolved: BoardCaptureModeV17 = mode == .auto ? (avg < 112.0 ? .darkBlackboard : .projectorSlide) : mode
        var out = [UInt8](repeating: 255, count: rgba.rgba.count)
        for i in 0..<total {
            var r = Double(rgba.rgba[i * 4]); var g = Double(rgba.rgba[i * 4 + 1]); var b = Double(rgba.rgba[i * 4 + 2])
            if resolved == .darkBlackboard {
                let luma = 0.299 * r + 0.587 * g + 0.114 * b
                if luma < 95.0 { r = 250; g = 251; b = 252 }
                else {
                    let s = max(0.0, min(1.0, (luma - 95.0) / 160.0))
                    r = max(15, min(250, 250 - s * (250 - (255 - r) * 0.4)))
                    g = max(23, min(251, 251 - s * (251 - (255 - g) * 0.4)))
                    b = max(42, min(252, 252 - s * (252 - (255 - b) * 0.4)))
                }
            } else {
                r = max(0, min(255, (r - 18) * 1.18))
                g = max(0, min(255, (g - 18) * 1.18))
                b = max(0, min(255, (b - 18) * 1.18))
                if r > 232 && g > 232 && b > 232 { r = 255; g = 255; b = 255 }
            }
            out[i * 4] = UInt8(r.rounded()); out[i * 4 + 1] = UInt8(g.rounded()); out[i * 4 + 2] = UInt8(b.rounded()); out[i * 4 + 3] = 255
        }
        let clean = ocrLines.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        return PurifiedBoardSlideV17(
            title: clean.first ?? "板书/投影提纯页",
            bullets: clean.count > 1 ? Array(clean.dropFirst()) : [],
            detectedMode: resolved,
            purifiedRgba: RgbaBufferV17(rgba: out, width: rgba.width, height: rgba.height)
        )
    }

    public static func buildPurifiedBoardPptx(slides: [PurifiedBoardSlideV17]) -> Data {
        let safe = slides.isEmpty ? [PurifiedBoardSlideV17(title: "提纯幻灯片", bullets: [], detectedMode: .projectorSlide, purifiedRgba: RgbaBufferV17(rgba: [255, 255, 255, 255], width: 1, height: 1))] : slides
        var ct = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>"
        var pres = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:sldIdLst>"
        var prels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">"
        for i in safe.indices {
            ct += "<Override PartName=\"/ppt/slides/slide\(i + 1).xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
            pres += "<p:sldId id=\"\(256 + i)\" r:id=\"rIdSlide\(i + 1)\"/>"
            prels += "<Relationship Id=\"rIdSlide\(i + 1)\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide\(i + 1).xml\"/>"
        }
        ct += "</Types>"; pres += "</p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/></p:presentation>"; prels += "</Relationships>"
        let rootRels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>"

        var entries: [(path: String, data: Data)] = [
            ("[Content_Types].xml", Data(ct.utf8)),
            ("_rels/.rels", Data(rootRels.utf8)),
            ("ppt/presentation.xml", Data(pres.utf8)),
            ("ppt/_rels/presentation.xml.rels", Data(prels.utf8))
        ]
        for (idx, s) in safe.enumerated() {
            let bullets = s.bullets.map { "<a:p><a:r><a:rPr lang=\"zh-CN\" sz=\"2000\"/><a:t>• \(xmlEsc($0))</a:t></a:r></a:p>" }.joined()
            let sXml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"685800\" y=\"457200\"/><a:ext cx=\"10820400\" cy=\"914400\"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"zh-CN\" sz=\"3200\" b=\"1\"/><a:t>\(xmlEsc(s.title))</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Body\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"685800\" y=\"1554480\"/><a:ext cx=\"10820400\" cy=\"4800000\"/></a:xfrm></p:spPr><p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>\(bullets)</p:txBody></p:sp></p:spTree></p:cSld></p:sld>"
            entries.append(("ppt/slides/slide\(idx + 1).xml", Data(sXml.utf8)))
        }
        return ZipDirectArchiveReader.buildDeflatedZipArchive(entries: entries)
    }

    public static func reorderScannedBookPages(_ pageTexts: [String]) -> BookReorderResultV17 {
        let entries: [BookPageReorderEntryV17] = pageTexts.enumerated().map { idx, txt in
            let lines = txt.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            var cands: [String] = []
            if let f = lines.first { cands.append(f) }
            if lines.count > 1, let l = lines.last { cands.append(l) }
            for c in cands {
                if let parsed = parsePageNum(c) {
                    return BookPageReorderEntryV17(originalIndex: idx, detectedPageNumber: parsed.0, isRoman: parsed.1, rawMarker: c)
                }
            }
            return BookPageReorderEntryV17(originalIndex: idx, detectedPageNumber: nil, isRoman: false, rawMarker: "")
        }
        let sorted = entries.sorted { a, b in
            let ga = a.detectedPageNumber == nil ? 2 : (a.isRoman ? 0 : 1)
            let gb = b.detectedPageNumber == nil ? 2 : (b.isRoman ? 0 : 1)
            if ga != gb { return ga < gb }
            let na = a.detectedPageNumber ?? Int.max
            let nb = b.detectedPageNumber ?? Int.max
            if na != nb { return na < nb }
            return a.originalIndex < b.originalIndex
        }
        let ordered = sorted.map(\.originalIndex)
        let arabics = Array(Set(entries.filter { !$0.isRoman }.compactMap(\.detectedPageNumber))).sorted()
        var missing: [Int] = []
        if let first = arabics.first, let last = arabics.last, first < last {
            let set = Set(arabics)
            for n in first...last where !set.contains(n) { missing.append(n) }
        }
        let swapped = ordered.enumerated().filter { $0.offset != $0.element }.count
        return BookReorderResultV17(orderedOriginalIndices: ordered, entries: sorted, missingPageNumbers: missing, swappedCount: swapped)
    }

    private static func parsePageNum(_ raw: String) -> (Int, Bool)? {
        let s = raw.trimmingCharacters(in: .whitespaces)
        if let m = firstMatch(#"^第\s*(\d{1,5})\s*页"#, in: s), let v = Int(m) { return (v, false) }
        if let m = firstMatch(#"^(?i)(?:page|p\.?)\s*(\d{1,5})$"#, in: s), let v = Int(m) { return (v, false) }
        if let m = firstMatch(#"^[-—·•\s]*(\d{1,5})[-—·•\s]*$"#, in: s), let v = Int(m) { return (v, false) }
        if let m = firstMatch(#"^[-—\s]*([ivxlcdmIVXLCDM]{1,7})[-—\s]*$"#, in: s) {
            let v = romanToInt(m)
            if v >= 1 && v <= 200 { return (v, true) }
        }
        return nil
    }

    private static func romanToInt(_ raw: String) -> Int {
        let map: [Character: Int] = ["I": 1, "V": 5, "X": 10, "L": 50, "C": 100, "D": 500, "M": 1000]
        var total = 0; var prev = 0
        for ch in raw.uppercased().reversed() {
            guard let v = map[ch] else { return 0 }
            total = v < prev ? total - v : total + v
            prev = v
        }
        return total
    }

    // ------------------------------------------------------------------------
    // Shared PDF & Regex Helpers
    // ------------------------------------------------------------------------

    private static func firstMatch(_ pattern: String, in text: String) -> String? {
        guard let re = try? NSRegularExpression(pattern: pattern),
              let m = re.firstMatch(in: text, range: NSRange(text.startIndex..<text.endIndex, in: text)),
              m.numberOfRanges > 1,
              let r = Range(m.range(at: 1), in: text) else { return nil }
        return String(text[r])
    }

    private static func extractLastStartXref(_ s: String) -> Int {
        guard let re = try? NSRegularExpression(pattern: #"startxref\s+(\d+)"#) else { return 0 }
        let ms = re.matches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s))
        guard let last = ms.last, let r = Range(last.range(at: 1), in: s) else { return 0 }
        return Int(s[r]) ?? 0
    }

    private static func extractTrailerRef(_ s: String, key: String) -> Int? {
        guard let re = try? NSRegularExpression(pattern: "\(key)\\s+(\\d+)\\s+0\\s+R") else { return nil }
        let ms = re.matches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s))
        guard let last = ms.last, let r = Range(last.range(at: 1), in: s) else { return nil }
        return Int(s[r])
    }

    private static func extractTrailerInt(_ s: String, key: String) -> Int? {
        guard let re = try? NSRegularExpression(pattern: "\(key)\\s+(\\d+)") else { return nil }
        let ms = re.matches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s))
        guard let last = ms.last, let r = Range(last.range(at: 1), in: s) else { return nil }
        return Int(s[r])
    }

    private static func findMaxObjNum(_ s: String) -> Int {
        guard let re = try? NSRegularExpression(pattern: #"(\d+)\s+0\s+obj\b"#) else { return 1 }
        return re.matches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s)).compactMap {
            Range($0.range(at: 1), in: s).flatMap { Int(s[$0]) }
        }.max() ?? 1
    }

    private static func findPageObjNums(_ s: String) -> [Int] {
        guard let re = try? NSRegularExpression(pattern: #"(\d+)\s+0\s+obj\s*<<(.*?)>>"#, options: [.dotMatchesLineSeparators]) else { return [] }
        var out: [Int] = []
        for m in re.matches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s)) {
            guard let r1 = Range(m.range(at: 1), in: s), let r2 = Range(m.range(at: 2), in: s) else { continue }
            if s[r2].range(of: #"/Type\s*/Page\b"#, options: .regularExpression) != nil, let n = Int(s[r1]), !out.contains(n) {
                out.append(n)
            }
        }
        return out
    }

    private static func extractObjDict(_ s: String, objNum: Int) -> String? {
        guard let re = try? NSRegularExpression(pattern: "\\b\(objNum)\\s+0\\s+obj\\s*<<(.*?)>>", options: [.dotMatchesLineSeparators]) else { return nil }
        guard let last = re.matches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s)).last,
              let r = Range(last.range(at: 1), in: s) else { return nil }
        return String(s[r]).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func extractParenMeta(_ s: String, key: String) -> String {
        firstMatch("\(key)\\s*\\(([^)]*)\\)", in: s) ?? ""
    }

    private static func writeIncrementalTrailer(_ out: inout Data, entries: [Int: Int], newSize: Int, rootObj: Int, prevXref: Int) {
        let xrefPos = out.count
        appendLatin1(&out, "xref\n")
        for objNum in entries.keys.sorted() {
            guard let off = entries[objNum] else { continue }
            appendLatin1(&out, "\(objNum) 1\n")
            appendLatin1(&out, String(format: "%010d 00000 n \n", off))
        }
        let prevPart = prevXref > 0 ? " /Prev \(prevXref)" : ""
        appendLatin1(&out, "trailer\n<< /Size \(newSize) /Root \(rootObj) 0 R\(prevPart) >>\nstartxref\n\(xrefPos)\n%%EOF\n")
    }

    private static func appendLatin1(_ data: inout Data, _ s: String) {
        if let d = s.data(using: .isoLatin1) {
            data.append(d)
        } else {
            data.append(Data(s.utf8))
        }
    }

    private static func escapePdf(_ s: String) -> String {
        s.replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "(", with: "\\(")
            .replacingOccurrences(of: ")", with: "\\)")
    }

    private static func fmtPt(_ v: Double) -> String { String(format: "%.2f", v) }

    private static func hexToBytes(_ hex: String) -> [UInt8] {
        let chars = Array(hex)
        var out: [UInt8] = []
        var i = 0
        while i + 1 < chars.count {
            if let b = UInt8(String([chars[i], chars[i + 1]]), radix: 16) { out.append(b) }
            i += 2
        }
        return out
    }

    private static func xmlEsc(_ s: String) -> String {
        s.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
            .replacingOccurrences(of: "'", with: "&apos;")
    }

    private static func makeErr(_ msg: String) -> NSError {
        NSError(domain: "PinShotDocUltimateV17", code: 1, userInfo: [NSLocalizedDescriptionKey: msg])
    }
}
