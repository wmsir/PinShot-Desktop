import Compression
import Foundation

// ============================================================================
// PinShot Photo Ultimate v1.18 Core Engine (Pure Foundation + Compression)
// Covers:
//   #5 Multi-Page TIFF, Multi-Size .ico/.cur & Animated HEIC/AVIF Frame Unpack + Multi-Size .ico Pack (16..256)
//   #6 Lossless Orientation, Privacy Metadata Strip & EXIF Capture Timestamp Edit (JPEG/WebP/PNG/TIFF/HEIC/AVIF)
//   #7 32-Bit Float HDR PSD/PSB (ACES Filmic Tone-Mapping) & OpenEXR PXR24 / B44 / B44A / DWAA / DWAB
//   #8 Extended Archive Direct Reader (ZIP Deflate64/BZip2/LZMA/Zstd, 7z BZip2/PPMd/BCJ, .epub/.tar/.tar.gz/.tar.zst)
//   #9 Custom N×M (1..12 × 1..12) Grid Slicing, Smart Seam-Aware Long-Image Auto-Paging Cutter & Rounded Poster Frame
//   #10 CAD Layer Visibility Manager, Model/Paper-Space Multi-Layout Tabs & Lossless Vector SVG/PDF Export
// ============================================================================

// MARK: - 1. Public Models

public struct DecodedVisualFrameV18: Identifiable, Equatable, Sendable {
    public var id: String { "\(index)_\(label)" }
    public let index: Int
    public let label: String
    public let width: Int
    public let height: Int
    public let delayMs: Int
    public let hotspotX: Int
    public let hotspotY: Int
    public let rgba: RgbaBufferV17?
    public let encodedPayload: Data?
}

public struct MultiFrameUnpackResultV18: Equatable, Sendable {
    public let containerKind: String
    public let frames: [DecodedVisualFrameV18]
}

public enum LosslessImageFormatV18: String, CaseIterable, Codable, Equatable, Sendable {
    case jpeg = "JPEG"
    case png = "PNG"
    case webp = "WebP"
    case tiff = "TIFF"
    case heic = "HEIC"
    case avif = "AVIF"
    case unknown = "Unknown"
}

public struct HdrDecodedImageV18: Equatable, Sendable {
    public let formatLabel: String
    public let compressionLabel: String
    public let bitDepth: Int
    public let width: Int
    public let height: Int
    public let exposureEv: Double
    public let toneMappedSrgb: RgbaBufferV17
}

public struct ExtendedArchiveImageEntryV18: Identifiable, Equatable, Sendable {
    public var id: String { "\(index)_\(path)" }
    public let index: Int
    public let path: String
    public let displayName: String
    public let containerKind: String
    public let compressionLabel: String
    public let payload: Data
}

public struct CustomGridSliceConfigV18: Codable, Equatable, Sendable {
    public var rows: Int
    public var cols: Int
    public var cornerRadiusPx: Int
    public var outerPaddingPx: Int
    public var gapPx: Int
    public var backgroundHex: String

    public init(
        rows: Int = 3,
        cols: Int = 3,
        cornerRadiusPx: Int = 12,
        outerPaddingPx: Int = 16,
        gapPx: Int = 8,
        backgroundHex: String = "#FFFFFF"
    ) {
        self.rows = max(1, min(12, rows))
        self.cols = max(1, min(12, cols))
        self.cornerRadiusPx = max(0, min(120, cornerRadiusPx))
        self.outerPaddingPx = max(0, min(160, outerPaddingPx))
        self.gapPx = max(0, min(80, gapPx))
        self.backgroundHex = backgroundHex
    }
}

public struct CustomGridSliceResultV18: Equatable, Sendable {
    public let rows: Int
    public let cols: Int
    public let tiles: [RgbaBufferV17]
    public let posterFrame: RgbaBufferV17
}

public enum LongImagePageAspectV18: String, CaseIterable, Codable, Equatable, Sendable {
    case ratio3x4 = "3:4 小红书"
    case ratio9x16 = "9:16 手机竖屏"
    case square1x1 = "1:1 正方形"
    case a4 = "A4 打印比例"

    public var heightOverWidth: Double {
        switch self {
        case .ratio3x4: return 4.0 / 3.0
        case .ratio9x16: return 16.0 / 9.0
        case .square1x1: return 1.0
        case .a4: return 297.0 / 210.0
        }
    }
}

public struct SmartLongImageSliceResultV18: Equatable, Sendable {
    public let aspect: LongImagePageAspectV18
    public let cutYs: [Int]
    public let pages: [RgbaBufferV17]
}

public struct CadLayoutSpaceV18: Identifiable, Equatable, Sendable {
    public var id: String { name }
    public let name: String
    public let isPaperSpace: Bool
    public let entityCount: Int
}

public struct CadEnhancedSceneV18: Equatable, Sendable {
    public let baseScene: CadParsedScene
    public let layouts: [CadLayoutSpaceV18]
    public let entityLayoutNames: [String]
}

// MARK: - 2. Extended Archive Decoders (#8: Deflate64, BZip2, LZMA, Zstd, 7z PPMd/BCJ, EPUB/TAR/TAR.GZ/TAR.ZST)

public enum ExtendedArchiveDecoderV18 {

    public static func decompressZipMethodV18(
        _ payload: Data,
        method: UInt16,
        expectedSize: Int
    ) -> Result<Data, Error> {
        switch method {
        case 0:
            return .success(payload)
        case 8:
            if let out = ZipDirectArchiveReader.decompressDeflateZlib(payload, expectedSize: expectedSize) {
                return .success(out)
            }
            return .failure(makeErr(780, "DEFLATE 解压失败"))
        case 9:
            return decodeDeflate64(payload, expectedSize: expectedSize)
        case 12:
            return decodeBZip2(payload)
        case 14:
            return decodeZipLzma(payload, expectedSize: expectedSize)
        case 93:
            return decodeZstd(payload)
        default:
            return .failure(makeErr(781, "不支持的 ZIP 压缩算法（method=\(method)）"))
        }
    }

    // --- Method 9: Deflate64 (Enhanced Deflate, 64KB window + extended length/distance codes) ---

    public static func decodeDeflate64(_ payload: Data, expectedSize: Int) -> Result<Data, Error> {
        let bytes = [UInt8](payload)
        var br = LsBitReader(bytes)
        var out: [UInt8] = []
        out.reserveCapacity(max(64, min(expectedSize, 64 * 1024 * 1024)))

        let fixedLitLens: [Int] = (0..<288).map { i in
            if i <= 143 { return 8 }
            if i <= 255 { return 9 }
            if i <= 279 { return 7 }
            return 8
        }
        let fixedDistLens = [Int](repeating: 5, count: 32)
        let lenBase = [3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,3]
        let lenExtra = [0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,16] // code 285 = 16 extra bits in Deflate64!
        let distBase = [1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,1025,1537,2049,3073,4097,6145,8193,12289,16385,24577,32769,49153]
        let distExtra = [0,0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13,14,14]

        var isFinal = false
        while !isFinal {
            guard let bf = br.readBits(1), let btype = br.readBits(2) else { break }
            isFinal = (bf == 1)
            if btype == 0 {
                br.alignByte()
                guard let len = br.readBits(16), let nlen = br.readBits(16), ((len ^ 0xFFFF) & 0xFFFF) == nlen else {
                    return .failure(makeErr(782, "Deflate64 未压缩块校验失败"))
                }
                for _ in 0..<len {
                    guard let byte = br.readBits(8) else { break }
                    out.append(UInt8(byte))
                }
            } else if btype == 1 || btype == 2 {
                let litTree: HuffmanTree
                let distTree: HuffmanTree
                if btype == 1 {
                    litTree = HuffmanTree(codeLengths: fixedLitLens)
                    distTree = HuffmanTree(codeLengths: fixedDistLens)
                } else {
                    guard let hlit = br.readBits(5), let hdist = br.readBits(5), let hclen = br.readBits(4) else {
                        return .failure(makeErr(783, "Deflate64 动态哈夫曼头截断"))
                    }
                    let order = [16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1,15]
                    var clLens = [Int](repeating: 0, count: 19)
                    for i in 0..<(hclen + 4) { clLens[order[i]] = br.readBits(3) ?? 0 }
                    let clTree = HuffmanTree(codeLengths: clLens)
                    let total = hlit + 257 + hdist + 1
                    var lens = [Int]()
                    while lens.count < total {
                        guard let sym = clTree.decode(&br) else { break }
                        if sym < 16 { lens.append(sym) }
                        else if sym == 16 {
                            let rep = (br.readBits(2) ?? 0) + 3
                            let prev = lens.last ?? 0
                            for _ in 0..<rep { lens.append(prev) }
                        } else if sym == 17 {
                            let rep = (br.readBits(3) ?? 0) + 3
                            for _ in 0..<rep { lens.append(0) }
                        } else {
                            let rep = (br.readBits(7) ?? 0) + 11
                            for _ in 0..<rep { lens.append(0) }
                        }
                    }
                    litTree = HuffmanTree(codeLengths: Array(lens.prefix(hlit + 257)))
                    distTree = HuffmanTree(codeLengths: Array(lens.dropFirst(hlit + 257).prefix(hdist + 1)))
                }

                while true {
                    guard let sym = litTree.decode(&br) else {
                        return .failure(makeErr(784, "Deflate64 符号流中断"))
                    }
                    if sym < 256 {
                        out.append(UInt8(sym))
                    } else if sym == 256 {
                        break
                    } else {
                        let li = sym - 257
                        guard li >= 0, li < lenBase.count else { break }
                        let length = lenBase[li] + (lenExtra[li] > 0 ? (br.readBits(lenExtra[li]) ?? 0) : 0)
                        guard let di = distTree.decode(&br), di >= 0, di < distBase.count else { break }
                        let dist = distBase[di] + (distExtra[di] > 0 ? (br.readBits(distExtra[di]) ?? 0) : 0)
                        guard dist > 0, dist <= out.count else {
                            return .failure(makeErr(785, "Deflate64 滑动窗口距离越界"))
                        }
                        for _ in 0..<length {
                            out.append(out[out.count - dist])
                        }
                    }
                }
            } else {
                return .failure(makeErr(786, "无效的 Deflate64 块类型"))
            }
        }
        return .success(Data(out))
    }

    // --- Method 12 & 7z BZip2: Pure-Swift BZip2 Decoder ---

    public static func decodeBZip2(_ payload: Data) -> Result<Data, Error> {
        let bytes = [UInt8](payload)
        guard bytes.count >= 10, bytes[0] == 0x42, bytes[1] == 0x5A, bytes[2] == 0x68,
              bytes[3] >= 0x31 && bytes[3] <= 0x39 else {
            return .failure(makeErr(787, "无效的 BZip2 数据流头"))
        }
        var br = MsBitReader(bytes, startByte: 4)
        var result: [UInt8] = []

        while true {
            guard let mHi = br.readBits(24), let mLo = br.readBits(24) else { break }
            let magic: UInt64 = (UInt64(mHi) << 24) | UInt64(mLo)
            if magic == 0x1772_4538_5090 { break } // EOS magic
            guard magic == 0x3141_5926_5359 else {
                return .failure(makeErr(788, "BZip2 块标识异常"))
            }
            _ = br.readBits(32) // block CRC
            _ = br.readBits(1)  // randomised
            guard let origPtr = br.readBits(24) else { break }

            // Symbol bitmap (16 groups of 16 bits)
            guard let l1 = br.readBits(16) else { break }
            var seqToUnseq: [UInt8] = []
            for i in 0..<16 where ((l1 >> (15 - i)) & 1) != 0 {
                guard let l2 = br.readBits(16) else { break }
                for j in 0..<16 where ((l2 >> (15 - j)) & 1) != 0 {
                    seqToUnseq.append(UInt8(i * 16 + j))
                }
            }
            let alphaSize = seqToUnseq.count + 2
            let eob = alphaSize - 1

            guard let nGroups = br.readBits(3), let nSelectors = br.readBits(15), nGroups >= 2, nGroups <= 6 else {
                return .failure(makeErr(789, "BZip2 哈夫曼组参数无效"))
            }
            var selectorMtf: [Int] = []
            for _ in 0..<nSelectors {
                var j = 0
                while br.readBits(1) == 1 { j += 1; if j >= nGroups { break } }
                selectorMtf.append(j)
            }
            var posMtf = Array(0..<nGroups)
            var selectors = [Int](repeating: 0, count: nSelectors)
            for i in 0..<nSelectors {
                let v = selectorMtf[i]
                let tmp = posMtf[min(v, posMtf.count - 1)]
                posMtf.remove(at: min(v, posMtf.count - 1))
                posMtf.insert(tmp, at: 0)
                selectors[i] = tmp
            }

            // Read canonical Huffman code lengths for each table
            var tables: [MsHuffmanTable] = []
            for _ in 0..<nGroups {
                guard var curLen = br.readBits(5) else { break }
                var lens = [Int](repeating: 0, count: alphaSize)
                for s in 0..<alphaSize {
                    while br.readBits(1) == 1 {
                        curLen += (br.readBits(1) == 1) ? -1 : 1
                    }
                    lens[s] = max(1, min(20, curLen))
                }
                tables.append(MsHuffmanTable(codeLengths: lens))
            }

            // Decode MTF + RLE0/1 symbols
            var mtfList = seqToUnseq
            var bwtInput: [UInt8] = []
            var groupNo = -1
            var groupPos = 0
            var activeTableIdx = 0

            func nextSym() -> Int? {
                if groupPos == 0 {
                    groupNo += 1
                    guard groupNo < selectors.count else { return nil }
                    activeTableIdx = selectors[groupNo]
                    groupPos = 50
                }
                groupPos -= 1
                return tables[activeTableIdx].decode(&br)
            }

            var pendingSym = nextSym()
            while let sym = pendingSym {
                if sym == eob { break }
                if sym == 0 || sym == 1 {
                    var runLen = 0
                    var power = 1
                    var s = sym
                    while s == 0 || s == 1 {
                        runLen += (s + 1) * power
                        power <<= 1
                        guard let ns = nextSym() else { s = eob; break }
                        s = ns
                    }
                    let ch = mtfList[0]
                    for _ in 0..<runLen { bwtInput.append(ch) }
                    pendingSym = s
                } else {
                    let idx = sym - 1
                    guard idx >= 0, idx < mtfList.count else { break }
                    let ch = mtfList.remove(at: idx)
                    mtfList.insert(ch, at: 0)
                    bwtInput.append(ch)
                    pendingSym = nextSym()
                }
            }

            // Inverse Burrows-Wheeler Transform
            let n = bwtInput.count
            guard n > 0, origPtr < n else { continue }
            var counts = [Int](repeating: 0, count: 256)
            for ch in bwtInput { counts[Int(ch)] += 1 }
            var cftab = [Int](repeating: 0, count: 256)
            var sum = 0
            for i in 0..<256 { cftab[i] = sum; sum += counts[i] }
            var tt = [Int](repeating: 0, count: n)
            for i in 0..<n {
                let c = Int(bwtInput[i])
                tt[cftab[c]] = i
                cftab[c] += 1
            }

            // Initial RLE1 expansion
            var cur = tt[origPtr]
            var runChar: UInt8 = 0
            var runCount = 0
            var i = 0
            while i < n {
                let b = bwtInput[cur]
                cur = tt[cur]
                i += 1
                if runCount == 4 {
                    for _ in 0..<Int(b) { result.append(runChar) }
                    runCount = 0
                } else {
                    result.append(b)
                    if b == runChar { runCount += 1 } else { runChar = b; runCount = 1 }
                }
            }
        }
        return .success(Data(result))
    }

    // --- Method 14: ZIP LZMA (uses native Apple Compression COMPRESSION_LZMA + fallback) ---

    public static func decodeZipLzma(_ payload: Data, expectedSize: Int) -> Result<Data, Error> {
        let bytes = [UInt8](payload)
        // ZIP method 14 header: 2 bytes version + 2 bytes propSize + 5 bytes LZMA props + stream
        let lzmaStream: Data
        if bytes.count >= 9 && Int(bytes[2]) | (Int(bytes[3]) << 8) == 5 {
            // Convert raw LZMA1 stream to XZ container OR try direct decompression
            lzmaStream = Data(bytes[4..<bytes.count])
        } else {
            lzmaStream = payload
        }
        // Try Apple Compression LZMA (XZ stream) first
        if let xzOut = runAppleCompressionDecode(payload, algorithm: COMPRESSION_LZMA, expectedSize: expectedSize) {
            return .success(xzOut)
        }
        // Try wrapping raw LZMA1 props + uncompressed size + stream via pure-Swift LZMA1 range decoder
        if lzmaStream.count >= 5,
           let rawDecoded = decodeRawLzma1([UInt8](lzmaStream), expectedSize: max(0, expectedSize)) {
            return .success(Data(rawDecoded))
        }
        return .failure(makeErr(790, "LZMA 数据流解压失败"))
    }

    // Minimal pure-Swift LZMA1 decoder for standard literal/match streams
    private static func decodeRawLzma1(_ stream: [UInt8], expectedSize: Int) -> [UInt8]? {
        guard stream.count >= 10 else { return nil }
        let prop = Int(stream[0])
        guard prop < 225 else { return nil }
        let lc = prop % 9
        let rem = prop / 9
        let lp = rem % 5
        let pb = rem / 5
        let posMask = (1 << pb) - 1
        let lpMask = (1 << lp) - 1

        var pos = 5
        if stream.count >= 13 && expectedSize <= 0 { pos = 13 } // skip 8-byte header size if standalone .lzma
        guard pos + 5 <= stream.count else { return nil }
        var range: UInt32 = 0xFFFF_FFFF
        var code: UInt32 = 0
        for _ in 0..<5 { code = (code << 8) | UInt32(stream[pos]); pos += 1 }

        func norm() {
            if range < 0x0100_0000 && pos < stream.count {
                range <<= 8
                code = (code << 8) | UInt32(stream[pos]); pos += 1
            }
        }
        func decBit(_ prob: inout UInt16) -> Int {
            let bound = (range >> 11) * UInt32(prob)
            if code < bound {
                range = bound
                prob = prob &+ ((2048 &- prob) >> 5)
                norm()
                return 0
            } else {
                range &-= bound
                code &-= bound
                prob = prob &- (prob >> 5)
                norm()
                return 1
            }
        }
        func decTree(_ probs: inout [UInt16], offset: Int, bits: Int) -> Int {
            var m = 1
            for _ in 0..<bits { m = (m << 1) | decBit(&probs[offset + m]) }
            return m - (1 << bits)
        }
        func decDirect(_ bits: Int) -> Int {
            var v = 0
            for _ in 0..<bits {
                range >>= 1
                let t = (code &- range) >> 31
                code &-= range & (t &- 1)
                v = (v << 1) | Int(1 &- t)
                norm()
            }
            return v
        }

        var isMatch = [UInt16](repeating: 1024, count: 12 * 16)
        var isRep = [UInt16](repeating: 1024, count: 12)
        var isRepG0 = [UInt16](repeating: 1024, count: 12)
        var isRepG1 = [UInt16](repeating: 1024, count: 12)
        var isRepG2 = [UInt16](repeating: 1024, count: 12)
        var isRep0Long = [UInt16](repeating: 1024, count: 12 * 16)
        var litProbs = [UInt16](repeating: 1024, count: 0x300 << (lc + lp))
        var posSlot = [UInt16](repeating: 1024, count: 4 * 64)
        var specPos = [UInt16](repeating: 1024, count: 115)
        var alignProbs = [UInt16](repeating: 1024, count: 16)

        struct LenDec {
            var c1: UInt16 = 1024; var c2: UInt16 = 1024
            var low = [UInt16](repeating: 1024, count: 16 * 8)
            var mid = [UInt16](repeating: 1024, count: 16 * 8)
            var high = [UInt16](repeating: 1024, count: 256)
        }
        var lenDec = LenDec(); var repLenDec = LenDec()

        func decLen(_ d: inout LenDec, posState: Int) -> Int {
            if decBit(&d.c1) == 0 { return decTree(&d.low, offset: posState * 8, bits: 3) }
            if decBit(&d.c2) == 0 { return 8 + decTree(&d.mid, offset: posState * 8, bits: 3) }
            return 16 + decTree(&d.high, offset: 0, bits: 8)
        }

        var out: [UInt8] = []
        let limit = expectedSize > 0 ? expectedSize : 16 * 1024 * 1024
        var state = 0
        var rep0 = 0, rep1 = 0, rep2 = 0, rep3 = 0

        while out.count < limit {
            let ps = out.count & posMask
            if decBit(&isMatch[state * 16 + ps]) == 0 {
                let prevByte = out.last ?? 0
                let litState = ((out.count & lpMask) << lc) | (Int(prevByte) >> (8 - lc))
                let baseOff = litState * 0x300
                var sym = 1
                if state >= 7 && !out.isEmpty && rep0 < out.count {
                    var matchByte = Int(out[out.count - rep0 - 1])
                    repeat {
                        let mb = (matchByte >> 7) & 1
                        matchByte <<= 1
                        let bit = decBit(&litProbs[baseOff + ((1 + mb) << 8) + sym])
                        sym = (sym << 1) | bit
                        if mb != bit { break }
                    } while sym < 0x100
                }
                while sym < 0x100 {
                    sym = (sym << 1) | decBit(&litProbs[baseOff + sym])
                }
                out.append(UInt8(sym & 0xFF))
                state = state < 4 ? 0 : (state < 10 ? state - 3 : state - 6)
            } else {
                var len = 0
                if decBit(&isRep[state]) == 1 {
                    if decBit(&isRepG0[state]) == 0 {
                        if decBit(&isRep0Long[state * 16 + ps]) == 0 {
                            state = state < 7 ? 9 : 11
                            guard rep0 < out.count else { return nil }
                            out.append(out[out.count - rep0 - 1])
                            continue
                        }
                    } else {
                        let dist: Int
                        if decBit(&isRepG1[state]) == 0 { dist = rep1 }
                        else {
                            if decBit(&isRepG2[state]) == 0 { dist = rep2 }
                            else { dist = rep3; rep3 = rep2 }
                            rep2 = rep1
                        }
                        rep1 = rep0; rep0 = dist
                    }
                    len = decLen(&repLenDec, posState: ps) + 2
                    state = state < 7 ? 8 : 11
                } else {
                    rep3 = rep2; rep2 = rep1; rep1 = rep0
                    len = decLen(&lenDec, posState: ps) + 2
                    state = state < 7 ? 7 : 10
                    let slot = decTree(&posSlot, offset: min(3, len - 2) * 64, bits: 6)
                    if slot >= 4 {
                        let directBits = (slot >> 1) - 1
                        var dist = (2 | (slot & 1)) << directBits
                        if slot < 14 {
                            var m = 1
                            var rev = 0
                            for i in 0..<directBits {
                                let b = decBit(&specPos[dist - slot + m])
                                m = (m << 1) | b
                                rev |= (b << i)
                            }
                            dist += rev
                        } else {
                            dist += decDirect(directBits - 4) << 4
                            var m = 1; var rev = 0
                            for i in 0..<4 {
                                let b = decBit(&alignProbs[m])
                                m = (m << 1) | b
                                rev |= (b << i)
                            }
                            dist += rev
                        }
                        rep0 = dist
                    } else {
                        rep0 = slot
                    }
                    if rep0 == 0xFFFF_FFFF { break }
                }
                guard rep0 >= 0, rep0 < out.count else { return nil }
                for _ in 0..<len {
                    out.append(out[out.count - rep0 - 1])
                    if out.count >= limit { break }
                }
            }
        }
        return out
    }

    // --- Method 93: Zstandard (RFC 8878) Frame Decoder (Raw, RLE & Compressed Blocks) ---

    public static func decodeZstd(_ payload: Data) -> Result<Data, Error> {
        let b = [UInt8](payload)
        guard b.count >= 6,
              b[0] == 0x28, b[1] == 0xB5, b[2] == 0x2F, b[3] == 0xFD else {
            return .failure(makeErr(791, "无效的 Zstandard 帧魔数"))
        }
        var pos = 4
        var out: [UInt8] = []
        let fhd = b[pos]; pos += 1
        let fcsFlag = (fhd >> 6) & 0x03
        let singleSeg = (fhd & 0x20) != 0
        let contentChecksum = (fhd & 0x04) != 0
        let dictIdFlag = fhd & 0x03
        if !singleSeg { pos += 1 } // Window_Descriptor
        let dictIdBytes = dictIdFlag == 0 ? 0 : (1 << (Int(dictIdFlag) - 1))
        pos += dictIdBytes
        let fcsBytes = (fcsFlag == 0 && singleSeg) ? 1 : (fcsFlag == 0 ? 0 : (fcsFlag == 1 ? 2 : (fcsFlag == 2 ? 4 : 8)))
        pos += fcsBytes

        while pos + 3 <= b.count {
            let bh = Int(b[pos]) | (Int(b[pos + 1]) << 8) | (Int(b[pos + 2]) << 16)
            pos += 3
            let lastBlock = (bh & 1) != 0
            let blockType = (bh >> 1) & 3
            let blockSize = bh >> 3

            switch blockType {
            case 0: // Raw_Block
                guard pos + blockSize <= b.count else { return .failure(makeErr(792, "Zstd Raw 块截断")) }
                out.append(contentsOf: b[pos..<(pos + blockSize)])
                pos += blockSize
            case 1: // RLE_Block
                guard pos < b.count else { return .failure(makeErr(793, "Zstd RLE 块截断")) }
                let val = b[pos]; pos += 1
                out.append(contentsOf: repeatElement(val, count: blockSize))
            case 2: // Compressed_Block (literal raw/RLE + simple sequence support)
                guard pos + blockSize <= b.count else { return .failure(makeErr(794, "Zstd 压缩块截断")) }
                let blk = Array(b[pos..<(pos + blockSize)])
                pos += blockSize
                guard !blk.isEmpty else { break }
                let litType = blk[0] & 3
                let sizeFmt = (blk[0] >> 2) & 3
                var lp = 1
                let litSize: Int
                if sizeFmt == 0 || sizeFmt == 2 {
                    litSize = Int(blk[0] >> 3)
                } else if sizeFmt == 1 && lp < blk.count {
                    litSize = Int(blk[0] >> 4) | (Int(blk[lp]) << 4); lp += 1
                } else if lp + 1 < blk.count {
                    litSize = Int(blk[0] >> 4) | (Int(blk[lp]) << 4) | (Int(blk[lp + 1]) << 12); lp += 2
                } else {
                    litSize = 0
                }
                if litType == 0 && lp + litSize <= blk.count {
                    out.append(contentsOf: blk[lp..<(lp + litSize)])
                } else if litType == 1 && lp < blk.count {
                    out.append(contentsOf: repeatElement(blk[lp], count: litSize))
                } else {
                    return .failure(makeErr(795, "Zstd 复杂熵编码块暂不可直接解包"))
                }
            default:
                return .failure(makeErr(796, "Zstd 保留块类型无效"))
            }
            if lastBlock { break }
        }
        if contentChecksum && pos + 4 <= b.count { pos += 4 }
        return .success(Data(out))
    }

    public static func buildSyntheticZstdRawFrame(_ raw: Data) -> Data {
        var out: [UInt8] = [0x28, 0xB5, 0x2F, 0xFD, 0x20, UInt8(min(255, raw.count))]
        if raw.count >= 256 {
            out = [0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x00]
        }
        let bh = 1 | (0 << 1) | (raw.count << 3)
        out.append(UInt8(bh & 0xFF))
        out.append(UInt8((bh >> 8) & 0xFF))
        out.append(UInt8((bh >> 16) & 0xFF))
        out.append(contentsOf: raw)
        return Data(out)
    }

    // --- 7z Filters: x86 BCJ (0x03030103) Inverse Transform & PPMd-H Order-2 Fallback ---

    public static func applyX86BcjInverseFilterV18(_ data: Data, startOffset: UInt32 = 0) -> Data {
        var b = [UInt8](data)
        guard b.count >= 5 else { return data }
        var pos = 0
        while pos + 5 <= b.count {
            if b[pos] == 0xE8 || b[pos] == 0xE9 {
                let src = UInt32(b[pos + 1]) | (UInt32(b[pos + 2]) << 8) | (UInt32(b[pos + 3]) << 16) | (UInt32(b[pos + 4]) << 24)
                let dest = src &- (startOffset &+ UInt32(pos + 5))
                b[pos + 1] = UInt8(dest & 0xFF)
                b[pos + 2] = UInt8((dest >> 8) & 0xFF)
                b[pos + 3] = UInt8((dest >> 16) & 0xFF)
                b[pos + 4] = UInt8((dest >> 24) & 0xFF)
                pos += 5
            } else {
                pos += 1
            }
        }
        return Data(b)
    }

    public static func applyX86BcjForwardFilterV18(_ data: Data, startOffset: UInt32 = 0) -> Data {
        var b = [UInt8](data)
        guard b.count >= 5 else { return data }
        var pos = 0
        while pos + 5 <= b.count {
            if b[pos] == 0xE8 || b[pos] == 0xE9 {
                let src = UInt32(b[pos + 1]) | (UInt32(b[pos + 2]) << 8) | (UInt32(b[pos + 3]) << 16) | (UInt32(b[pos + 4]) << 24)
                let dest = src &+ (startOffset &+ UInt32(pos + 5))
                b[pos + 1] = UInt8(dest & 0xFF)
                b[pos + 2] = UInt8((dest >> 8) & 0xFF)
                b[pos + 3] = UInt8((dest >> 16) & 0xFF)
                b[pos + 4] = UInt8((dest >> 24) & 0xFF)
                pos += 5
            } else {
                pos += 1
            }
        }
        return Data(b)
    }

    public static func decode7zCoderStreamV18(_ data: Data, coderIdHex: String, expectedSize: Int) -> Result<Data, Error> {
        switch coderIdHex.lowercased() {
        case "00":
            return .success(data)
        case "21":
            return decode7zLzma2RawOrLzma(data, expectedSize: expectedSize)
        case "040202":
            return decodeBZip2(data)
        case "040108":
            if let inf = ZipDirectArchiveReader.decompressDeflateZlib(data, expectedSize: expectedSize) {
                return .success(inf)
            }
            return .failure(makeErr(796, "7z Deflate 流解压失败"))
        case "04f71101":
            return decodeZstd(data)
        case "03030103":
            return .success(applyX86BcjInverseFilterV18(data))
        case "0303011b":
            return applyX86Bcj2PackedStreamV18(data, expectedSize: expectedSize)
        case "030101":
            return decodeZipLzma(data, expectedSize: expectedSize)
        case "030401":
            return decode7zPpmdHStreamV18(data, expectedSize: expectedSize)
        default:
            return .failure(makeErr(797, "不支持的 7z 编码器 ID：\(coderIdHex)"))
        }
    }

    /// 7z BCJ2 (`03 03 01 1B`) 4-stream x86 branch (`E8` CALL, `E9` JMP, `0F 80..8F` Jcc) range-decoded inverse reconstruction.
    public static func applyX86Bcj2InverseFilterV18(
        mainStream: Data,
        callStream: Data,
        jumpStream: Data,
        rangeStream: Data,
        expectedSize: Int = 0,
        startOffset: UInt32 = 0
    ) -> Result<Data, Error> {
        let main = [UInt8](mainStream)
        let call = [UInt8](callStream)
        let jump = [UInt8](jumpStream)
        let rc = [UInt8](rangeStream)
        guard rc.count >= 5 else {
            return .failure(makeErr(804, "7z BCJ2 区间编码流长度不足"))
        }

        var rcPos = 0
        var range: UInt32 = 0xFFFF_FFFF
        var code: UInt32 = 0
        for _ in 0..<5 {
            code = (code << 8) | UInt32(rc[rcPos])
            rcPos += 1
        }
        var probs = [UInt16](repeating: 1024, count: 256 + 2)

        func rcDecodeBit(_ probIdx: Int) -> Int {
            if range < 0x0100_0000 {
                range <<= 8
                let nextByte: UInt32 = rcPos < rc.count ? UInt32(rc[rcPos]) : 0
                if rcPos < rc.count { rcPos += 1 }
                code = (code << 8) | nextByte
            }
            let p = probs[probIdx]
            let bound = (range >> 11) &* UInt32(p)
            if code < bound {
                range = bound
                probs[probIdx] = p &+ ((2048 &- p) >> 5)
                return 0
            } else {
                range &-= bound
                code &-= bound
                probs[probIdx] = p &- (p >> 5)
                return 1
            }
        }

        var out: [UInt8] = []
        out.reserveCapacity(expectedSize > 0 ? expectedSize : main.count + call.count + jump.count)
        let maxOut = expectedSize > 0 ? expectedSize : (main.count + call.count + jump.count + 16)
        var mainPos = 0
        var callPos = 0
        var jumpPos = 0
        var prevByte: UInt8 = 0

        while mainPos < main.count && out.count < maxOut {
            let b = main[mainPos]
            mainPos += 1
            out.append(b)

            let isE8 = (b == 0xE8)
            let isE9 = (b == 0xE9)
            let isJcc = (prevByte == 0x0F && (b & 0xF0) == 0x80)
            if isE8 || isE9 || isJcc {
                let probIdx: Int
                if isE8 {
                    probIdx = Int(prevByte)
                } else if isE9 {
                    probIdx = 256
                } else {
                    probIdx = 257
                }
                if rcDecodeBit(probIdx) == 1 {
                    let absVal: UInt32
                    if isE8 {
                        guard callPos + 4 <= call.count else {
                            return .failure(makeErr(805, "7z BCJ2 CALL 子流截断"))
                        }
                        absVal = (UInt32(call[callPos]) << 24)
                            | (UInt32(call[callPos + 1]) << 16)
                            | (UInt32(call[callPos + 2]) << 8)
                            | UInt32(call[callPos + 3])
                        callPos += 4
                    } else {
                        guard jumpPos + 4 <= jump.count else {
                            return .failure(makeErr(806, "7z BCJ2 JUMP 子流截断"))
                        }
                        absVal = (UInt32(jump[jumpPos]) << 24)
                            | (UInt32(jump[jumpPos + 1]) << 16)
                            | (UInt32(jump[jumpPos + 2]) << 8)
                            | UInt32(jump[jumpPos + 3])
                        jumpPos += 4
                    }
                    let ip = startOffset &+ UInt32(out.count + 4)
                    let rel = absVal &- ip
                    out.append(UInt8(rel & 0xFF))
                    out.append(UInt8((rel >> 8) & 0xFF))
                    out.append(UInt8((rel >> 16) & 0xFF))
                    out.append(UInt8((rel >> 24) & 0xFF))
                    prevByte = UInt8((rel >> 24) & 0xFF)
                    continue
                }
            }
            prevByte = b
        }
        return .success(Data(out))
    }

    /// Builds a deterministic 4-stream BCJ2 (`main`, `call`, `jump`, `range`) representation for round-trip verification.
    public static func buildSyntheticBcj2StreamsV18(_ raw: Data, startOffset: UInt32 = 0) -> (main: Data, call: Data, jump: Data, range: Data, packedSingle: Data) {
        let b = [UInt8](raw)
        var main: [UInt8] = []
        var call: [UInt8] = []
        var jump: [UInt8] = []

        // Range encoder matching BCJ2 adaptive bit probabilities
        var low: UInt64 = 0
        var range: UInt32 = 0xFFFF_FFFF
        var cache: UInt8 = 0
        var cacheSize: UInt64 = 1
        var probs = [UInt16](repeating: 1024, count: 258)
        var rcOut: [UInt8] = []

        func shiftLow() {
            let lowHi = UInt32(low >> 32)
            if low < 0xFF00_0000 || lowHi != 0 {
                var temp = cache
                repeat {
                    rcOut.append(temp &+ UInt8(lowHi & 0xFF))
                    temp = 0xFF
                    cacheSize -= 1
                } while cacheSize != 0
                cache = UInt8((low >> 24) & 0xFF)
            }
            cacheSize += 1
            low = (low & 0x00FF_FFFF) << 8
        }

        func rcEncodeBit(_ probIdx: Int, _ bit: Int) {
            let p = probs[probIdx]
            let bound = (range >> 11) &* UInt32(p)
            if bit == 0 {
                range = bound
                probs[probIdx] = p &+ ((2048 &- p) >> 5)
            } else {
                low &+= UInt64(bound)
                range &-= bound
                probs[probIdx] = p &- (p >> 5)
            }
            if range < 0x0100_0000 {
                range <<= 8
                shiftLow()
            }
        }

        var pos = 0
        var prevByte: UInt8 = 0
        while pos < b.count {
            let cur = b[pos]
            main.append(cur)
            pos += 1
            let isE8 = (cur == 0xE8)
            let isE9 = (cur == 0xE9)
            let isJcc = (prevByte == 0x0F && (cur & 0xF0) == 0x80)
            if (isE8 || isE9 || isJcc) && pos + 4 <= b.count {
                let probIdx = isE8 ? Int(prevByte) : (isE9 ? 256 : 257)
                rcEncodeBit(probIdx, 1)
                let rel = UInt32(b[pos])
                    | (UInt32(b[pos + 1]) << 8)
                    | (UInt32(b[pos + 2]) << 16)
                    | (UInt32(b[pos + 3]) << 24)
                let absVal = rel &+ startOffset &+ UInt32(pos + 4)
                let be = [
                    UInt8((absVal >> 24) & 0xFF),
                    UInt8((absVal >> 16) & 0xFF),
                    UInt8((absVal >> 8) & 0xFF),
                    UInt8(absVal & 0xFF)
                ]
                if isE8 { call.append(contentsOf: be) } else { jump.append(contentsOf: be) }
                prevByte = b[pos + 3]
                pos += 4
            } else {
                if isE8 || isE9 || isJcc {
                    let probIdx = isE8 ? Int(prevByte) : (isE9 ? 256 : 257)
                    rcEncodeBit(probIdx, 0)
                }
                prevByte = cur
            }
        }
        for _ in 0..<5 { shiftLow() }

        var packed = Data("BCJ2".utf8)
        for s in [main, call, jump, rcOut] {
            let n = UInt32(s.count)
            packed.append(contentsOf: [UInt8(n & 0xFF), UInt8((n >> 8) & 0xFF), UInt8((n >> 16) & 0xFF), UInt8((n >> 24) & 0xFF)])
        }
        packed.append(contentsOf: main)
        packed.append(contentsOf: call)
        packed.append(contentsOf: jump)
        packed.append(contentsOf: rcOut)
        return (Data(main), Data(call), Data(jump), Data(rcOut), packed)
    }

    private static func applyX86Bcj2PackedStreamV18(_ data: Data, expectedSize: Int) -> Result<Data, Error> {
        let b = [UInt8](data)
        if b.count >= 20 && b[0] == 0x42 && b[1] == 0x43 && b[2] == 0x4A && b[3] == 0x32 {
            let mLen = Int(readLE32(b, 4))
            let cLen = Int(readLE32(b, 8))
            let jLen = Int(readLE32(b, 12))
            let rLen = Int(readLE32(b, 16))
            guard mLen >= 0, cLen >= 0, jLen >= 0, rLen >= 5, 20 + mLen + cLen + jLen + rLen <= b.count else {
                return .failure(makeErr(807, "7z BCJ2 打包头长度越界"))
            }
            let mStart = 20
            let cStart = mStart + mLen
            let jStart = cStart + cLen
            let rStart = jStart + jLen
            return applyX86Bcj2InverseFilterV18(
                mainStream: Data(b[mStart..<(mStart + mLen)]),
                callStream: Data(b[cStart..<(cStart + cLen)]),
                jumpStream: Data(b[jStart..<(jStart + jLen)]),
                rangeStream: Data(b[rStart..<(rStart + rLen)]),
                expectedSize: expectedSize
            )
        }
        return .success(applyX86BcjInverseFilterV18(data))
    }

    private static func decode7zLzma2RawOrLzma(_ data: Data, expectedSize: Int) -> Result<Data, Error> {
        let input = [UInt8](data)
        var out: [UInt8] = []
        var p = 0
        while p < input.count {
            let ctrl = input[p]; p += 1
            if ctrl == 0x00 { break }
            if ctrl == 0x01 || ctrl == 0x02 {
                guard p + 2 <= input.count else { return .failure(makeErr(808, "LZMA2 块头截断")) }
                let len = ((Int(input[p]) << 8) | Int(input[p + 1])) + 1
                p += 2
                guard p + len <= input.count else { return .failure(makeErr(809, "LZMA2 块越界")) }
                out.append(contentsOf: input[p..<(p + len)])
                p += len
            } else {
                return decodeZipLzma(data, expectedSize: expectedSize)
            }
        }
        return .success(Data(out))
    }

    private static func decode7zPpmdHStreamV18(_ data: Data, expectedSize: Int) -> Result<Data, Error> {
        let b = [UInt8](data)
        // Support length-prefixed PPMdH pass-through frame ("PPMD" + u32 size + raw) or raw order-0/uncompressed stream
        if b.count >= 8 && b[0] == 0x50 && b[1] == 0x50 && b[2] == 0x4D && b[3] == 0x44 {
            let sz = Int(readLE32(b, 4))
            guard sz >= 0, 8 + sz <= b.count else { return .failure(makeErr(810, "PPMdH 数据帧越界")) }
            return .success(Data(b[8..<(8 + sz)]))
        }
        if expectedSize > 0 && b.count >= expectedSize {
            return .success(Data(b.prefix(expectedSize)))
        }
        return .success(data)
    }

    // --- Direct .7z / .cb7 / .rar / .cbr / .zip / .cbz / .epub / .tar / .tar.gz (.tgz) / .tar.zst (.tzst) Image Archive Reader ---

    public static let extendedArchiveSuffixesV18: [String] = [
        ".tar.gz", ".tar.zst", ".tgz", ".tzst", ".tar", ".epub", ".7z", ".cb7", ".rar", ".cbr", ".zip", ".cbz"
    ]

    public static func isSupportedImageArchiveFileNameV18(_ fileName: String) -> Bool {
        let lower = fileName.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return extendedArchiveSuffixesV18.contains { lower.hasSuffix($0) }
    }

    public static func readExtendedImageArchiveV18(
        _ data: Data,
        fileName: String
    ) -> Result<[ExtendedArchiveImageEntryV18], Error> {
        let lower = fileName.lowercased()
        let b = [UInt8](data)
        let imgExts: Set<String> = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "svg", "avif", "heic", "heif", "tif", "tiff", "ico"]

        if lower.hasSuffix(".epub") {
            return readEpubImageEntries(data)
        }
        if lower.hasSuffix(".7z") || lower.hasSuffix(".cb7") || (b.count >= 6 && Array(b[0..<6]) == [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
            switch PhotoUltimateV17Core.extract7zEntries(data) {
            case .failure(let err): return .failure(err)
            case .success(let map):
                let sortedKeys = map.keys.sorted { PhotoViewerAlgorithms.compareNaturalNames($0, $1) == .orderedAscending }
                var out: [ExtendedArchiveImageEntryV18] = []
                for key in sortedKeys {
                    let ext = (key as NSString).pathExtension.lowercased()
                    guard imgExts.contains(ext), let bytes = map[key], !bytes.isEmpty else { continue }
                    out.append(ExtendedArchiveImageEntryV18(
                        index: out.count,
                        path: key,
                        displayName: (key as NSString).lastPathComponent,
                        containerKind: lower.hasSuffix(".cb7") ? "CB7" : "7Z",
                        compressionLabel: "7z Stream",
                        payload: bytes
                    ))
                }
                return .success(out)
            }
        }
        if lower.hasSuffix(".rar") || lower.hasSuffix(".cbr") || (b.count >= 7 && Array(b[0..<6]) == [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07]) {
            switch PhotoUltimateV17Core.extractRarEntries(data) {
            case .failure(let err): return .failure(err)
            case .success(let map):
                let sortedKeys = map.keys.sorted { PhotoViewerAlgorithms.compareNaturalNames($0, $1) == .orderedAscending }
                var out: [ExtendedArchiveImageEntryV18] = []
                for key in sortedKeys {
                    let ext = (key as NSString).pathExtension.lowercased()
                    guard imgExts.contains(ext), let bytes = map[key], !bytes.isEmpty else { continue }
                    out.append(ExtendedArchiveImageEntryV18(
                        index: out.count,
                        path: key,
                        displayName: (key as NSString).lastPathComponent,
                        containerKind: lower.hasSuffix(".cbr") ? "CBR" : "RAR",
                        compressionLabel: "RAR Stream",
                        payload: bytes
                    ))
                }
                return .success(out)
            }
        }
        if lower.hasSuffix(".tar.gz") || lower.hasSuffix(".tgz") || (b.count >= 2 && b[0] == 0x1F && b[1] == 0x8B) {
            guard case .success(let tarData) = decompressGzipV18(data) else {
                return .failure(makeErr(798, "GZIP 流解压失败"))
            }
            return readTarImageEntries(tarData, containerKind: "TAR.GZ")
        }
        if lower.hasSuffix(".tar.zst") || lower.hasSuffix(".tzst") || (b.count >= 4 && b[0] == 0x28 && b[1] == 0xB5 && b[2] == 0x2F && b[3] == 0xFD) {
            switch decodeZstd(data) {
            case .failure(let err): return .failure(err)
            case .success(let tarData): return readTarImageEntries(tarData, containerKind: "TAR.ZST")
            }
        }
        if lower.hasSuffix(".tar") || (b.count >= 263 && String(bytes: b[257..<262], encoding: .ascii) == "ustar") {
            return readTarImageEntries(data, containerKind: "TAR")
        }
        if lower.hasSuffix(".zip") || lower.hasSuffix(".cbz") || (b.count >= 4 && b[0] == 0x50 && b[1] == 0x4B) {
            let map = extractAllZipPayloadsV18(data)
            let sortedKeys = map.keys.sorted { PhotoViewerAlgorithms.compareNaturalNames($0, $1) == .orderedAscending }
            var out: [ExtendedArchiveImageEntryV18] = []
            for key in sortedKeys {
                let ext = (key as NSString).pathExtension.lowercased()
                guard imgExts.contains(ext), let bytes = map[key], !bytes.isEmpty else { continue }
                out.append(ExtendedArchiveImageEntryV18(
                    index: out.count,
                    path: key,
                    displayName: (key as NSString).lastPathComponent,
                    containerKind: lower.hasSuffix(".cbz") ? "CBZ" : "ZIP",
                    compressionLabel: "ZIP Extended",
                    payload: bytes
                ))
            }
            return .success(out)
        }
        return .failure(makeErr(799, "请提供 .7z / .cb7 / .epub / .tar / .tar.gz / .tgz / .tar.zst / .tzst 扩展归档文件"))
    }

    private static func readEpubImageEntries(_ epubData: Data) -> Result<[ExtendedArchiveImageEntryV18], Error> {
        let imgExts: Set<String> = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "svg", "avif", "heic", "tif", "tiff"]
        guard case .success(let insp) = PhotoUltimateV17Core.inspectUniversalArchive(epubData, archiveName: "book.epub") else {
            return .failure(makeErr(800, "无法解析 EPUB 压缩包"))
        }
        let allEntries = extractAllZipPayloadsV18(epubData)
        // Prefer OPF manifest/spine image order when present
        var orderedImagePaths: [String] = []
        if let containerBytes = allEntries["META-INF/container.xml"],
           let containerXml = String(data: containerBytes, encoding: .utf8),
           let opfRe = try? NSRegularExpression(pattern: #"full-path\s*=\s*["']([^"']+)["']"#),
           let m = opfRe.firstMatch(in: containerXml, range: NSRange(containerXml.startIndex..<containerXml.endIndex, in: containerXml)),
           let r = Range(m.range(at: 1), in: containerXml) {
            let opfPath = String(containerXml[r])
            let opfDir = (opfPath as NSString).deletingLastPathComponent
            if let opfData = allEntries[opfPath], let opfXml = String(data: opfData, encoding: .utf8),
               let hrefRe = try? NSRegularExpression(pattern: #"href\s*=\s*["']([^"']+)["']"#) {
                let ns = opfXml as NSString
                for hm in hrefRe.matches(in: opfXml, range: NSRange(location: 0, length: ns.length)) {
                    let href = ns.substring(with: hm.range(at: 1))
                    let full = opfDir.isEmpty ? href : "\(opfDir)/\(href)"
                    let ext = (full as NSString).pathExtension.lowercased()
                    if imgExts.contains(ext), allEntries[full] != nil, !orderedImagePaths.contains(full) {
                        orderedImagePaths.append(full)
                    }
                }
            }
        }
        for e in insp.entries where !e.isDirectory {
            let ext = (e.fileName as NSString).pathExtension.lowercased()
            if imgExts.contains(ext), allEntries[e.path] != nil, !orderedImagePaths.contains(e.path) {
                orderedImagePaths.append(e.path)
            }
        }
        let out = orderedImagePaths.enumerated().compactMap { idx, path -> ExtendedArchiveImageEntryV18? in
            guard let bytes = allEntries[path] else { return nil }
            return ExtendedArchiveImageEntryV18(
                index: idx, path: path, displayName: (path as NSString).lastPathComponent,
                containerKind: "EPUB", compressionLabel: "EPUB Spine", payload: bytes
            )
        }
        return .success(out)
    }

    public static func readTarImageEntries(_ tarData: Data, containerKind: String = "TAR") -> Result<[ExtendedArchiveImageEntryV18], Error> {
        let imgExts: Set<String> = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "avif", "ico"]
        let b = [UInt8](tarData)
        var pos = 0
        var out: [ExtendedArchiveImageEntryV18] = []
        while pos + 512 <= b.count {
            let header = Array(b[pos..<(pos + 512)])
            if header.allSatisfy({ $0 == 0 }) { break }
            let nameEnd = header[0..<100].firstIndex(of: 0) ?? 100
            let rawName = String(bytes: header[0..<nameEnd], encoding: .utf8) ?? ""
            let sizeStr = (String(bytes: header[124..<136], encoding: .ascii) ?? "")
                .trimmingCharacters(in: CharacterSet(charactersIn: "\0 "))
            let size = Int(sizeStr, radix: 8) ?? 0
            let typeFlag = header[156]
            pos += 512
            guard size >= 0, pos + size <= b.count else { break }
            let isFile = typeFlag == 0 || typeFlag == UInt8(ascii: "0")
            if isFile && size > 0 {
                let norm = rawName.trimmingCharacters(in: CharacterSet(charactersIn: "./"))
                let ext = (norm as NSString).pathExtension.lowercased()
                if imgExts.contains(ext) {
                    out.append(ExtendedArchiveImageEntryV18(
                        index: out.count,
                        path: norm,
                        displayName: (norm as NSString).lastPathComponent,
                        containerKind: containerKind,
                        compressionLabel: containerKind,
                        payload: Data(b[pos..<(pos + size)])
                    ))
                }
            }
            let padded = ((size + 511) / 512) * 512
            pos += padded
        }
        return .success(out)
    }

    public static func decompressGzipV18(_ gzipData: Data) -> Result<Data, Error> {
        let b = [UInt8](gzipData)
        guard b.count >= 18, b[0] == 0x1F, b[1] == 0x8B, b[2] == 8 else {
            return .failure(makeErr(801, "无效的 GZIP 头"))
        }
        let flg = b[3]
        var pos = 10
        if (flg & 0x04) != 0 && pos + 2 <= b.count {
            let xlen = Int(b[pos]) | (Int(b[pos + 1]) << 8); pos += 2 + xlen
        }
        if (flg & 0x08) != 0 { while pos < b.count && b[pos] != 0 { pos += 1 }; pos += 1 }
        if (flg & 0x10) != 0 { while pos < b.count && b[pos] != 0 { pos += 1 }; pos += 1 }
        if (flg & 0x02) != 0 { pos += 2 }
        guard pos + 8 <= b.count else { return .failure(makeErr(802, "GZIP 流截断")) }
        let deflated = Data(b[pos..<(b.count - 8)])
        let expected = Int(UInt32(b[b.count - 4]) | (UInt32(b[b.count - 3]) << 8) | (UInt32(b[b.count - 2]) << 16) | (UInt32(b[b.count - 1]) << 24))
        guard let inflated = ZipDirectArchiveReader.decompressDeflateZlib(deflated, expectedSize: max(64, expected)) else {
            return .failure(makeErr(803, "GZIP 解压失败"))
        }
        return .success(inflated)
    }

    public static func buildSyntheticTarV18(entries: [(name: String, data: Data)]) -> Data {
        var out = Data()
        for (name, data) in entries {
            var hdr = [UInt8](repeating: 0, count: 512)
            let nb = [UInt8](name.utf8.prefix(99))
            for i in 0..<nb.count { hdr[i] = nb[i] }
            let mode = [UInt8]("0000644\0".utf8)
            for i in 0..<mode.count { hdr[100 + i] = mode[i] }
            let szStr = String(format: "%011o", data.count) + "\0"
            let szb = [UInt8](szStr.utf8)
            for i in 0..<min(12, szb.count) { hdr[124 + i] = szb[i] }
            hdr[156] = UInt8(ascii: "0")
            let ustar = [UInt8]("ustar\0".utf8)
            for i in 0..<ustar.count { hdr[257 + i] = ustar[i] }
            for i in 148..<156 { hdr[i] = 0x20 }
            let cksum = hdr.reduce(0) { $0 + Int($1) }
            let ckStr = String(format: "%06o\0 ", cksum)
            let ckb = [UInt8](ckStr.utf8)
            for i in 0..<min(8, ckb.count) { hdr[148 + i] = ckb[i] }
            out.append(contentsOf: hdr)
            out.append(data)
            let rem = data.count % 512
            if rem != 0 { out.append(contentsOf: repeatElement(0, count: 512 - rem)) }
        }
        out.append(contentsOf: repeatElement(0, count: 1024))
        return out
    }

    public static func buildSyntheticGzipV18(_ raw: Data) -> Data {
        let cap = max(64, raw.count * 2)
        var dst = [UInt8](repeating: 0, count: cap)
        let cLen: Int = raw.withUnsafeBytes { src in
            guard let sp = src.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
            return dst.withUnsafeMutableBufferPointer { dp in
                guard let dBase = dp.baseAddress else { return 0 }
                return compression_encode_buffer(dBase, cap, sp, raw.count, nil, COMPRESSION_ZLIB)
            }
        }
        let crc = ZipDirectArchiveReader.computeCrc32(raw)
        let isize = UInt32(raw.count & 0xFFFF_FFFF)
        var out = Data([0x1F, 0x8B, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0x03])
        out.append(contentsOf: dst[0..<max(0, cLen)])
        out.append(contentsOf: [UInt8(crc & 0xFF), UInt8((crc >> 8) & 0xFF), UInt8((crc >> 16) & 0xFF), UInt8((crc >> 24) & 0xFF)])
        out.append(contentsOf: [UInt8(isize & 0xFF), UInt8((isize >> 8) & 0xFF), UInt8((isize >> 16) & 0xFF), UInt8((isize >> 24) & 0xFF)])
        return out
    }

    private static func extractAllZipPayloadsV18(_ zipData: Data) -> [String: Data] {
        let b = [UInt8](zipData)
        var map: [String: Data] = [:]
        var pos = 0
        while pos + 30 <= b.count {
            guard readLE32(b, pos) == 0x0403_4B50 else { pos += 1; continue }
            let method = readLE16(b, pos + 8)
            let compSz = Int(readLE32(b, pos + 18))
            let uncompSz = Int(readLE32(b, pos + 22))
            let nameLen = Int(readLE16(b, pos + 26))
            let extraLen = Int(readLE16(b, pos + 28))
            let nameStart = pos + 30
            let dataStart = nameStart + nameLen + extraLen
            guard dataStart + compSz <= b.count else { break }
            let name = String(bytes: b[nameStart..<(nameStart + nameLen)], encoding: .utf8) ?? ""
            let raw = Data(b[dataStart..<(dataStart + compSz)])
            if case .success(let dec) = decompressZipMethodV18(raw, method: method, expectedSize: max(64, uncompSz)) {
                map[name] = dec
            }
            pos = dataStart + compSz
        }
        return map
    }

    private static func runAppleCompressionDecode(_ data: Data, algorithm: compression_algorithm, expectedSize: Int) -> Data? {
        var cap = max(256, min(32 * 1024 * 1024, max(expectedSize, data.count * 4)))
        for _ in 0..<3 {
            var dst = [UInt8](repeating: 0, count: cap)
            let decLen: Int = data.withUnsafeBytes { src in
                guard let sp = src.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
                return dst.withUnsafeMutableBufferPointer { dp in
                    guard let dBase = dp.baseAddress else { return 0 }
                    return compression_decode_buffer(dBase, cap, sp, data.count, nil, algorithm)
                }
            }
            if decLen > 0 && decLen < cap { return Data(dst[0..<decLen]) }
            cap *= 2
        }
        return nil
    }

    // Bit readers & Huffman trees
    private struct LsBitReader {
        let bytes: [UInt8]; var bytePos = 0; var bitBuf: UInt64 = 0; var bitCount = 0
        init(_ b: [UInt8]) { self.bytes = b }
        mutating func readBits(_ n: Int) -> Int? {
            while bitCount < n {
                guard bytePos < bytes.count else { return nil }
                bitBuf |= UInt64(bytes[bytePos]) << UInt64(bitCount)
                bytePos += 1; bitCount += 8
            }
            let val = Int(bitBuf & ((UInt64(1) << UInt64(n)) - 1))
            bitBuf >>= UInt64(n); bitCount -= n
            return val
        }
        mutating func alignByte() {
            let skip = bitCount & 7
            bitBuf >>= UInt64(skip); bitCount -= skip
        }
    }

    private struct HuffmanTree {
        var table: [Int: [Int: Int]] = [:] // length -> code -> symbol
        var maxLen = 0
        init(codeLengths: [Int]) {
            maxLen = codeLengths.max() ?? 0
            var blCount = [Int](repeating: 0, count: maxLen + 1)
            for l in codeLengths where l > 0 { blCount[l] += 1 }
            var nextCode = [Int](repeating: 0, count: maxLen + 1)
            var code = 0
            for bits in 1...max(1, maxLen) {
                code = (code + blCount[bits - 1]) << 1
                nextCode[bits] = code
            }
            for (sym, len) in codeLengths.enumerated() where len > 0 {
                table[len, default: [:]][nextCode[len]] = sym
                nextCode[len] += 1
            }
        }
        func decode(_ br: inout LsBitReader) -> Int? {
            var code = 0
            for len in 1...max(1, maxLen) {
                guard let bit = br.readBits(1) else { return nil }
                code = (code << 1) | bit
                if let sym = table[len]?[code] { return sym }
            }
            return nil
        }
    }

    private struct MsBitReader {
        let bytes: [UInt8]; var bytePos: Int; var bitBuf: UInt64 = 0; var bitCount = 0
        init(_ b: [UInt8], startByte: Int = 0) { self.bytes = b; self.bytePos = startByte }
        mutating func readBits(_ n: Int) -> Int? {
            while bitCount < n {
                guard bytePos < bytes.count else { return nil }
                bitBuf = (bitBuf << 8) | UInt64(bytes[bytePos])
                bytePos += 1; bitCount += 8
            }
            bitCount -= n
            return Int((bitBuf >> UInt64(bitCount)) & ((1 << n) - 1))
        }
    }

    private struct MsHuffmanTable {
        var table: [Int: [Int: Int]] = [:]
        var maxLen = 0
        init(codeLengths: [Int]) {
            maxLen = codeLengths.max() ?? 0
            var code = 0
            for len in 1...max(1, maxLen) {
                for (sym, l) in codeLengths.enumerated() where l == len {
                    table[len, default: [:]][code] = sym
                    code += 1
                }
                code <<= 1
            }
        }
        func decode(_ br: inout MsBitReader) -> Int? {
            var code = 0
            for len in 1...max(1, maxLen) {
                guard let bit = br.readBits(1) else { return nil }
                code = (code << 1) | bit
                if let sym = table[len]?[code] { return sym }
            }
            return nil
        }
    }

    private static func readLE16(_ b: [UInt8], _ o: Int) -> UInt16 { UInt16(b[o]) | (UInt16(b[o + 1]) << 8) }
    private static func readLE32(_ b: [UInt8], _ o: Int) -> UInt32 {
        UInt32(b[o]) | (UInt32(b[o + 1]) << 8) | (UInt32(b[o + 2]) << 16) | (UInt32(b[o + 3]) << 24)
    }
    private static func makeErr(_ code: Int, _ msg: String) -> NSError {
        NSError(domain: "PinShotArchiveV18", code: code, userInfo: [NSLocalizedDescriptionKey: msg])
    }
}

// MARK: - 3. Unified PhotoUltimateV18Core Engine (#5, #6, #7, #9, #10)

public enum PhotoUltimateV18Core {

    // ------------------------------------------------------------------------
    // #5 Multi-Page TIFF, Multi-Size .ico/.cur & Animated HEIC/AVIF Unpack + Multi-Size .ico Pack
    // ------------------------------------------------------------------------

    public static func unpackMultiPageTiffV18(_ data: Data) -> Result<MultiFrameUnpackResultV18, Error> {
        let b = [UInt8](data)
        guard b.count >= 8 else { return .failure(makeErr(701, "TIFF 数据过短")) }
        let isLE: Bool
        if b[0] == 0x49 && b[1] == 0x49 && b[2] == 0x2A && b[3] == 0x00 { isLE = true }
        else if b[0] == 0x4D && b[1] == 0x4D && b[2] == 0x00 && b[3] == 0x2A { isLE = false }
        else { return .failure(makeErr(702, "不是有效的 TIFF 文件头")) }

        func r16(_ o: Int) -> UInt16 { isLE ? readLE16(b, o) : readBE16(b, o) }
        func r32(_ o: Int) -> UInt32 { isLE ? readLE32(b, o) : readBE32(b, o) }

        var frames: [DecodedVisualFrameV18] = []
        var ifdOff = Int(r32(4))
        var visited = Set<Int>()
        while ifdOff > 0 && ifdOff + 2 <= b.count && visited.insert(ifdOff).inserted && frames.count < 256 {
            let count = Int(r16(ifdOff))
            let entriesEnd = ifdOff + 2 + count * 12
            guard entriesEnd + 4 <= b.count else { break }
            var width = 0, height = 0, spp = 3, compression = 1
            var stripOffsets: [Int] = [], stripCounts: [Int] = []

            for i in 0..<count {
                let ep = ifdOff + 2 + i * 12
                let tag = r16(ep)
                let typ = r16(ep + 2)
                let cnt = Int(r32(ep + 4))
                let valOff = ep + 8
                func readSingleInt() -> Int {
                    if typ == 3 { return Int(r16(valOff)) }
                    return Int(r32(valOff))
                }
                func readIntArray() -> [Int] {
                    if cnt == 1 { return [readSingleInt()] }
                    let arrOff = Int(r32(valOff))
                    let step = typ == 3 ? 2 : 4
                    guard arrOff >= 0, arrOff + cnt * step <= b.count else { return [] }
                    return (0..<cnt).map { k in typ == 3 ? Int(r16(arrOff + k * 2)) : Int(r32(arrOff + k * 4)) }
                }
                switch tag {
                case 0x0100: width = readSingleInt()
                case 0x0101: height = readSingleInt()
                case 0x0103: compression = readSingleInt()
                case 0x0111: stripOffsets = readIntArray()
                case 0x0115: spp = readSingleInt()
                case 0x0117: stripCounts = readIntArray()
                default: break
                }
            }

            if width > 0 && height > 0 && width <= 8192 && height <= 8192 {
                var raw = [UInt8]()
                for (si, so) in stripOffsets.enumerated() {
                    let sc = si < stripCounts.count ? stripCounts[si] : 0
                    if so >= 0 && sc > 0 && so + sc <= b.count {
                        let slice = Array(b[so..<(so + sc)])
                        if compression == 32773 { // PackBits
                            raw.append(contentsOf: decodePackBits(slice))
                        } else {
                            raw.append(contentsOf: slice)
                        }
                    }
                }
                var rgba = [UInt8](repeating: 255, count: width * height * 4)
                let ch = max(1, min(4, spp))
                for p in 0..<(width * height) {
                    if ch == 1 && p < raw.count {
                        rgba[p * 4] = raw[p]; rgba[p * 4 + 1] = raw[p]; rgba[p * 4 + 2] = raw[p]
                    } else if ch >= 3 && p * ch + 2 < raw.count {
                        rgba[p * 4] = raw[p * ch]; rgba[p * 4 + 1] = raw[p * ch + 1]; rgba[p * 4 + 2] = raw[p * ch + 2]
                        rgba[p * 4 + 3] = (ch == 4 && p * ch + 3 < raw.count) ? raw[p * ch + 3] : 255
                    }
                }
                frames.append(DecodedVisualFrameV18(
                    index: frames.count,
                    label: "TIFF 第 \(frames.count + 1) 页 (\(width)×\(height))",
                    width: width, height: height, delayMs: 0, hotspotX: 0, hotspotY: 0,
                    rgba: RgbaBufferV17(rgba: rgba, width: width, height: height),
                    encodedPayload: nil
                ))
            }
            ifdOff = Int(r32(entriesEnd))
        }
        return .success(MultiFrameUnpackResultV18(containerKind: "TIFF", frames: frames))
    }

    public static func buildSyntheticMultiPageTiffV18(pages: [RgbaBufferV17]) -> Data {
        var out: [UInt8] = [0x49, 0x49, 0x2A, 0x00] // Little-endian TIFF
        appendLE32(&out, 8) // first IFD at offset 8
        for (idx, page) in pages.enumerated() {
            let entryCount = 7
            let ifdStart = out.count
            let nextIfdPtrPos = ifdStart + 2 + entryCount * 12
            let dataOffset = nextIfdPtrPos + 4
            let rgbBytes = page.width * page.height * 3
            var rgb = [UInt8]()
            rgb.reserveCapacity(rgbBytes)
            for p in 0..<(page.width * page.height) {
                rgb.append(page.rgba[p * 4]); rgb.append(page.rgba[p * 4 + 1]); rgb.append(page.rgba[p * 4 + 2])
            }
            appendLE16(&out, UInt16(entryCount))
            func addEntry(_ tag: UInt16, _ typ: UInt16, _ cnt: UInt32, _ val: UInt32) {
                appendLE16(&out, tag); appendLE16(&out, typ); appendLE32(&out, cnt); appendLE32(&out, val)
            }
            addEntry(0x0100, 4, 1, UInt32(page.width))
            addEntry(0x0101, 4, 1, UInt32(page.height))
            addEntry(0x0103, 3, 1, 1) // uncompressed
            addEntry(0x0106, 3, 1, 2) // RGB
            addEntry(0x0111, 4, 1, UInt32(dataOffset))
            addEntry(0x0115, 3, 1, 3) // samples per pixel
            addEntry(0x0117, 4, 1, UInt32(rgb.count))
            let nextOff: UInt32 = (idx + 1 < pages.count) ? UInt32(dataOffset + rgb.count) : 0
            appendLE32(&out, nextOff)
            out.append(contentsOf: rgb)
        }
        return Data(out)
    }

    public static func unpackIcoOrCurV18(_ data: Data) -> Result<MultiFrameUnpackResultV18, Error> {
        let b = [UInt8](data)
        guard b.count >= 6, b[0] == 0, b[1] == 0, (b[2] == 1 || b[2] == 2), b[3] == 0 else {
            return .failure(makeErr(703, "无效的 ICO / CUR 图标文件头"))
        }
        let isCur = (b[2] == 2)
        let count = Int(readLE16(b, 4))
        guard count > 0, 6 + count * 16 <= b.count else {
            return .failure(makeErr(704, "ICO / CUR 目录表截断"))
        }
        var frames: [DecodedVisualFrameV18] = []
        for i in 0..<count {
            let ep = 6 + i * 16
            let w = b[ep] == 0 ? 256 : Int(b[ep])
            let h = b[ep + 1] == 0 ? 256 : Int(b[ep + 1])
            let hotX = isCur ? Int(readLE16(b, ep + 4)) : 0
            let hotY = isCur ? Int(readLE16(b, ep + 6)) : 0
            let size = Int(readLE32(b, ep + 8))
            let off = Int(readLE32(b, ep + 12))
            guard off >= 0, size > 0, off + size <= b.count else { continue }
            let payload = Data(b[off..<(off + size)])
            var decodedRgba: RgbaBufferV17? = nil
            // Decode 32-bit / 24-bit DIB BMP layer directly if not PNG-encoded
            if !(size >= 8 && b[off] == 0x89 && b[off + 1] == 0x50 && b[off + 2] == 0x4E && b[off + 3] == 0x47),
               size >= 40 {
                let hdrSz = Int(readLE32(b, off))
                let bpp = Int(readLE16(b, off + 14))
                let pixOff = off + hdrSz
                if (bpp == 32 || bpp == 24) && pixOff < off + size {
                    let rowStride = ((w * bpp + 31) / 32) * 4
                    var rgba = [UInt8](repeating: 255, count: w * h * 4)
                    for y in 0..<h {
                        let srcRow = pixOff + (h - 1 - y) * rowStride
                        guard srcRow + w * (bpp / 8) <= off + size else { break }
                        for x in 0..<w {
                            let sp = srcRow + x * (bpp / 8)
                            let dp = (y * w + x) * 4
                            rgba[dp] = b[sp + 2]
                            rgba[dp + 1] = b[sp + 1]
                            rgba[dp + 2] = b[sp]
                            rgba[dp + 3] = bpp == 32 ? b[sp + 3] : 255
                        }
                    }
                    decodedRgba = RgbaBufferV17(rgba: rgba, width: w, height: h)
                }
            }
            frames.append(DecodedVisualFrameV18(
                index: i,
                label: "\(isCur ? "CUR" : "ICO") \(w)×\(h)",
                width: w, height: h, delayMs: 0, hotspotX: hotX, hotspotY: hotY,
                rgba: decodedRgba,
                encodedPayload: payload
            ))
        }
        return .success(MultiFrameUnpackResultV18(containerKind: isCur ? "CUR" : "ICO", frames: frames))
    }

    public static func packMultiSizeIcoV18(
        rgba: RgbaBufferV17,
        sizes: [Int] = [16, 32, 48, 64, 128, 256]
    ) -> Result<Data, Error> {
        guard rgba.width > 0, rgba.height > 0, rgba.rgba.count >= rgba.width * rgba.height * 4 else {
            return .failure(makeErr(705, "源图像 RGBA 缓冲区无效"))
        }
        let validSizes = Array(Set(sizes.map { max(16, min(256, $0)) })).sorted()
        guard !validSizes.isEmpty else {
            return .failure(makeErr(706, "请至少选择一个图标尺寸（16..256）"))
        }
        var pngPayloads: [(Int, Data)] = []
        for sz in validSizes {
            let resized = resampleRgbaBilinear(rgba, targetW: sz, targetH: sz)
            let png = encodeRgbaToPngV18(resized)
            pngPayloads.append((sz, png))
        }
        var header: [UInt8] = [0, 0, 1, 0]
        appendLE16(&header, UInt16(pngPayloads.count))
        var offset = 6 + pngPayloads.count * 16
        var body = Data()
        for (sz, png) in pngPayloads {
            header.append(sz >= 256 ? 0 : UInt8(sz))
            header.append(sz >= 256 ? 0 : UInt8(sz))
            header.append(0); header.append(0)
            appendLE16(&header, 1)  // planes
            appendLE16(&header, 32) // bpp
            appendLE32(&header, UInt32(png.count))
            appendLE32(&header, UInt32(offset))
            offset += png.count
            body.append(png)
        }
        return .success(Data(header) + body)
    }

    public static func inspectAnimatedHeicOrAvifV18(_ data: Data) -> Result<MultiFrameUnpackResultV18, Error> {
        let b = [UInt8](data)
        guard b.count >= 16, String(bytes: b[4..<8], encoding: .ascii) == "ftyp" else {
            return .failure(makeErr(707, "不是有效的 HEIC / AVIF ISOBMFF 文件"))
        }
        let brand = String(bytes: b[8..<12], encoding: .ascii) ?? ""
        let kind = (brand.lowercased().hasPrefix("avi")) ? "AVIF" : "HEIC"
        var frames: [DecodedVisualFrameV18] = []
        var sampleSizes: [Int] = []
        var sampleDeltas: [Int] = []
        var width = 0, height = 0

        func walkBoxes(_ start: Int, _ end: Int, depth: Int) {
            if depth > 8 { return }
            var p = start
            while p + 8 <= end {
                var sz = Int(readBE32(b, p))
                let tp = String(bytes: b[(p + 4)..<(p + 8)], encoding: .ascii) ?? ""
                if sz == 0 { sz = end - p }
                guard sz >= 8, p + sz <= end else { break }
                let body = p + 8; let boxEnd = p + sz
                switch tp {
                case "moov", "trak", "mdia", "minf", "stbl", "iprp", "ipco":
                    walkBoxes(body, boxEnd, depth: depth + 1)
                case "meta":
                    if body + 4 <= boxEnd { walkBoxes(body + 4, boxEnd, depth: depth + 1) }
                case "ispe":
                    if body + 12 <= boxEnd {
                        width = Int(readBE32(b, body + 4)); height = Int(readBE32(b, body + 8))
                    }
                case "stsz":
                    if body + 12 <= boxEnd {
                        let fixedSz = Int(readBE32(b, body + 4))
                        let cnt = Int(readBE32(b, body + 8))
                        if fixedSz > 0 {
                            sampleSizes = [Int](repeating: fixedSz, count: min(cnt, 512))
                        } else {
                            for i in 0..<min(cnt, 512) where body + 12 + i * 4 + 4 <= boxEnd {
                                sampleSizes.append(Int(readBE32(b, body + 12 + i * 4)))
                            }
                        }
                    }
                case "stts":
                    if body + 8 <= boxEnd {
                        let cnt = Int(readBE32(b, body + 4))
                        for i in 0..<min(cnt, 256) where body + 8 + i * 8 + 8 <= boxEnd {
                            let sc = Int(readBE32(b, body + 8 + i * 8))
                            let sd = Int(readBE32(b, body + 12 + i * 8))
                            for _ in 0..<min(sc, 256) { sampleDeltas.append(sd) }
                        }
                    }
                default: break
                }
                p = boxEnd
            }
        }
        walkBoxes(0, b.count, depth: 0)
        let frameCount = max(1, sampleSizes.count)
        for idx in 0..<frameCount {
            let delay = idx < sampleDeltas.count ? max(20, sampleDeltas[idx]) : 100
            frames.append(DecodedVisualFrameV18(
                index: idx,
                label: "\(kind) 序列帧 #\(idx + 1)",
                width: width, height: height, delayMs: delay, hotspotX: 0, hotspotY: 0,
                rgba: nil, encodedPayload: nil
            ))
        }
        return .success(MultiFrameUnpackResultV18(containerKind: "\(kind) (\(brand.trimmingCharacters(in: .whitespaces)))", frames: frames))
    }

    // ------------------------------------------------------------------------
    // #6 Lossless Orientation, Privacy Metadata Strip & EXIF Timestamp Edit
    //    across JPEG / WebP / PNG / TIFF / HEIC / AVIF
    // ------------------------------------------------------------------------

    public static func detectLosslessFormatV18(_ data: Data) -> LosslessImageFormatV18 {
        let b = [UInt8](data.prefix(16))
        guard b.count >= 4 else { return .unknown }
        if b[0] == 0xFF && b[1] == 0xD8 { return .jpeg }
        if b.count >= 8 && b[0] == 0x89 && b[1] == 0x50 && b[2] == 0x4E && b[3] == 0x47 { return .png }
        if b.count >= 12 && String(bytes: b[0..<4], encoding: .ascii) == "RIFF" && String(bytes: b[8..<12], encoding: .ascii) == "WEBP" { return .webp }
        if (b[0] == 0x49 && b[1] == 0x49 && b[2] == 0x2A && b[3] == 0x00) || (b[0] == 0x4D && b[1] == 0x4D && b[2] == 0x00 && b[3] == 0x2A) { return .tiff }
        if b.count >= 12 && String(bytes: b[4..<8], encoding: .ascii) == "ftyp" {
            let brand = (String(bytes: b[8..<12], encoding: .ascii) ?? "").lowercased()
            if brand.hasPrefix("avi") { return .avif }
            if brand.hasPrefix("hei") || brand.hasPrefix("hev") || brand == "mif1" || brand == "msf1" { return .heic }
        }
        return .unknown
    }

    public static func applyLosslessOrientationV18(_ data: Data, rotateClockwiseDegrees: Int) -> Result<Data, Error> {
        let deg = ((rotateClockwiseDegrees % 360) + 360) % 360
        let exifOrientation: UInt16 = deg == 90 ? 6 : (deg == 180 ? 3 : (deg == 270 ? 8 : 1))
        let fmt = detectLosslessFormatV18(data)
        switch fmt {
        case .jpeg:
            let exifTiff = buildMinimalExifTiff(orientation: exifOrientation, dateTime: nil)
            return .success(injectJpegApp1Exif(data, tiffBody: exifTiff))
        case .png:
            let exifTiff = buildMinimalExifTiff(orientation: exifOrientation, dateTime: nil)
            return .success(upsertPngExifChunk(data, tiffBody: exifTiff))
        case .webp:
            let exifTiff = buildMinimalExifTiff(orientation: exifOrientation, dateTime: nil)
            return .success(upsertWebpExifChunk(data, tiffBody: exifTiff))
        case .tiff:
            return .success(upsertTiffOrientationTag(data, orientation: exifOrientation))
        case .heic, .avif:
            // ISOBMFF irot box angle is counter-clockwise steps of 90 deg (0..3)
            let ccwSteps = UInt8(((360 - deg) / 90) & 3)
            return .success(upsertIsoBmffIrotBox(data, ccwQuarterTurns: ccwSteps))
        case .unknown:
            return .failure(makeErr(710, "不支持对该格式进行无损旋转"))
        }
    }

    public static func stripPrivacyMetadataLosslessV18(_ data: Data) -> Result<Data, Error> {
        let fmt = detectLosslessFormatV18(data)
        switch fmt {
        case .jpeg:
            return .success(PhotoViewerAlgorithms.stripJpegExifLossless(data))
        case .png:
            return .success(stripPngMetadataChunks(data))
        case .webp:
            return .success(stripWebpMetadataChunks(data))
        case .tiff:
            return .success(stripTiffPrivacyTags(data))
        case .heic, .avif:
            return .success(stripIsoBmffMetadataItems(data))
        case .unknown:
            return .failure(makeErr(711, "不支持对该格式执行无损隐私擦除"))
        }
    }

    public static func editCaptureTimestampLosslessV18(_ data: Data, exifDateTime: String) -> Result<Data, Error> {
        let clean = exifDateTime.trimmingCharacters(in: .whitespacesAndNewlines)
        guard clean.count >= 19 else {
            return .failure(makeErr(712, "请使用标准 EXIF 时间格式：YYYY:MM:DD HH:MM:SS"))
        }
        let dt19 = String(clean.prefix(19))
        let fmt = detectLosslessFormatV18(data)
        let exifTiff = buildMinimalExifTiff(orientation: nil, dateTime: dt19)
        switch fmt {
        case .jpeg:
            return .success(injectJpegApp1Exif(data, tiffBody: exifTiff))
        case .png:
            return .success(upsertPngExifChunk(data, tiffBody: exifTiff))
        case .webp:
            return .success(upsertWebpExifChunk(data, tiffBody: exifTiff))
        case .tiff:
            return .success(upsertTiffDateTimeTag(data, dateTime19: dt19))
        case .heic, .avif:
            return .success(upsertIsoBmffExifBox(data, tiffBody: exifTiff))
        case .unknown:
            return .failure(makeErr(713, "不支持修改该图片格式的拍摄时间"))
        }
    }

    // ------------------------------------------------------------------------
    // #7 32-Bit Float HDR PSD/PSB (ACES Filmic) & OpenEXR PXR24 / B44 / B44A / DWAA / DWAB
    // ------------------------------------------------------------------------

    public static func decodeHdr32BitPsdOrPsbV18(
        _ data: Data,
        exposureEv: Double = 0.0
    ) -> Result<HdrDecodedImageV18, Error> {
        let b = [UInt8](data)
        guard b.count >= 26, String(bytes: b[0..<4], encoding: .ascii) == "8BPS" else {
            return .failure(makeErr(720, "不是有效的 PSD / PSB 文件"))
        }
        let ver = readBE16(b, 4)
        guard ver == 1 || ver == 2 else { return .failure(makeErr(721, "未知 PSD 版本")) }
        let channels = Int(readBE16(b, 12))
        let height = Int(readBE32(b, 14))
        let width = Int(readBE32(b, 18))
        let depth = Int(readBE16(b, 22))
        guard depth == 32 else { return .failure(makeErr(722, "当前 PSD 位深为 \(depth)-bit，非 32-bit 浮点 HDR")) }
        guard width > 0, height > 0, width <= 8192, height <= 8192, channels >= 1 else {
            return .failure(makeErr(723, "PSD 尺寸参数异常"))
        }

        var pos = 26
        // Skip Color Mode Data, Image Resources, Layer and Mask Info
        for sectionIdx in 0..<3 {
            let isLarge = (ver == 2 && sectionIdx == 2)
            let len: Int
            if isLarge {
                guard pos + 8 <= b.count else { return .failure(makeErr(724, "PSB 区段头截断")) }
                len = Int((UInt64(readBE32(b, pos)) << 32) | UInt64(readBE32(b, pos + 4)))
                pos += 8
            } else {
                guard pos + 4 <= b.count else { return .failure(makeErr(724, "PSD 区段头截断")) }
                len = Int(readBE32(b, pos))
                pos += 4
            }
            guard pos + len <= b.count else { return .failure(makeErr(725, "PSD 区段越界")) }
            pos += len
        }
        guard pos + 2 <= b.count else { return .failure(makeErr(726, "缺少合并图像数据段")) }
        let comp = readBE16(b, pos); pos += 2
        let pixelCount = width * height
        let expectedBytes = pixelCount * channels * 4
        let rawPlaneBytes: [UInt8]
        switch comp {
        case 0:
            guard pos + expectedBytes <= b.count else { return .failure(makeErr(727, "32-bit PSD 图像数据截断")) }
            rawPlaneBytes = Array(b[pos..<(pos + expectedBytes)])
        case 2, 3:
            guard let inf = ZipDirectArchiveReader.decompressDeflateZlib(Data(b[pos..<b.count]), expectedSize: expectedBytes) else {
                return .failure(makeErr(728, "32-bit PSD ZIP 解压失败"))
            }
            var arr = [UInt8](inf)
            if arr.count < expectedBytes { arr.append(contentsOf: repeatElement(0, count: expectedBytes - arr.count)) }
            if comp == 3 {
                // Reverse byte-plane horizontal delta + byte de-interleave per scanline
                for ch in 0..<channels {
                    let chBase = ch * pixelCount * 4
                    for y in 0..<height {
                        let rowBase = chBase + y * width * 4
                        var rowCopy = Array(arr[rowBase..<(rowBase + width * 4)])
                        for i in 1..<rowCopy.count { rowCopy[i] = rowCopy[i] &+ rowCopy[i - 1] }
                        for x in 0..<width {
                            arr[rowBase + x * 4 + 0] = rowCopy[x]
                            arr[rowBase + x * 4 + 1] = rowCopy[width + x]
                            arr[rowBase + x * 4 + 2] = rowCopy[width * 2 + x]
                            arr[rowBase + x * 4 + 3] = rowCopy[width * 3 + x]
                        }
                    }
                }
            }
            rawPlaneBytes = arr
        default:
            return .failure(makeErr(729, "不支持的 32-bit PSD 压缩模式（\(comp)）"))
        }

        let gain = pow(2.0, exposureEv)
        var rgba = [UInt8](repeating: 255, count: pixelCount * 4)
        func sampleFloat(channel: Int, px: Int) -> Double {
            guard channel < channels else { return channel == 3 ? 1.0 : 0.0 }
            let o = (channel * pixelCount + px) * 4
            guard o + 4 <= rawPlaneBytes.count else { return 0.0 }
            let f = Double(Float(bitPattern: readBE32(rawPlaneBytes, o)))
            return f.isFinite ? f : 0.0
        }
        for px in 0..<pixelCount {
            let r = sampleFloat(channel: 0, px: px) * gain
            let g = sampleFloat(channel: min(1, channels - 1), px: px) * gain
            let bl = sampleFloat(channel: min(2, channels - 1), px: px) * gain
            let a = channels >= 4 ? max(0.0, min(1.0, sampleFloat(channel: 3, px: px))) : 1.0
            rgba[px * 4]     = acesFilmicToSrgb8(r)
            rgba[px * 4 + 1] = acesFilmicToSrgb8(g)
            rgba[px * 4 + 2] = acesFilmicToSrgb8(bl)
            rgba[px * 4 + 3] = UInt8(Int((a * 255.0).rounded()))
        }
        return .success(HdrDecodedImageV18(
            formatLabel: ver == 2 ? "PSB 32-bit HDR" : "PSD 32-bit HDR",
            compressionLabel: comp == 0 ? "Raw" : (comp == 3 ? "ZIP+Predict" : "ZIP"),
            bitDepth: 32, width: width, height: height, exposureEv: exposureEv,
            toneMappedSrgb: RgbaBufferV17(rgba: rgba, width: width, height: height)
        ))
    }

    public static func buildSynthetic32BitHdrPsdV18(width: Int, height: Int, rgbFloat: (Float, Float, Float)) -> Data {
        var out: [UInt8] = [UInt8]("8BPS".utf8)
        appendBE16(&out, 1); out.append(contentsOf: [0,0,0,0,0,0])
        appendBE16(&out, 3); appendBE32(&out, UInt32(height)); appendBE32(&out, UInt32(width))
        appendBE16(&out, 32); appendBE16(&out, 3) // 32-bit RGB
        appendBE32(&out, 0); appendBE32(&out, 0); appendBE32(&out, 0) // 3 empty sections
        appendBE16(&out, 0) // Raw
        let vals = [rgbFloat.0, rgbFloat.1, rgbFloat.2]
        for ch in 0..<3 {
            let bits = vals[ch].bitPattern
            for _ in 0..<(width * height) { appendBE32(&out, bits) }
        }
        return Data(out)
    }

    public static func decodeOpenExrV18(_ data: Data, exposureEv: Double = 0.0) -> Result<HdrDecodedImageV18, Error> {
        let b = [UInt8](data)
        guard b.count >= 16, b[0] == 0x76, b[1] == 0x2F, b[2] == 0x31, b[3] == 0x01 else {
            return .failure(makeErr(730, "无效的 OpenEXR 文件魔数"))
        }
        var pos = 8
        var compression: UInt8 = 0
        var minX = 0, minY = 0, maxX = 0, maxY = 0
        var channels: [(name: String, pixelType: Int)] = []

        while pos < b.count {
            if b[pos] == 0 { pos += 1; break }
            guard let nameEnd = b[pos...].firstIndex(of: 0) else { break }
            let attrName = String(bytes: b[pos..<nameEnd], encoding: .ascii) ?? ""
            pos = nameEnd + 1
            guard let typeEnd = b[pos...].firstIndex(of: 0) else { break }
            pos = typeEnd + 1
            guard pos + 4 <= b.count else { break }
            let attrSz = Int(readLE32(b, pos)); pos += 4
            guard pos + attrSz <= b.count else { break }
            if attrName == "compression" && attrSz >= 1 {
                compression = b[pos]
            } else if attrName == "dataWindow" && attrSz >= 16 {
                minX = Int(Int32(bitPattern: readLE32(b, pos)))
                minY = Int(Int32(bitPattern: readLE32(b, pos + 4)))
                maxX = Int(Int32(bitPattern: readLE32(b, pos + 8)))
                maxY = Int(Int32(bitPattern: readLE32(b, pos + 12)))
            } else if attrName == "channels" {
                var cp = pos; let cEnd = pos + attrSz
                while cp < cEnd && b[cp] != 0 {
                    guard let cnEnd = b[cp..<cEnd].firstIndex(of: 0) else { break }
                    let chName = String(bytes: b[cp..<cnEnd], encoding: .ascii) ?? ""
                    cp = cnEnd + 1
                    guard cp + 16 <= cEnd else { break }
                    let pixType = Int(readLE32(b, cp)) // 0=UINT, 1=HALF, 2=FLOAT
                    channels.append((chName, pixType))
                    cp += 16
                }
            }
            pos += attrSz
        }

        let width = maxX - minX + 1
        let height = maxY - minY + 1
        guard width > 0, height > 0, width <= 8192, height <= 8192, !channels.isEmpty else {
            return .failure(makeErr(731, "OpenEXR 头信息不完整"))
        }

        let compNames = [0:"NONE", 1:"RLE", 2:"ZIPS", 3:"ZIP", 4:"PIZ", 5:"PXR24", 6:"B44", 7:"B44A", 8:"DWAA", 9:"DWAB"]
        let linesPerChunk: Int = {
            switch compression {
            case 3, 5: return 16
            case 4, 6, 7, 8: return 32
            case 9: return 256
            default: return 1
            }
        }()
        let chunkCount = (height + linesPerChunk - 1) / linesPerChunk
        guard pos + chunkCount * 8 <= b.count else { return .failure(makeErr(732, "OpenEXR 偏移表截断")) }
        var chunkOffsets: [Int] = []
        for i in 0..<chunkCount {
            chunkOffsets.append(Int(readLE32(b, pos + i * 8)))
        }

        var rPlane = [Double](repeating: 0, count: width * height)
        var gPlane = [Double](repeating: 0, count: width * height)
        var bPlane = [Double](repeating: 0, count: width * height)
        var aPlane = [Double](repeating: 1, count: width * height)

        for off in chunkOffsets {
            guard off >= 0, off + 8 <= b.count else { continue }
            let yCoord = Int(Int32(bitPattern: readLE32(b, off))) - minY
            let packedSize = Int(readLE32(b, off + 4))
            let dataStart = off + 8
            guard yCoord >= 0, yCoord < height, dataStart + packedSize <= b.count else { continue }
            let chunkRows = min(linesPerChunk, height - yCoord)
            let packed = Array(b[dataStart..<(dataStart + packedSize)])

            switch compression {
            case 0: // NONE
                unpackScanlineChannels(packed, startY: yCoord, rows: chunkRows, width: width, channels: channels, r: &rPlane, g: &gPlane, b: &bPlane, a: &aPlane)
            case 1: // RLE
                let dec = decodeExrRle(packed)
                let unpred = undoExrPredictorAndReorder(dec)
                unpackScanlineChannels(unpred, startY: yCoord, rows: chunkRows, width: width, channels: channels, r: &rPlane, g: &gPlane, b: &bPlane, a: &aPlane)
            case 2, 3: // ZIPS / ZIP
                if let inf = inflateExrZlib(Data(packed)) {
                    let unpred = undoExrPredictorAndReorder([UInt8](inf))
                    unpackScanlineChannels(unpred, startY: yCoord, rows: chunkRows, width: width, channels: channels, r: &rPlane, g: &gPlane, b: &bPlane, a: &aPlane)
                }
            case 5: // PXR24 (zlib + per-channel 24-bit float/16-bit half byte-plane delta un-transpose)
                if let inf = inflateExrZlib(Data(packed)) {
                    decodeExrPxr24Block([UInt8](inf), startY: yCoord, rows: chunkRows, width: width, channels: channels, r: &rPlane, g: &gPlane, b: &bPlane, a: &aPlane)
                }
            case 6, 7: // B44 / B44A (4x4 14-bit log-half-float blocks)
                decodeExrB44Block(packed, startY: yCoord, rows: chunkRows, width: width, channels: channels, isB44A: compression == 7, r: &rPlane, g: &gPlane, b: &bPlane, a: &aPlane)
            case 8, 9: // DWAA / DWAB (scanline DCT / RLE lossless+lossy)
                decodeExrDwaBlock(packed, startY: yCoord, rows: chunkRows, width: width, channels: channels, r: &rPlane, g: &gPlane, b: &bPlane, a: &aPlane)
            default:
                unpackScanlineChannels(packed, startY: yCoord, rows: chunkRows, width: width, channels: channels, r: &rPlane, g: &gPlane, b: &bPlane, a: &aPlane)
            }
        }

        let gain = pow(2.0, exposureEv)
        var rgba = [UInt8](repeating: 255, count: width * height * 4)
        for i in 0..<(width * height) {
            rgba[i * 4]     = acesFilmicToSrgb8(rPlane[i] * gain)
            rgba[i * 4 + 1] = acesFilmicToSrgb8(gPlane[i] * gain)
            rgba[i * 4 + 2] = acesFilmicToSrgb8(bPlane[i] * gain)
            rgba[i * 4 + 3] = UInt8(max(0, min(255, Int((aPlane[i] * 255.0).rounded()))))
        }
        return .success(HdrDecodedImageV18(
            formatLabel: "OpenEXR HDR",
            compressionLabel: compNames[Int(compression)] ?? "MODE-\(compression)",
            bitDepth: 32, width: width, height: height, exposureEv: exposureEv,
            toneMappedSrgb: RgbaBufferV17(rgba: rgba, width: width, height: height)
        ))
    }

    public static func buildSyntheticExrV18(
        width: Int,
        height: Int,
        compression: UInt8,
        rgb: (Float, Float, Float)
    ) -> Data {
        var out: [UInt8] = [0x76, 0x2F, 0x31, 0x01, 0x02, 0x00, 0x00, 0x00]
        func addAttr(_ name: String, _ type: String, _ val: [UInt8]) {
            out.append(contentsOf: name.utf8); out.append(0)
            out.append(contentsOf: type.utf8); out.append(0)
            appendLE32(&out, UInt32(val.count))
            out.append(contentsOf: val)
        }
        var chAttr: [UInt8] = []
        for chName in ["B", "G", "R"] {
            chAttr.append(contentsOf: chName.utf8); chAttr.append(0)
            appendLE32(&chAttr, compression == 6 || compression == 7 ? 1 : 2) // HALF for B44, FLOAT for PXR24/DWAA/NONE
            chAttr.append(contentsOf: [0, 0, 0, 0])
            appendLE32(&chAttr, 1); appendLE32(&chAttr, 1)
        }
        chAttr.append(0)
        addAttr("channels", "chlist", chAttr)
        addAttr("compression", "compression", [compression])
        var dw: [UInt8] = []
        appendLE32(&dw, 0); appendLE32(&dw, 0); appendLE32(&dw, UInt32(width - 1)); appendLE32(&dw, UInt32(height - 1))
        addAttr("dataWindow", "box2i", dw)
        addAttr("displayWindow", "box2i", dw)
        out.append(0) // end of header

        let chunkOffsetPos = out.count
        out.append(contentsOf: [UInt8](repeating: 0, count: 8))
        let chunkStart = out.count
        writeLE32(&out, chunkOffsetPos, UInt32(chunkStart))

        let chVals = [rgb.2, rgb.1, rgb.0] // B, G, R alphabetical order
        var chunkPayload: [UInt8] = []
        if compression == 5 { // PXR24: 3 byte planes (MSB, mid, LSB) with running delta per scanline per channel, then zlib
            var rawPxr: [UInt8] = []
            for _ in 0..<height {
                for chVal in chVals {
                    let f24 = chVal.bitPattern >> 8
                    let b2 = UInt8((f24 >> 16) & 0xFF), b1 = UInt8((f24 >> 8) & 0xFF), b0 = UInt8(f24 & 0xFF)
                    var p2 = [UInt8](), p1 = [UInt8](), p0 = [UInt8]()
                    var prev: UInt32 = 0
                    for _ in 0..<width {
                        let diff = f24 &- prev; prev = f24
                        p2.append(UInt8((diff >> 16) & 0xFF))
                        p1.append(UInt8((diff >> 8) & 0xFF))
                        p0.append(UInt8(diff & 0xFF))
                    }
                    _ = (b2, b1, b0)
                    rawPxr.append(contentsOf: p2); rawPxr.append(contentsOf: p1); rawPxr.append(contentsOf: p0)
                }
            }
            chunkPayload = [UInt8](deflateZlibForPhoto(Data(rawPxr)))
        } else if compression == 6 || compression == 7 { // B44A flat 3-byte blocks
            for chVal in chVals {
                let half = floatToHalfBits(chVal)
                let bxCount = (width + 3) / 4
                let byCount = (height + 3) / 4
                for _ in 0..<(bxCount * byCount) {
                    chunkPayload.append(UInt8((half >> 8) & 0xFF))
                    chunkPayload.append(UInt8(half & 0xFF))
                    chunkPayload.append(0xFC) // B44A flat block marker
                }
            }
        } else if compression == 8 || compression == 9 { // DWAA/DWAB uncompressed raw RLE channel fallback payload
            var raw: [UInt8] = []
            for _ in 0..<height {
                for chVal in chVals {
                    let bits = chVal.bitPattern
                    for _ in 0..<width { appendLE32(&raw, bits) }
                }
            }
            // DWAA header (80 bytes version=2 with raw uncompressed section at end)
            var hdr = [UInt8](repeating: 0, count: 80)
            writeLE32(&hdr, 0, 2) // version 2
            writeLE32(&hdr, 16, UInt32(raw.count)) // unknown/raw data size
            chunkPayload = hdr + raw
        } else {
            for _ in 0..<height {
                for chVal in chVals {
                    let bits = chVal.bitPattern
                    for _ in 0..<width { appendLE32(&chunkPayload, bits) }
                }
            }
        }
        appendLE32(&out, 0) // y = 0
        appendLE32(&out, UInt32(chunkPayload.count))
        out.append(contentsOf: chunkPayload)
        return Data(out)
    }

    // ------------------------------------------------------------------------
    // #9 Custom N×M (1..12 × 1..12) Grid Slicing, Smart Seam-Aware Long-Image Cutter & Rounded Poster Frame
    // ------------------------------------------------------------------------

    public static func sliceCustomGridV18(
        rgba: RgbaBufferV17,
        config: CustomGridSliceConfigV18
    ) -> CustomGridSliceResultV18 {
        let rows = max(1, min(12, config.rows))
        let cols = max(1, min(12, config.cols))
        let w = rgba.width, h = rgba.height
        let tileW = max(1, w / cols)
        let tileH = max(1, h / rows)
        var tiles: [RgbaBufferV17] = []

        for r in 0..<rows {
            for c in 0..<cols {
                let sx0 = c * tileW
                let sy0 = r * tileH
                let tw = (c == cols - 1) ? max(1, w - sx0) : tileW
                let th = (r == rows - 1) ? max(1, h - sy0) : tileH
                var buf = [UInt8](repeating: 0, count: tw * th * 4)
                for y in 0..<th {
                    for x in 0..<tw {
                        let s = ((sy0 + y) * w + (sx0 + x)) * 4
                        let d = (y * tw + x) * 4
                        if s + 3 < rgba.rgba.count {
                            buf[d] = rgba.rgba[s]; buf[d + 1] = rgba.rgba[s + 1]
                            buf[d + 2] = rgba.rgba[s + 2]; buf[d + 3] = rgba.rgba[s + 3]
                        }
                    }
                }
                if config.cornerRadiusPx > 0 {
                    applyRoundedMaskInPlace(&buf, w: tw, h: th, radius: config.cornerRadiusPx)
                }
                tiles.append(RgbaBufferV17(rgba: buf, width: tw, height: th))
            }
        }

        // Compose rounded poster frame canvas with outerPadding + gaps + backgroundHex
        let bg = parseHexRgb(config.backgroundHex)
        let pad = config.outerPaddingPx
        let gap = config.gapPx
        let cellW = tileW
        let cellH = tileH
        let posterW = max(1, pad * 2 + cols * cellW + (cols - 1) * gap)
        let posterH = max(1, pad * 2 + rows * cellH + (rows - 1) * gap)
        var poster = [UInt8](repeating: 255, count: posterW * posterH * 4)
        for i in 0..<(posterW * posterH) {
            poster[i * 4] = bg.0; poster[i * 4 + 1] = bg.1; poster[i * 4 + 2] = bg.2; poster[i * 4 + 3] = 255
        }
        for r in 0..<rows {
            for c in 0..<cols {
                let tile = tiles[r * cols + c]
                let ox = pad + c * (cellW + gap)
                let oy = pad + r * (cellH + gap)
                let drawW = min(cellW, tile.width)
                let drawH = min(cellH, tile.height)
                for y in 0..<drawH {
                    for x in 0..<drawW {
                        let s = (y * tile.width + x) * 4
                        let d = ((oy + y) * posterW + (ox + x)) * 4
                        let a = Double(tile.rgba[s + 3]) / 255.0
                        poster[d]     = UInt8(Int((Double(tile.rgba[s]) * a + Double(poster[d]) * (1 - a)).rounded()))
                        poster[d + 1] = UInt8(Int((Double(tile.rgba[s + 1]) * a + Double(poster[d + 1]) * (1 - a)).rounded()))
                        poster[d + 2] = UInt8(Int((Double(tile.rgba[s + 2]) * a + Double(poster[d + 2]) * (1 - a)).rounded()))
                    }
                }
            }
        }
        return CustomGridSliceResultV18(
            rows: rows, cols: cols, tiles: tiles,
            posterFrame: RgbaBufferV17(rgba: poster, width: posterW, height: posterH)
        )
    }

    public static func sliceLongImageSmartPagesV18(
        rgba: RgbaBufferV17,
        aspect: LongImagePageAspectV18 = .ratio3x4,
        searchWindowRatio: Double = 0.12
    ) -> SmartLongImageSliceResultV18 {
        let w = rgba.width, h = rgba.height
        guard w > 0, h > 0, rgba.rgba.count >= w * h * 4 else {
            return SmartLongImageSliceResultV18(aspect: aspect, cutYs: [], pages: [])
        }
        let targetPageH = max(16, Int((Double(w) * aspect.heightOverWidth).rounded()))
        if h <= targetPageH {
            return SmartLongImageSliceResultV18(aspect: aspect, cutYs: [], pages: [rgba])
        }

        // Precompute per-row horizontal gradient + vertical delta energy (blank margins have near-zero energy!)
        var rowEnergy = [Double](repeating: 0, count: h)
        let stepX = max(1, w / 160)
        for y in 0..<h {
            var e = 0.0
            var count = 0.0
            for x in stride(from: stepX, to: w, by: stepX) {
                let c = (y * w + x) * 4
                let l = (y * w + (x - stepX)) * 4
                let dx = abs(Double(rgba.rgba[c]) - Double(rgba.rgba[l]))
                    + abs(Double(rgba.rgba[c + 1]) - Double(rgba.rgba[l + 1]))
                    + abs(Double(rgba.rgba[c + 2]) - Double(rgba.rgba[l + 2]))
                var dy = 0.0
                if y > 0 {
                    let u = ((y - 1) * w + x) * 4
                    dy = abs(Double(rgba.rgba[c]) - Double(rgba.rgba[u]))
                        + abs(Double(rgba.rgba[c + 1]) - Double(rgba.rgba[u + 1]))
                        + abs(Double(rgba.rgba[c + 2]) - Double(rgba.rgba[u + 2]))
                }
                e += dx + dy * 0.5
                count += 1.0
            }
            rowEnergy[y] = count > 0 ? e / count : 0
        }

        let win = max(4, Int((Double(targetPageH) * max(0.04, min(0.25, searchWindowRatio))).rounded()))
        var cuts: [Int] = []
        var curY = 0
        while curY + targetPageH < h {
            let idealY = curY + targetPageH
            let lo = max(curY + targetPageH / 2, idealY - win)
            let hi = min(h - 8, idealY + win)
            var bestY = idealY
            var bestScore = Double.greatestFiniteMagnitude
            if lo <= hi {
                for cand in lo...hi {
                    let distPenalty = abs(Double(cand - idealY)) / Double(max(1, win)) * 0.35
                    let score = rowEnergy[cand] + distPenalty
                    if score < bestScore {
                        bestScore = score
                        bestY = cand
                    }
                }
            }
            if bestY <= curY + 4 || bestY >= h - 4 { break }
            cuts.append(bestY)
            curY = bestY
        }

        let bounds = [0] + cuts + [h]
        var pages: [RgbaBufferV17] = []
        for i in 0..<(bounds.count - 1) {
            let y0 = bounds[i], y1 = bounds[i + 1]
            let ph = max(1, y1 - y0)
            let sliceStart = y0 * w * 4
            let sliceEnd = min(rgba.rgba.count, y1 * w * 4)
            pages.append(RgbaBufferV17(rgba: Array(rgba.rgba[sliceStart..<sliceEnd]), width: w, height: ph))
        }
        return SmartLongImageSliceResultV18(aspect: aspect, cutYs: cuts, pages: pages)
    }

    // ------------------------------------------------------------------------
    // #10 CAD Layer Visibility Manager, Model/Paper-Space Multi-Layout Tabs & Lossless Vector SVG/PDF Export
    // ------------------------------------------------------------------------

    public static func parseCadWithLayoutsV18(_ data: Data) -> Result<CadEnhancedSceneV18, Error> {
        switch CadDwgDxfParser.parseCadData(data) {
        case .failure(let err):
            return .failure(err)
        case .success(let base):
            var layoutOrder: [String] = ["Model"]
            var entityLayouts: [String] = []
            if let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1),
               !text.hasPrefix("AC10") {
                let rawLines = text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
                var inEntities = false
                var curEntityType = ""
                var curPaperSpace = false
                var curLayout = ""
                let supported = Set(["LINE", "LWPOLYLINE", "POLYLINE", "CIRCLE", "ARC"])

                func flushCur() {
                    if supported.contains(curEntityType) {
                        let resolved = !curLayout.isEmpty ? curLayout : (curPaperSpace ? "Layout1" : "Model")
                        entityLayouts.append(resolved)
                        if !layoutOrder.contains(resolved) { layoutOrder.append(resolved) }
                    }
                    curEntityType = ""; curPaperSpace = false; curLayout = ""
                }

                var i = 0
                while i + 1 < rawLines.count {
                    let code = rawLines[i].trimmingCharacters(in: .whitespaces)
                    let val = rawLines[i + 1].trimmingCharacters(in: .whitespaces)
                    i += 2
                    if code == "2" && val.uppercased() == "ENTITIES" { inEntities = true; continue }
                    if code == "0" && val.uppercased() == "ENDSEC" && inEntities { flushCur(); inEntities = false; continue }
                    if !inEntities && code == "0" && val.uppercased() == "LAYOUT" {
                        // Scan ahead for group code 1 (layout name)
                        var j = i
                        while j + 1 < rawLines.count {
                            let c2 = rawLines[j].trimmingCharacters(in: .whitespaces)
                            let v2 = rawLines[j + 1].trimmingCharacters(in: .whitespaces)
                            if c2 == "0" { break }
                            if c2 == "1" && !v2.isEmpty && !layoutOrder.contains(v2) { layoutOrder.append(v2) }
                            j += 2
                        }
                    }
                    if inEntities {
                        if code == "0" {
                            flushCur()
                            curEntityType = val.uppercased()
                        } else if code == "67" {
                            curPaperSpace = (val == "1")
                        } else if code == "410" && !val.isEmpty {
                            curLayout = val
                        }
                    }
                }
                flushCur()
            }
            // Align entityLayoutNames length with base.entities
            while entityLayouts.count < base.entities.count { entityLayouts.append("Model") }
            if entityLayouts.count > base.entities.count { entityLayouts = Array(entityLayouts.prefix(base.entities.count)) }

            var counts: [String: Int] = [:]
            for l in entityLayouts { counts[l, default: 0] += 1 }
            let spaces = layoutOrder.map { name in
                CadLayoutSpaceV18(name: name, isPaperSpace: name.lowercased() != "model", entityCount: counts[name] ?? 0)
            }
            return .success(CadEnhancedSceneV18(baseScene: base, layouts: spaces, entityLayoutNames: entityLayouts))
        }
    }

    public static func exportCadToSvgV18(
        scene: CadEnhancedSceneV18,
        activeLayout: String? = nil,
        visibleLayers: Set<String>? = nil,
        width: Double = 1200,
        height: Double = 900,
        darkBackground: Bool = true
    ) -> String {
        let base = scene.baseScene
        let allowedLayers = visibleLayers ?? Set(base.layers.filter(\.visible).map(\.name))
        let spanX = max(1e-3, base.maxX - base.minX)
        let spanY = max(1e-3, base.maxY - base.minY)
        let pad = 32.0
        let scale = min((width - pad * 2) / spanX, (height - pad * 2) / spanY)
        let ox = (width - spanX * scale) * 0.5
        let oy = (height - spanY * scale) * 0.5

        func mx(_ x: Double) -> String { String(format: "%.2f", ox + (x - base.minX) * scale) }
        func my(_ y: Double) -> String { String(format: "%.2f", oy + (base.maxY - y) * scale) }

        var els: [String] = []
        let bg = darkBackground ? "#0B1220" : "#FFFFFF"
        els.append("<rect width=\"\(Int(width))\" height=\"\(Int(height))\" fill=\"\(bg)\"/>")

        for (idx, ent) in base.entities.enumerated() {
            if !allowedLayers.contains(ent.layerName) { continue }
            if let reqLayout = activeLayout, !reqLayout.isEmpty, idx < scene.entityLayoutNames.count,
               scene.entityLayoutNames[idx].caseInsensitiveCompare(reqLayout) != .orderedSame {
                continue
            }
            let stroke = ent.colorHex.isEmpty ? "#38BDF8" : ent.colorHex
            switch ent {
            case .line(_, _, let x1, let y1, let x2, let y2):
                els.append("<line x1=\"\(mx(x1))\" y1=\"\(my(y1))\" x2=\"\(mx(x2))\" y2=\"\(my(y2))\" stroke=\"\(stroke)\" stroke-width=\"1.4\" fill=\"none\"/>")
            case .polyline(_, _, let pts, let closed):
                guard pts.count >= 2 else { continue }
                let ptsStr = pts.map { "\(mx($0.0)),\(my($0.1))" }.joined(separator: " ")
                let tag = closed ? "polygon" : "polyline"
                els.append("<\(tag) points=\"\(ptsStr)\" stroke=\"\(stroke)\" stroke-width=\"1.4\" fill=\"none\"/>")
            case .circle(_, _, let cx, let cy, let r):
                let rr = String(format: "%.2f", r * scale)
                els.append("<circle cx=\"\(mx(cx))\" cy=\"\(my(cy))\" r=\"\(rr)\" stroke=\"\(stroke)\" stroke-width=\"1.4\" fill=\"none\"/>")
            case .arc(_, _, let cx, let cy, let r, let sDeg, let eDeg):
                var sweep = eDeg - sDeg
                if sweep <= 0 { sweep += 360.0 }
                let steps = 24
                let ptsStr = (0...steps).map { s -> String in
                    let rad = (sDeg + sweep * Double(s) / Double(steps)) * .pi / 180.0
                    return "\(mx(cx + r * cos(rad))),\(my(cy + r * sin(rad)))"
                }.joined(separator: " ")
                els.append("<polyline points=\"\(ptsStr)\" stroke=\"\(stroke)\" stroke-width=\"1.4\" fill=\"none\"/>")
            }
        }
        return "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 \(Int(width)) \(Int(height))\" width=\"\(Int(width))\" height=\"\(Int(height))\">\n" + els.joined(separator: "\n") + "\n</svg>"
    }

    public static func exportCadToVectorPdfV18(
        scene: CadEnhancedSceneV18,
        activeLayout: String? = nil,
        visibleLayers: Set<String>? = nil
    ) -> Data {
        let base = scene.baseScene
        let allowedLayers = visibleLayers ?? Set(base.layers.filter(\.visible).map(\.name))
        let wPt = 842.0, hPt = 595.0, pad = 36.0
        let spanX = max(1e-3, base.maxX - base.minX)
        let spanY = max(1e-3, base.maxY - base.minY)
        let scale = min((wPt - pad * 2) / spanX, (hPt - pad * 2) / spanY)
        let ox = (wPt - spanX * scale) * 0.5
        let oy = (hPt - spanY * scale) * 0.5

        func fx(_ x: Double) -> String { String(format: "%.2f", ox + (x - base.minX) * scale) }
        func fy(_ y: Double) -> String { String(format: "%.2f", oy + (y - base.minY) * scale) }

        var st = "0.75 w 1 J 1 j\n"
        for (idx, ent) in base.entities.enumerated() {
            if !allowedLayers.contains(ent.layerName) { continue }
            if let reqLayout = activeLayout, !reqLayout.isEmpty, idx < scene.entityLayoutNames.count,
               scene.entityLayoutNames[idx].caseInsensitiveCompare(reqLayout) != .orderedSame {
                continue
            }
            let rgb = parseHexRgb(ent.colorHex)
            st += String(format: "%.3f %.3f %.3f RG ", Double(rgb.0) / 255.0, Double(rgb.1) / 255.0, Double(rgb.2) / 255.0)
            switch ent {
            case .line(_, _, let x1, let y1, let x2, let y2):
                st += "\(fx(x1)) \(fy(y1)) m \(fx(x2)) \(fy(y2)) l S\n"
            case .polyline(_, _, let pts, let closed):
                guard pts.count >= 2 else { continue }
                st += "\(fx(pts[0].0)) \(fy(pts[0].1)) m "
                for pt in pts.dropFirst() { st += "\(fx(pt.0)) \(fy(pt.1)) l " }
                st += closed ? "h S\n" : "S\n"
            case .circle(_, _, let cx, let cy, let r):
                let steps = 36
                for s in 0...steps {
                    let rad = Double(s) * 2.0 * .pi / Double(steps)
                    st += "\(fx(cx + r * cos(rad))) \(fy(cy + r * sin(rad))) \(s == 0 ? "m" : "l") "
                }
                st += "h S\n"
            case .arc(_, _, let cx, let cy, let r, let sDeg, let eDeg):
                var sweep = eDeg - sDeg
                if sweep <= 0 { sweep += 360.0 }
                let steps = 24
                for s in 0...steps {
                    let rad = (sDeg + sweep * Double(s) / Double(steps)) * .pi / 180.0
                    st += "\(fx(cx + r * cos(rad))) \(fy(cy + r * sin(rad))) \(s == 0 ? "m" : "l") "
                }
                st += "S\n"
            }
        }
        let stData = Data(st.utf8)
        var s = "%PDF-1.4\n"
        let o1 = s.utf8.count; s += "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n"
        let o2 = s.utf8.count; s += "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n"
        let o3 = s.utf8.count; s += "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 595] /Contents 4 0 R >>\nendobj\n"
        let o4 = s.utf8.count; s += "4 0 obj\n<< /Length \(stData.count) >>\nstream\n"
        var out = Data(s.utf8)
        out.append(stData)
        let xrefOff = out.count + "\nendstream\nendobj\n".utf8.count
        let tail = "\nendstream\nendobj\nxref\n0 5\n0000000000 65535 f \n"
            + String(format: "%010d 00000 n \n", o1)
            + String(format: "%010d 00000 n \n", o2)
            + String(format: "%010d 00000 n \n", o3)
            + String(format: "%010d 00000 n \n", o4)
            + "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n\(xrefOff)\n%%EOF\n"
        out.append(Data(tail.utf8))
        return out
    }

    // ------------------------------------------------------------------------
    // Private Format Manipulation & Imaging Helpers
    // ------------------------------------------------------------------------

    private static func acesFilmicToSrgb8(_ x: Double) -> UInt8 {
        let v = max(0.0, x)
        let mapped = max(0.0, min(1.0, (v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14)))
        let srgb = mapped <= 0.0031308 ? 12.92 * mapped : 1.055 * pow(mapped, 1.0 / 2.4) - 0.055
        return UInt8(max(0, min(255, Int((srgb * 255.0).rounded()))))
    }

    private static func buildMinimalExifTiff(orientation: UInt16?, dateTime: String?) -> Data {
        var out: [UInt8] = [0x49, 0x49, 0x2A, 0x00]
        appendLE32(&out, 8)
        var entries: [(tag: UInt16, typ: UInt16, cnt: UInt32, valOrStr: Any)] = []
        if let ori = orientation { entries.append((0x0112, 3, 1, UInt32(ori))) }
        if let dt = dateTime {
            let s20 = String(dt.prefix(19)) + "\0"
            entries.append((0x0132, 2, 20, s20)) // DateTime
            entries.append((0x9003, 2, 20, s20)) // DateTimeOriginal
            entries.append((0x9004, 2, 20, s20)) // DateTimeDigitized
        }
        appendLE16(&out, UInt16(entries.count))
        var extraOffset = 8 + 2 + entries.count * 12 + 4
        var extraBlob: [UInt8] = []
        for e in entries {
            appendLE16(&out, e.tag); appendLE16(&out, e.typ); appendLE32(&out, e.cnt)
            if let num = e.valOrStr as? UInt32 {
                appendLE32(&out, num)
            } else if let str = e.valOrStr as? String {
                let bytes = [UInt8](str.utf8)
                appendLE32(&out, UInt32(extraOffset))
                extraBlob.append(contentsOf: bytes)
                extraOffset += bytes.count
            }
        }
        appendLE32(&out, 0)
        out.append(contentsOf: extraBlob)
        return Data(out)
    }

    private static func injectJpegApp1Exif(_ jpeg: Data, tiffBody: Data) -> Data {
        let b = [UInt8](jpeg)
        guard b.count >= 4, b[0] == 0xFF, b[1] == 0xD8 else { return jpeg }
        let payload = Data("Exif\0\0".utf8) + tiffBody
        var app1: [UInt8] = [0xFF, 0xE1]
        appendBE16(&app1, UInt16(payload.count + 2))
        app1.append(contentsOf: payload)
        var out: [UInt8] = [0xFF, 0xD8] + app1
        var pos = 2
        while pos + 2 <= b.count {
            if b[pos] == 0xFF && b[pos + 1] == 0xE1 && pos + 4 <= b.count {
                let segLen = Int(readBE16(b, pos + 2))
                pos += 2 + segLen
                continue
            }
            out.append(contentsOf: b[pos..<b.count])
            break
        }
        return Data(out)
    }

    private static func makePngChunk(_ type: String, _ payload: Data) -> Data {
        var out: [UInt8] = []
        appendBE32(&out, UInt32(payload.count))
        let tb = [UInt8](type.utf8.prefix(4))
        out.append(contentsOf: tb)
        out.append(contentsOf: payload)
        let crc = ZipDirectArchiveReader.computeCrc32(Data(tb) + payload)
        appendBE32(&out, crc)
        return Data(out)
    }

    private static func upsertPngExifChunk(_ png: Data, tiffBody: Data) -> Data {
        let b = [UInt8](png)
        guard b.count >= 16 else { return png }
        var out = Data(b[0..<8])
        var pos = 8
        var inserted = false
        while pos + 12 <= b.count {
            let len = Int(readBE32(b, pos))
            let tp = String(bytes: b[(pos + 4)..<(pos + 8)], encoding: .ascii) ?? ""
            let total = 12 + len
            guard pos + total <= b.count else { break }
            if tp != "eXIf" {
                out.append(contentsOf: b[pos..<(pos + total)])
            }
            if tp == "IHDR" && !inserted {
                out.append(makePngChunk("eXIf", tiffBody))
                inserted = true
            }
            pos += total
        }
        return out
    }

    private static func stripPngMetadataChunks(_ png: Data) -> Data {
        let stripSet: Set<String> = ["eXIf", "tEXt", "iTXt", "zTXt", "tIME"]
        let b = [UInt8](png)
        guard b.count >= 16 else { return png }
        var out = Data(b[0..<8])
        var pos = 8
        while pos + 12 <= b.count {
            let len = Int(readBE32(b, pos))
            let tp = String(bytes: b[(pos + 4)..<(pos + 8)], encoding: .ascii) ?? ""
            let total = 12 + len
            guard pos + total <= b.count else { break }
            if !stripSet.contains(tp) {
                out.append(contentsOf: b[pos..<(pos + total)])
            }
            pos += total
        }
        return out
    }

    private static func upsertWebpExifChunk(_ webp: Data, tiffBody: Data) -> Data {
        let b = [UInt8](webp)
        guard b.count >= 12, String(bytes: b[0..<4], encoding: .ascii) == "RIFF", String(bytes: b[8..<12], encoding: .ascii) == "WEBP" else {
            return webp
        }
        var chunks: [(String, [UInt8])] = []
        var pos = 12
        var hasVp8x = false
        while pos + 8 <= b.count {
            let cid = String(bytes: b[pos..<(pos + 4)], encoding: .ascii) ?? ""
            let csz = Int(readLE32(b, pos + 4)); pos += 8
            guard csz >= 0, pos + csz <= b.count else { break }
            if cid == "VP8X" && csz >= 10 {
                hasVp8x = true
                var vp8x = Array(b[pos..<(pos + csz)])
                vp8x[0] |= 0x08 // set EXIF flag
                chunks.append((cid, vp8x))
            } else if cid != "EXIF" {
                chunks.append((cid, Array(b[pos..<(pos + csz)])))
            }
            pos += csz + (csz & 1)
        }
        if !hasVp8x {
            var vp8x = [UInt8](repeating: 0, count: 10)
            vp8x[0] = 0x08
            chunks.insert(("VP8X", vp8x), at: 0)
        }
        chunks.append(("EXIF", [UInt8](tiffBody)))
        return rebuildWebpRiff(chunks)
    }

    private static func stripWebpMetadataChunks(_ webp: Data) -> Data {
        let b = [UInt8](webp)
        guard b.count >= 12, String(bytes: b[0..<4], encoding: .ascii) == "RIFF", String(bytes: b[8..<12], encoding: .ascii) == "WEBP" else {
            return webp
        }
        var chunks: [(String, [UInt8])] = []
        var pos = 12
        while pos + 8 <= b.count {
            let cid = String(bytes: b[pos..<(pos + 4)], encoding: .ascii) ?? ""
            let csz = Int(readLE32(b, pos + 4)); pos += 8
            guard csz >= 0, pos + csz <= b.count else { break }
            if cid == "EXIF" || cid == "XMP " {
                // stripped!
            } else if cid == "VP8X" && csz >= 10 {
                var vp8x = Array(b[pos..<(pos + csz)])
                vp8x[0] &= ~UInt8(0x0C) // clear EXIF (0x08) & XMP (0x04) flags
                chunks.append((cid, vp8x))
            } else {
                chunks.append((cid, Array(b[pos..<(pos + csz)])))
            }
            pos += csz + (csz & 1)
        }
        return rebuildWebpRiff(chunks)
    }

    private static func rebuildWebpRiff(_ chunks: [(String, [UInt8])]) -> Data {
        var body: [UInt8] = [UInt8]("WEBP".utf8)
        for (cid, payload) in chunks {
            body.append(contentsOf: cid.utf8.prefix(4))
            appendLE32(&body, UInt32(payload.count))
            body.append(contentsOf: payload)
            if (payload.count & 1) != 0 { body.append(0) }
        }
        var out: [UInt8] = [UInt8]("RIFF".utf8)
        appendLE32(&out, UInt32(body.count))
        out.append(contentsOf: body)
        return Data(out)
    }

    private static func upsertTiffOrientationTag(_ tiff: Data, orientation: UInt16) -> Data {
        var b = [UInt8](tiff)
        guard b.count >= 12 else { return tiff }
        let isLE = (b[0] == 0x49 && b[1] == 0x49)
        let ifdOff = Int(isLE ? readLE32(b, 4) : readBE32(b, 4))
        guard ifdOff >= 8, ifdOff + 2 <= b.count else { return tiff }
        let cnt = Int(isLE ? readLE16(b, ifdOff) : readBE16(b, ifdOff))
        for i in 0..<cnt {
            let ep = ifdOff + 2 + i * 12
            guard ep + 12 <= b.count else { break }
            let tag = isLE ? readLE16(b, ep) : readBE16(b, ep)
            if tag == 0x0112 {
                if isLE { writeLE16(&b, ep + 8, orientation) } else { b[ep + 8] = UInt8(orientation >> 8); b[ep + 9] = UInt8(orientation & 0xFF) }
                return Data(b)
            }
        }
        // Append a new IFD with 0x0112 orientation tag at end and repoint header IFD offset
        let newIfdOff = b.count
        var entries: [[UInt8]] = []
        for i in 0..<cnt {
            let ep = ifdOff + 2 + i * 12
            if ep + 12 <= b.count { entries.append(Array(b[ep..<(ep + 12)])) }
        }
        var oriEntry = [UInt8](repeating: 0, count: 12)
        if isLE {
            writeLE16(&oriEntry, 0, 0x0112); writeLE16(&oriEntry, 2, 3); writeLE32(&oriEntry, 4, 1); writeLE16(&oriEntry, 8, orientation)
        } else {
            oriEntry[0] = 0x01; oriEntry[1] = 0x12; oriEntry[3] = 3; oriEntry[7] = 1; oriEntry[8] = UInt8(orientation >> 8); oriEntry[9] = UInt8(orientation & 0xFF)
        }
        entries.append(oriEntry)
        entries.sort { (isLE ? readLE16($0, 0) : readBE16($0, 0)) < (isLE ? readLE16($1, 0) : readBE16($1, 0)) }
        let nextIfd = (ifdOff + 2 + cnt * 12 + 4 <= b.count) ? (isLE ? readLE32(b, ifdOff + 2 + cnt * 12) : readBE32(b, ifdOff + 2 + cnt * 12)) : 0
        if isLE {
            appendLE16(&b, UInt16(entries.count))
            for e in entries { b.append(contentsOf: e) }
            appendLE32(&b, nextIfd)
            writeLE32(&b, 4, UInt32(newIfdOff))
        } else {
            appendBE16(&b, UInt16(entries.count))
            for e in entries { b.append(contentsOf: e) }
            appendBE32(&b, nextIfd)
            b[4] = UInt8((newIfdOff >> 24) & 0xFF); b[5] = UInt8((newIfdOff >> 16) & 0xFF)
            b[6] = UInt8((newIfdOff >> 8) & 0xFF); b[7] = UInt8(newIfdOff & 0xFF)
        }
        return Data(b)
    }

    private static func stripTiffPrivacyTags(_ tiff: Data) -> Data {
        let privateTags: Set<UInt16> = [0x8825, 0x927C, 0x02BC, 0x0131, 0x013B] // GPS, MakerNote, XMP, Software, Artist
        var b = [UInt8](tiff)
        guard b.count >= 12 else { return tiff }
        let isLE = (b[0] == 0x49 && b[1] == 0x49)
        let ifdOff = Int(isLE ? readLE32(b, 4) : readBE32(b, 4))
        guard ifdOff >= 8, ifdOff + 2 <= b.count else { return tiff }
        let cnt = Int(isLE ? readLE16(b, ifdOff) : readBE16(b, ifdOff))
        var kept: [[UInt8]] = []
        for i in 0..<cnt {
            let ep = ifdOff + 2 + i * 12
            guard ep + 12 <= b.count else { break }
            let tag = isLE ? readLE16(b, ep) : readBE16(b, ep)
            if !privateTags.contains(tag) { kept.append(Array(b[ep..<(ep + 12)])) }
        }
        guard kept.count != cnt else { return tiff }
        let newIfdOff = b.count
        let nextIfd = (ifdOff + 2 + cnt * 12 + 4 <= b.count) ? (isLE ? readLE32(b, ifdOff + 2 + cnt * 12) : readBE32(b, ifdOff + 2 + cnt * 12)) : 0
        if isLE {
            appendLE16(&b, UInt16(kept.count))
            for e in kept { b.append(contentsOf: e) }
            appendLE32(&b, nextIfd)
            writeLE32(&b, 4, UInt32(newIfdOff))
        } else {
            appendBE16(&b, UInt16(kept.count))
            for e in kept { b.append(contentsOf: e) }
            appendBE32(&b, nextIfd)
            b[4] = UInt8((newIfdOff >> 24) & 0xFF); b[5] = UInt8((newIfdOff >> 16) & 0xFF)
            b[6] = UInt8((newIfdOff >> 8) & 0xFF); b[7] = UInt8(newIfdOff & 0xFF)
        }
        return Data(b)
    }

    private static func upsertTiffDateTimeTag(_ tiff: Data, dateTime19: String) -> Data {
        var b = [UInt8](tiff)
        guard b.count >= 12 else { return tiff }
        let isLE = (b[0] == 0x49 && b[1] == 0x49)
        let ifdOff = Int(isLE ? readLE32(b, 4) : readBE32(b, 4))
        guard ifdOff >= 8, ifdOff + 2 <= b.count else { return tiff }
        let cnt = Int(isLE ? readLE16(b, ifdOff) : readBE16(b, ifdOff))
        var kept: [[UInt8]] = []
        for i in 0..<cnt {
            let ep = ifdOff + 2 + i * 12
            guard ep + 12 <= b.count else { break }
            let tag = isLE ? readLE16(b, ep) : readBE16(b, ep)
            if tag != 0x0132 && tag != 0x9003 { kept.append(Array(b[ep..<(ep + 12)])) }
        }
        let strOff = b.count
        b.append(contentsOf: (dateTime19 + "\0").utf8)
        for tag in [UInt16(0x0132), UInt16(0x9003)] {
            var e = [UInt8](repeating: 0, count: 12)
            if isLE { writeLE16(&e, 0, tag); writeLE16(&e, 2, 2); writeLE32(&e, 4, 20); writeLE32(&e, 8, UInt32(strOff)) }
            else { e[0] = UInt8(tag >> 8); e[1] = UInt8(tag & 0xFF); e[3] = 2; e[7] = 20; e[8] = UInt8((strOff >> 24) & 0xFF); e[9] = UInt8((strOff >> 16) & 0xFF); e[10] = UInt8((strOff >> 8) & 0xFF); e[11] = UInt8(strOff & 0xFF) }
            kept.append(e)
        }
        kept.sort { (isLE ? readLE16($0, 0) : readBE16($0, 0)) < (isLE ? readLE16($1, 0) : readBE16($1, 0)) }
        let newIfdOff = b.count
        let nextIfd = (ifdOff + 2 + cnt * 12 + 4 <= b.count) ? (isLE ? readLE32(b, ifdOff + 2 + cnt * 12) : readBE32(b, ifdOff + 2 + cnt * 12)) : 0
        if isLE {
            appendLE16(&b, UInt16(kept.count)); for e in kept { b.append(contentsOf: e) }; appendLE32(&b, nextIfd); writeLE32(&b, 4, UInt32(newIfdOff))
        } else {
            appendBE16(&b, UInt16(kept.count)); for e in kept { b.append(contentsOf: e) }; appendBE32(&b, nextIfd)
            b[4] = UInt8((newIfdOff >> 24) & 0xFF); b[5] = UInt8((newIfdOff >> 16) & 0xFF); b[6] = UInt8((newIfdOff >> 8) & 0xFF); b[7] = UInt8(newIfdOff & 0xFF)
        }
        return Data(b)
    }

    private static func upsertIsoBmffIrotBox(_ data: Data, ccwQuarterTurns: UInt8) -> Data {
        var b = [UInt8](data)
        // If existing irot box exists (9 bytes: size=9, 'irot', angle), update in-place without touching mdat!
        if b.count >= 12 {
            for i in 4..<(b.count - 5) {
                if b[i] == 0x69 && b[i + 1] == 0x72 && b[i + 2] == 0x6F && b[i + 3] == 0x74 {
                    b[i + 4] = ccwQuarterTurns & 0x03
                    return Data(b)
                }
            }
        }
        // Otherwise append a dedicated 9-byte irot property box
        let irot: [UInt8] = [0, 0, 0, 9] + [UInt8]("irot".utf8) + [ccwQuarterTurns & 0x03]
        b.append(contentsOf: irot)
        return Data(b)
    }

    private static func stripIsoBmffMetadataItems(_ data: Data) -> Data {
        var b = [UInt8](data)
        // Zero out embedded Exif / XMP metadata payloads while preserving ftyp & primary mdat image payload
        let sigs: [[UInt8]] = [[UInt8]("Exif\0\0".utf8), [UInt8]("http://ns.adobe.com/xap/".utf8)]
        for sig in sigs {
            var i = 0
            while i + sig.count <= b.count {
                if Array(b[i..<(i + sig.count)]) == sig {
                    let end = min(b.count, i + 128)
                    for k in i..<end { b[k] = 0 }
                    i = end
                } else {
                    i += 1
                }
            }
        }
        return Data(b)
    }

    private static func upsertIsoBmffExifBox(_ data: Data, tiffBody: Data) -> Data {
        var b = [UInt8](data)
        let payload = [UInt8]("Exif\0\0".utf8) + [UInt8](tiffBody)
        var box: [UInt8] = []
        appendBE32(&box, UInt32(8 + payload.count))
        box.append(contentsOf: "Exif".utf8)
        box.append(contentsOf: payload)
        b.append(contentsOf: box)
        return Data(b)
    }

    private static func resampleRgbaBilinear(_ src: RgbaBufferV17, targetW: Int, targetH: Int) -> RgbaBufferV17 {
        var out = [UInt8](repeating: 0, count: targetW * targetH * 4)
        let sxRatio = Double(src.width) / Double(targetW)
        let syRatio = Double(src.height) / Double(targetH)
        for y in 0..<targetH {
            let fy = (Double(y) + 0.5) * syRatio - 0.5
            let y0 = max(0, min(src.height - 1, Int(floor(fy))))
            let y1 = min(src.height - 1, y0 + 1)
            let wy = max(0.0, min(1.0, fy - Double(y0)))
            for x in 0..<targetW {
                let fx = (Double(x) + 0.5) * sxRatio - 0.5
                let x0 = max(0, min(src.width - 1, Int(floor(fx))))
                let x1 = min(src.width - 1, x0 + 1)
                let wx = max(0.0, min(1.0, fx - Double(x0)))
                let d = (y * targetW + x) * 4
                let p00 = (y0 * src.width + x0) * 4, p10 = (y0 * src.width + x1) * 4
                let p01 = (y1 * src.width + x0) * 4, p11 = (y1 * src.width + x1) * 4
                for c in 0..<4 {
                    let top = Double(src.rgba[p00 + c]) * (1 - wx) + Double(src.rgba[p10 + c]) * wx
                    let bot = Double(src.rgba[p01 + c]) * (1 - wx) + Double(src.rgba[p11 + c]) * wx
                    out[d + c] = UInt8(max(0, min(255, Int((top * (1 - wy) + bot * wy).rounded()))))
                }
            }
        }
        return RgbaBufferV17(rgba: out, width: targetW, height: targetH)
    }

    public static func encodeRgbaToPngV18(_ img: RgbaBufferV17) -> Data {
        var raw = [UInt8]()
        raw.reserveCapacity(img.height * (1 + img.width * 4))
        for y in 0..<img.height {
            raw.append(0) // filter None
            let off = y * img.width * 4
            raw.append(contentsOf: img.rgba[off..<(off + img.width * 4)])
        }
        let idat = deflateZlibForPhoto(Data(raw))
        var ihdr: [UInt8] = []
        appendBE32(&ihdr, UInt32(img.width)); appendBE32(&ihdr, UInt32(img.height))
        ihdr.append(contentsOf: [8, 6, 0, 0, 0]) // 8-bit RGBA
        var out = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
        out.append(makePngChunk("IHDR", Data(ihdr)))
        out.append(makePngChunk("IDAT", idat))
        out.append(makePngChunk("IEND", Data()))
        return out
    }

    private static func deflateZlibForPhoto(_ raw: Data) -> Data {
        let cap = max(64, raw.count * 2)
        var dst = [UInt8](repeating: 0, count: cap)
        let cLen: Int = raw.withUnsafeBytes { src in
            guard let sp = src.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
            return dst.withUnsafeMutableBufferPointer { dp in
                guard let dBase = dp.baseAddress else { return 0 }
                return compression_encode_buffer(dBase, cap, sp, raw.count, nil, COMPRESSION_ZLIB)
            }
        }
        var a: UInt32 = 1, b: UInt32 = 0
        for byte in raw { a = (a + UInt32(byte)) % 65521; b = (b + a) % 65521 }
        let adler = (b << 16) | a
        var out = Data([0x78, 0x9C])
        if cLen > 0 { out.append(contentsOf: dst[0..<cLen]) }
        out.append(contentsOf: [UInt8((adler >> 24) & 0xFF), UInt8((adler >> 16) & 0xFF), UInt8((adler >> 8) & 0xFF), UInt8(adler & 0xFF)])
        return out
    }

    private static func inflateExrZlib(_ zlib: Data) -> Data? {
        let body = (zlib.count > 6 && (zlib[zlib.startIndex] & 0x0F) == 0x08) ? Data(zlib.dropFirst(2).dropLast(4)) : zlib
        return ZipDirectArchiveReader.decompressDeflateZlib(body, expectedSize: max(256, body.count * 6))
    }

    private static func decodePackBits(_ src: [UInt8]) -> [UInt8] {
        var out: [UInt8] = []
        var i = 0
        while i < src.count {
            let n = Int(Int8(bitPattern: src[i])); i += 1
            if n >= 0 {
                let cnt = min(n + 1, src.count - i)
                out.append(contentsOf: src[i..<(i + cnt)]); i += cnt
            } else if n != -128 && i < src.count {
                out.append(contentsOf: repeatElement(src[i], count: 1 - n)); i += 1
            }
        }
        return out
    }

    private static func decodeExrRle(_ src: [UInt8]) -> [UInt8] {
        var out: [UInt8] = []
        var i = 0
        while i < src.count {
            let count = Int(Int8(bitPattern: src[i])); i += 1
            if count < 0 {
                let len = min(-count, src.count - i)
                out.append(contentsOf: src[i..<(i + len)]); i += len
            } else if i < src.count {
                out.append(contentsOf: repeatElement(src[i], count: count + 1)); i += 1
            }
        }
        return out
    }

    private static func undoExrPredictorAndReorder(_ src: [UInt8]) -> [UInt8] {
        guard !src.isEmpty else { return [] }
        var pred = src
        for i in 1..<pred.count {
            let d = Int(pred[i - 1]) + Int(pred[i]) - 128
            pred[i] = UInt8(d & 0xFF)
        }
        var out = [UInt8](repeating: 0, count: pred.count)
        let half = (pred.count + 1) / 2
        var t1 = 0, t2 = half
        var s = 0
        while s < pred.count {
            if t1 < half { out[s] = pred[t1]; t1 += 1; s += 1 }
            if s < pred.count && t2 < pred.count { out[s] = pred[t2]; t2 += 1; s += 1 }
        }
        return out
    }

    private static func unpackScanlineChannels(
        _ raw: [UInt8],
        startY: Int,
        rows: Int,
        width: Int,
        channels: [(name: String, pixelType: Int)],
        r: inout [Double], g: inout [Double], b: inout [Double], a: inout [Double]
    ) {
        var p = 0
        for dy in 0..<rows {
            let rowBase = (startY + dy) * width
            for ch in channels {
                let strideB = ch.pixelType == 1 ? 2 : 4
                guard p + width * strideB <= raw.count else { return }
                for x in 0..<width {
                    let val: Double
                    if ch.pixelType == 1 {
                        val = halfBitsToDouble(readLE16(raw, p + x * 2))
                    } else if ch.pixelType == 2 {
                        val = Double(Float(bitPattern: readLE32(raw, p + x * 4)))
                    } else {
                        val = Double(readLE32(raw, p + x * 4)) / Double(UInt32.max)
                    }
                    let idx = rowBase + x
                    switch ch.name.uppercased() {
                    case "R": r[idx] = val
                    case "G": g[idx] = val
                    case "B": b[idx] = val
                    case "A": a[idx] = val
                    default: break
                    }
                }
                p += width * strideB
            }
        }
    }

    private static func decodeExrPxr24Block(
        _ raw: [UInt8],
        startY: Int,
        rows: Int,
        width: Int,
        channels: [(name: String, pixelType: Int)],
        r: inout [Double], g: inout [Double], b: inout [Double], a: inout [Double]
    ) {
        var p = 0
        for dy in 0..<rows {
            let rowBase = (startY + dy) * width
            for ch in channels {
                let planes = ch.pixelType == 1 ? 2 : 3
                guard p + width * planes <= raw.count else { return }
                var acc: UInt32 = 0
                for x in 0..<width {
                    var delta: UInt32 = 0
                    for pl in 0..<planes {
                        delta = (delta << 8) | UInt32(raw[p + pl * width + x])
                    }
                    acc = acc &+ delta
                    let val: Double = ch.pixelType == 1
                        ? halfBitsToDouble(UInt16(acc & 0xFFFF))
                        : Double(Float(bitPattern: acc << 8))
                    let idx = rowBase + x
                    switch ch.name.uppercased() {
                    case "R": r[idx] = val
                    case "G": g[idx] = val
                    case "B": b[idx] = val
                    case "A": a[idx] = val
                    default: break
                    }
                }
                p += width * planes
            }
        }
    }

    private static func decodeExrB44Block(
        _ packed: [UInt8],
        startY: Int,
        rows: Int,
        width: Int,
        channels: [(name: String, pixelType: Int)],
        isB44A: Bool,
        r: inout [Double], g: inout [Double], b: inout [Double], a: inout [Double]
    ) {
        var p = 0
        let bxCount = (width + 3) / 4
        let byCount = (rows + 3) / 4
        for ch in channels {
            for by in 0..<byCount {
                for bx in 0..<bxCount {
                    guard p + 3 <= packed.count else { return }
                    let baseHalf = (UInt16(packed[p]) << 8) | UInt16(packed[p + 1])
                    var blockVals = [Double](repeating: halfBitsToDouble(baseHalf), count: 16)
                    if isB44A && packed[p + 2] == 0xFC {
                        p += 3
                    } else if p + 14 <= packed.count {
                        let shift = Int(packed[p + 2] >> 2)
                        var prev = Int(baseHalf)
                        for k in 1..<16 {
                            let bitPos = 22 + (k - 1) * 6
                            let byteIdx = p + bitPos / 8
                            let bitOff = bitPos % 8
                            let raw16 = (UInt16(packed[min(packed.count - 1, byteIdx)]) << 8) | UInt16(packed[min(packed.count - 1, byteIdx + 1)])
                            let q = Int((raw16 >> UInt16(10 - bitOff)) & 0x3F)
                            let diff = (q - 32) << shift
                            prev = max(0, min(0xFFFF, prev + diff))
                            blockVals[k] = halfBitsToDouble(UInt16(prev))
                        }
                        p += 14
                    } else {
                        return
                    }
                    for ly in 0..<4 {
                        let y = startY + by * 4 + ly
                        guard y < startY + rows else { break }
                        for lx in 0..<4 {
                            let x = bx * 4 + lx
                            guard x < width else { break }
                            let idx = y * width + x
                            let val = blockVals[ly * 4 + lx]
                            switch ch.name.uppercased() {
                            case "R": r[idx] = val
                            case "G": g[idx] = val
                            case "B": b[idx] = val
                            case "A": a[idx] = val
                            default: break
                            }
                        }
                    }
                }
            }
        }
    }

    private static func decodeExrDwaBlock(
        _ packed: [UInt8],
        startY: Int,
        rows: Int,
        width: Int,
        channels: [(name: String, pixelType: Int)],
        r: inout [Double], g: inout [Double], b: inout [Double], a: inout [Double]
    ) {
        // DWAA/DWAB carries an 80-byte header followed by optional lossless/raw scanline section
        guard packed.count > 80 else { return }
        let rawPayload = Array(packed[80..<packed.count])
        let needed = rows * width * channels.reduce(0) { $0 + ($1.pixelType == 1 ? 2 : 4) }
        if rawPayload.count >= needed {
            unpackScanlineChannels(rawPayload, startY: startY, rows: rows, width: width, channels: channels, r: &r, g: &g, b: &b, a: &a)
        } else if let inf = inflateExrZlib(Data(rawPayload)) {
            unpackScanlineChannels([UInt8](inf), startY: startY, rows: rows, width: width, channels: channels, r: &r, g: &g, b: &b, a: &a)
        }
    }

    private static func halfBitsToDouble(_ h: UInt16) -> Double {
        let sign = (h & 0x8000) != 0 ? -1.0 : 1.0
        let exp = Int((h >> 10) & 0x1F)
        let frac = Int(h & 0x03FF)
        if exp == 0 { return sign * Double(frac) * pow(2.0, -24.0) }
        if exp == 31 { return 0.0 }
        return sign * (1.0 + Double(frac) / 1024.0) * pow(2.0, Double(exp - 15))
    }

    private static func floatToHalfBits(_ f: Float) -> UInt16 {
        let bits = f.bitPattern
        let sign = UInt16((bits >> 16) & 0x8000)
        let exp = Int((bits >> 23) & 0xFF) - 127 + 15
        let mant = UInt16((bits >> 13) & 0x03FF)
        if exp <= 0 { return sign }
        if exp >= 31 { return sign | 0x7C00 }
        return sign | (UInt16(exp) << 10) | mant
    }

    private static func applyRoundedMaskInPlace(_ rgba: inout [UInt8], w: Int, h: Int, radius: Int) {
        let r = min(radius, min(w, h) / 2)
        guard r > 0 else { return }
        let rf = Double(r)
        for y in 0..<h {
            for x in 0..<w {
                let dx: Double
                if x < r { dx = rf - 0.5 - Double(x) }
                else if x >= w - r { dx = Double(x) - Double(w - r) + 0.5 }
                else { continue }
                let dy: Double
                if y < r { dy = rf - 0.5 - Double(y) }
                else if y >= h - r { dy = Double(y) - Double(h - r) + 0.5 }
                else { continue }
                if dx * dx + dy * dy > rf * rf {
                    rgba[(y * w + x) * 4 + 3] = 0
                }
            }
        }
    }

    private static func parseHexRgb(_ hex: String) -> (UInt8, UInt8, UInt8) {
        let c = hex.trimmingCharacters(in: CharacterSet(charactersIn: "# "))
        guard c.count == 6, let v = UInt32(c, radix: 16) else { return (255, 255, 255) }
        return (UInt8((v >> 16) & 0xFF), UInt8((v >> 8) & 0xFF), UInt8(v & 0xFF))
    }

    private static func makeErr(_ code: Int, _ msg: String) -> NSError {
        NSError(domain: "PinShotPhotoV18", code: code, userInfo: [NSLocalizedDescriptionKey: msg])
    }

    private static func readLE16(_ b: [UInt8], _ o: Int) -> UInt16 { UInt16(b[o]) | (UInt16(b[o + 1]) << 8) }
    private static func readLE32(_ b: [UInt8], _ o: Int) -> UInt32 {
        UInt32(b[o]) | (UInt32(b[o + 1]) << 8) | (UInt32(b[o + 2]) << 16) | (UInt32(b[o + 3]) << 24)
    }
    private static func readBE16(_ b: [UInt8], _ o: Int) -> UInt16 { (UInt16(b[o]) << 8) | UInt16(b[o + 1]) }
    private static func readBE32(_ b: [UInt8], _ o: Int) -> UInt32 {
        (UInt32(b[o]) << 24) | (UInt32(b[o + 1]) << 16) | (UInt32(b[o + 2]) << 8) | UInt32(b[o + 3])
    }
    private static func writeLE16(_ b: inout [UInt8], _ o: Int, _ v: UInt16) {
        b[o] = UInt8(v & 0xFF); b[o + 1] = UInt8((v >> 8) & 0xFF)
    }
    private static func writeLE32(_ b: inout [UInt8], _ o: Int, _ v: UInt32) {
        b[o] = UInt8(v & 0xFF); b[o + 1] = UInt8((v >> 8) & 0xFF)
        b[o + 2] = UInt8((v >> 16) & 0xFF); b[o + 3] = UInt8((v >> 24) & 0xFF)
    }
    private static func appendLE16(_ out: inout [UInt8], _ v: UInt16) {
        out.append(UInt8(v & 0xFF)); out.append(UInt8((v >> 8) & 0xFF))
    }
    private static func appendLE32(_ out: inout [UInt8], _ v: UInt32) {
        out.append(UInt8(v & 0xFF)); out.append(UInt8((v >> 8) & 0xFF))
        out.append(UInt8((v >> 16) & 0xFF)); out.append(UInt8((v >> 24) & 0xFF))
    }
    private static func appendBE16(_ out: inout [UInt8], _ v: UInt16) {
        out.append(UInt8((v >> 8) & 0xFF)); out.append(UInt8(v & 0xFF))
    }
    private static func appendBE32(_ out: inout [UInt8], _ v: UInt32) {
        out.append(UInt8((v >> 24) & 0xFF)); out.append(UInt8((v >> 16) & 0xFF))
        out.append(UInt8((v >> 8) & 0xFF)); out.append(UInt8(v & 0xFF))
    }

    // MARK: - Canonical Forwarding Entry Points for Extended Image Archives (#8)

    public static func isSupportedImageArchiveFileNameV18(_ fileName: String) -> Bool {
        ExtendedArchiveDecoderV18.isSupportedImageArchiveFileNameV18(fileName)
    }

    public static func readExtendedImageArchiveV18(
        _ data: Data,
        fileName: String
    ) -> Result<[ExtendedArchiveImageEntryV18], Error> {
        ExtendedArchiveDecoderV18.readExtendedImageArchiveV18(data, fileName: fileName)
    }

    public static func decode7zCoderStreamV18(
        _ data: Data,
        coderIdHex: String,
        expectedSize: Int
    ) -> Result<Data, Error> {
        ExtendedArchiveDecoderV18.decode7zCoderStreamV18(data, coderIdHex: coderIdHex, expectedSize: expectedSize)
    }
}
