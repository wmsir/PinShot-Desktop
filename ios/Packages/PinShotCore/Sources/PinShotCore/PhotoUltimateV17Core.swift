import Compression
import CryptoKit
import Foundation

// ============================================================================
// 1. Universal Archive (.7z, .rar/.cbr, Encrypted ZIP ZipCrypto + WinZip AES-256)
// ============================================================================

public enum ArchiveContainerKindV17: String, Codable, Equatable, Sendable {
    case zip = "ZIP / CBZ"
    case sevenZ = "7Z 压缩包"
    case rar4 = "RAR4 / CBR"
    case rar5 = "RAR5 / CBR"
    case unknown = "未知归档"
}

public struct UniversalArchiveEntryV17: Identifiable, Codable, Equatable, Sendable {
    public var id: String { "\(index)_\(path)" }
    public let index: Int
    public let path: String
    public let fileName: String
    public let compressedBytes: Int64
    public let uncompressedBytes: Int64
    public let methodLabel: String
    public let isEncrypted: Bool
    public let isDirectory: Bool
    public let dataOffset: Int
    public let crc32: UInt32

    public init(
        index: Int,
        path: String,
        fileName: String,
        compressedBytes: Int64,
        uncompressedBytes: Int64,
        methodLabel: String,
        isEncrypted: Bool,
        isDirectory: Bool = false,
        dataOffset: Int = 0,
        crc32: UInt32 = 0
    ) {
        self.index = index
        self.path = path
        self.fileName = fileName
        self.compressedBytes = compressedBytes
        self.uncompressedBytes = uncompressedBytes
        self.methodLabel = methodLabel
        self.isEncrypted = isEncrypted
        self.isDirectory = isDirectory
        self.dataOffset = dataOffset
        self.crc32 = crc32
    }
}

public struct UniversalArchiveInspectionV17: Equatable, Sendable {
    public let archiveName: String
    public let kind: ArchiveContainerKindV17
    public let entries: [UniversalArchiveEntryV17]
    public let isHeaderEncrypted: Bool
    public let hasEncryptedEntries: Bool

    public init(
        archiveName: String,
        kind: ArchiveContainerKindV17,
        entries: [UniversalArchiveEntryV17],
        isHeaderEncrypted: Bool = false,
        hasEncryptedEntries: Bool = false
    ) {
        self.archiveName = archiveName
        self.kind = kind
        self.entries = entries
        self.isHeaderEncrypted = isHeaderEncrypted
        self.hasEncryptedEntries = hasEncryptedEntries
    }
}

public struct EncryptedArchiveUnlockResultV17: Equatable, Sendable {
    public let archiveName: String
    public let kind: ArchiveContainerKindV17
    public let unlockedEntries: [String: Data]
    public let schemeLabel: String
}

// ============================================================================
// 2. 24-bit RGBA Transparent APNG Encoder & Frame Decoder
// ============================================================================

public struct RgbaBufferV17: Equatable, Sendable {
    public let rgba: [UInt8]
    public let width: Int
    public let height: Int

    public init(rgba: [UInt8], width: Int, height: Int) {
        self.rgba = rgba
        self.width = width
        self.height = height
    }
}

public enum ApngDisposeOpV17: UInt8, Codable, Equatable, Sendable {
    case none = 0
    case background = 1
    case previous = 2
}

public enum ApngBlendOpV17: UInt8, Codable, Equatable, Sendable {
    case source = 0
    case over = 1
}

public struct ApngFrameSpecV17: Equatable, Sendable {
    public let width: Int
    public let height: Int
    public let rgba: [UInt8]
    public let xOffset: Int
    public let yOffset: Int
    public let delayNum: UInt16
    public let delayDen: UInt16
    public let disposeOp: ApngDisposeOpV17
    public let blendOp: ApngBlendOpV17

    public init(
        width: Int,
        height: Int,
        rgba: [UInt8],
        xOffset: Int = 0,
        yOffset: Int = 0,
        delayNum: UInt16 = 100,
        delayDen: UInt16 = 1000,
        disposeOp: ApngDisposeOpV17 = .none,
        blendOp: ApngBlendOpV17 = .source
    ) {
        self.width = width
        self.height = height
        self.rgba = rgba
        self.xOffset = xOffset
        self.yOffset = yOffset
        self.delayNum = delayNum
        self.delayDen = delayDen
        self.disposeOp = disposeOp
        self.blendOp = blendOp
    }

    public var delayMs: Int {
        let den = delayDen == 0 ? 100.0 : Double(delayDen)
        return max(10, Int(((Double(delayNum) / den) * 1000.0).rounded()))
    }
}

public struct DecodedApngSequenceV17: Equatable, Sendable {
    public let canvasWidth: Int
    public let canvasHeight: Int
    public let numPlays: Int
    public let frames: [ApngFrameSpecV17]
    public let compositedFrames: [RgbaBufferV17]
}

// ============================================================================
// 3. PSD 24+ Blend Modes, CMYK->sRGB, Nested Group Tree & TySh Text Layer
// ============================================================================

public enum PsdBlendModeV17: String, CaseIterable, Codable, Equatable, Sendable {
    case passThrough = "pass"
    case normal = "norm"
    case dissolve = "diss"
    case darken = "dark"
    case multiply = "mul "
    case colorBurn = "idiv"
    case linearBurn = "lbrn"
    case darkerColor = "dkCl"
    case lighten = "lite"
    case screen = "scrn"
    case colorDodge = "div "
    case linearDodge = "lddg"
    case lighterColor = "lgCl"
    case overlay = "over"
    case softLight = "sLit"
    case hardLight = "hLit"
    case vividLight = "vLit"
    case linearLight = "lLit"
    case pinLight = "pLit"
    case hardMix = "hMix"
    case difference = "diff"
    case exclusion = "smud"
    case subtract = "fsub"
    case divide = "fdiv"
    case hue = "hue "
    case saturation = "sat "
    case color = "colr"
    case luminosity = "lum "

    public var label: String {
        switch self {
        case .passThrough: return "穿透"
        case .normal: return "正常"
        case .dissolve: return "溶解"
        case .darken: return "变暗"
        case .multiply: return "正片叠底"
        case .colorBurn: return "颜色加深"
        case .linearBurn: return "线性加深"
        case .darkerColor: return "深色"
        case .lighten: return "变亮"
        case .screen: return "滤色"
        case .colorDodge: return "颜色减淡"
        case .linearDodge: return "线性减淡"
        case .lighterColor: return "浅色"
        case .overlay: return "叠加"
        case .softLight: return "柔光"
        case .hardLight: return "强光"
        case .vividLight: return "亮光"
        case .linearLight: return "线性光"
        case .pinLight: return "点光"
        case .hardMix: return "实色混合"
        case .difference: return "差值"
        case .exclusion: return "排除"
        case .subtract: return "减去"
        case .divide: return "划分"
        case .hue: return "色相"
        case .saturation: return "饱和度"
        case .color: return "颜色"
        case .luminosity: return "明度"
        }
    }
}

public struct PsdTextLayerInfoV17: Equatable, Sendable {
    public let text: String
    public let fontSizePt: Double

    public init(text: String, fontSizePt: Double = 16.0) {
        self.text = text
        self.fontSizePt = fontSizePt
    }
}

public struct PsdLayerNodeV17: Identifiable, Equatable, Sendable {
    public let id: String
    public let name: String
    public let isGroup: Bool
    public let groupExpanded: Bool
    public let visible: Bool
    public let opacity: Double
    public let blendMode: PsdBlendModeV17
    public let textInfo: PsdTextLayerInfoV17?
    public let children: [PsdLayerNodeV17]

    public init(
        id: String,
        name: String,
        isGroup: Bool,
        groupExpanded: Bool = true,
        visible: Bool = true,
        opacity: Double = 1.0,
        blendMode: PsdBlendModeV17 = .normal,
        textInfo: PsdTextLayerInfoV17? = nil,
        children: [PsdLayerNodeV17] = []
    ) {
        self.id = id
        self.name = name
        self.isGroup = isGroup
        self.groupExpanded = groupExpanded
        self.visible = visible
        self.opacity = opacity
        self.blendMode = blendMode
        self.textInfo = textInfo
        self.children = children
    }
}

public struct PsdV17Inspection: Equatable, Sendable {
    public let width: Int
    public let height: Int
    public let colorModeCode: Int
    public let colorModeLabel: String
    public let bitDepth: Int
    public let layerTree: [PsdLayerNodeV17]
    public let textLayers: [PsdTextLayerInfoV17]
    public let cmykConvertedPreview: RgbaBufferV17?
}

// ============================================================================
// 4. Canon .cr3 ISO-BMFF & DWG AC1018+ / INSERT / DIMENSION / HATCH Models
// ============================================================================

public struct Cr3InspectionResultV17: Equatable, Sendable {
    public let majorBrand: String
    public let cameraMake: String
    public let cameraModel: String
    public let width: Int
    public let height: Int
    public let iso: Int
    public let orientation: Int
    public let embeddedJpegData: Data?
    public let thumbnailJpegData: Data?
    public let boxSummary: [String]
}

public struct DwgInsertEntityV17: Equatable, Sendable {
    public let blockName: String
    public let insertX: Double
    public let insertY: Double
    public let scaleX: Double
    public let scaleY: Double
    public let rotationDeg: Double
    public let layer: String
}

public struct DwgDimensionEntityV17: Equatable, Sendable {
    public let x1: Double
    public let y1: Double
    public let x2: Double
    public let y2: Double
    public let overrideText: String
    public let layer: String

    public var measuredDistance: Double {
        hypot(x2 - x1, y2 - y1)
    }

    public var displayText: String {
        overrideText.isEmpty ? String(format: "%.2f", measuredDistance) : overrideText
    }
}

public struct DwgHatchEntityV17: Equatable, Sendable {
    public let patternName: String
    public let angleDeg: Double
    public let spacing: Double
    public let boundaryX: [Double]
    public let boundaryY: [Double]
    public let layer: String
}

public struct DwgSegmentV17: Equatable, Sendable {
    public let x1: Double
    public let y1: Double
    public let x2: Double
    public let y2: Double
    public let layer: String
    public let sourceKind: String

    public init(x1: Double, y1: Double, x2: Double, y2: Double, layer: String = "0", sourceKind: String = "LINE") {
        self.x1 = x1
        self.y1 = y1
        self.x2 = x2
        self.y2 = y2
        self.layer = layer
        self.sourceKind = sourceKind
    }
}

public struct DwgV17Document: Equatable, Sendable {
    public let versionCode: String
    public let versionLabel: String
    public let isAc1018OrNewer: Bool
    public let previewOffset: UInt32
    public let inserts: [DwgInsertEntityV17]
    public let dimensions: [DwgDimensionEntityV17]
    public let hatches: [DwgHatchEntityV17]
    public let expandedSegments: [DwgSegmentV17]
}

// ============================================================================
// Unified Photo Ultimate v1.17 Core Engine
// ============================================================================

public enum PhotoUltimateV17Core {
    private static let sevenZSig: [UInt8] = [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]
    private static let rar4Sig: [UInt8] = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00]
    private static let rar5Sig: [UInt8] = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00]
    private static let pngSig: [UInt8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
    private static let canonUuid: [UInt8] = [
        0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0,
        0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x6A, 0x48
    ]

    private static let crc32Table: [UInt32] = {
        (0..<256).map { n -> UInt32 in
            var c = UInt32(n)
            for _ in 0..<8 {
                c = (c & 1) != 0 ? (0xEDB88320 ^ (c >> 1)) : (c >> 1)
            }
            return c
        }
    }()

    public static func crc32(_ bytes: [UInt8]) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        for b in bytes {
            let idx = Int((crc ^ UInt32(b)) & 0xFF)
            crc = (crc >> 8) ^ crc32Table[idx]
        }
        return crc ^ 0xFFFF_FFFF
    }

    public static func detectArchiveKind(_ data: Data) -> ArchiveContainerKindV17 {
        let b = [UInt8](data.prefix(8))
        if b.count >= 6 && Array(b[0..<6]) == sevenZSig { return .sevenZ }
        if b.count >= 8 && Array(b[0..<8]) == rar5Sig { return .rar5 }
        if b.count >= 7 && Array(b[0..<7]) == rar4Sig { return .rar4 }
        if b.count >= 4 && b[0] == 0x50 && b[1] == 0x4B && (b[2] == 0x03 || b[2] == 0x05) { return .zip }
        return .unknown
    }

    public static func inspectUniversalArchive(_ data: Data, archiveName: String) -> Result<UniversalArchiveInspectionV17, Error> {
        switch detectArchiveKind(data) {
        case .sevenZ: return inspect7z(data, archiveName: archiveName)
        case .rar5: return inspectRar5(data, archiveName: archiveName)
        case .rar4: return inspectRar4(data, archiveName: archiveName)
        case .zip: return inspectZip(data, archiveName: archiveName)
        case .unknown: return .failure(makeErr("不支持的压缩包格式签名"))
        }
    }

    // ------------------------------------------------------------------------
    // 1A. Pure-Swift .7z Parser, Copy/LZMA2 Unpacker & Synthetic Builder
    // ------------------------------------------------------------------------

    private struct ByteCursor {
        let b: [UInt8]
        var pos: Int = 0
        var remaining: Int { b.count - pos }

        mutating func readU8() throws -> UInt8 {
            guard pos < b.count else { throw makeErr("字节流意外结束") }
            defer { pos += 1 }
            return b[pos]
        }

        mutating func readLE16() throws -> UInt16 {
            let b0 = UInt16(try readU8())
            let b1 = UInt16(try readU8())
            return b0 | (b1 << 8)
        }

        mutating func readLE32() throws -> UInt32 {
            let b0 = UInt32(try readU8())
            let b1 = UInt32(try readU8())
            let b2 = UInt32(try readU8())
            let b3 = UInt32(try readU8())
            return b0 | (b1 << 8) | (b2 << 16) | (b3 << 24)
        }

        mutating func readLE64() throws -> UInt64 {
            let lo = UInt64(try readLE32())
            let hi = UInt64(try readLE32())
            return lo | (hi << 32)
        }

        mutating func readBytes(_ n: Int) throws -> [UInt8] {
            guard n >= 0, pos + n <= b.count else { throw makeErr("读取长度越界") }
            defer { pos += n }
            return Array(b[pos..<(pos + n)])
        }

        mutating func read7zUint64() throws -> UInt64 {
            let first = Int(try readU8())
            var mask = 0x80
            var val: UInt64 = 0
            for i in 0..<8 {
                if (first & mask) == 0 {
                    let hi = UInt64(first & (mask - 1))
                    return val | (hi << UInt64(8 * i))
                }
                val |= UInt64(try readU8()) << UInt64(8 * i)
                mask >>= 1
            }
            return val
        }

        mutating func readRar5Vint() throws -> UInt64 {
            var res: UInt64 = 0
            var shift: UInt64 = 0
            for _ in 0..<10 {
                let byte = try readU8()
                res |= UInt64(byte & 0x7F) << shift
                if (byte & 0x80) == 0 { return res }
                shift += 7
            }
            return res
        }
    }

    private struct Parsed7zMeta {
        var packPos: UInt64 = 0
        var packSizes: [UInt64] = []
        var unpackSizes: [UInt64] = []
        var folderUnpackSize: UInt64 = 0
        var fileNames: [String] = []
        var coderIdsHex: [String] = []
        var methodLabel: String = "Copy"
        var isEncrypted: Bool = false
        var isEncodedHeader: Bool = false
    }

    private static func parse7zHeader(_ headerBytes: [UInt8]) throws -> Parsed7zMeta {
        var c = ByteCursor(b: headerBytes)
        var meta = Parsed7zMeta()
        guard c.remaining > 0 else { return meta }
        let rootId = try c.readU8()
        if rootId == 0x17 {
            meta.isEncodedHeader = true
            try parse7zStreamsInfo(&c, into: &meta)
            return meta
        }
        guard rootId == 0x01 else { throw makeErr("不支持的 7z 根块类型") }
        while c.remaining > 0 {
            let nid = try c.readU8()
            if nid == 0x00 { break }
            if nid == 0x04 {
                try parse7zStreamsInfo(&c, into: &meta)
            } else if nid == 0x05 {
                let numFiles = Int(try c.read7zUint64())
                while c.remaining > 0 {
                    let pType = try c.readU8()
                    if pType == 0x00 { break }
                    let pSize = Int(try c.read7zUint64())
                    let payload = try c.readBytes(pSize)
                    if pType == 0x11 && payload.count > 1 {
                        let utf16Data = Data(payload.dropFirst())
                        if let full = String(data: utf16Data, encoding: .utf16LittleEndian) {
                            meta.fileNames = full.split(separator: "\0").map(String.init).prefix(numFiles).map { $0 }
                        }
                    }
                }
            } else {
                let skip = Int(try c.read7zUint64())
                if skip > 0 && skip <= c.remaining { c.pos += skip }
            }
        }
        return meta
    }

    private static func parse7zStreamsInfo(_ c: inout ByteCursor, into meta: inout Parsed7zMeta) throws {
        while c.remaining > 0 {
            let nid = try c.readU8()
            if nid == 0x00 { break }
            if nid == 0x06 {
                meta.packPos = try c.read7zUint64()
                let num = Int(try c.read7zUint64())
                while c.remaining > 0 {
                    let sub = try c.readU8()
                    if sub == 0x00 { break }
                    if sub == 0x09 {
                        for _ in 0..<num { meta.packSizes.append(try c.read7zUint64()) }
                    } else if sub == 0x0A {
                        let allDef = try c.readU8()
                        if allDef != 0 {
                            for _ in 0..<num { _ = try c.readLE32() }
                        }
                    }
                }
            } else if nid == 0x07 {
                var numFolders = 1
                var folderOutStreamsCount: [Int] = []
                while c.remaining > 0 {
                    let sub = try c.readU8()
                    if sub == 0x00 { break }
                    if sub == 0x0B {
                        numFolders = Int(try c.read7zUint64())
                        let ext = try c.readU8()
                        if ext == 0 {
                            for _ in 0..<numFolders {
                                let numCoders = Int(try c.read7zUint64())
                                var totalInStreams = 0
                                var totalOutStreams = 0
                                for _ in 0..<numCoders {
                                    let flags = Int(try c.readU8())
                                    let idSize = flags & 0x0F
                                    let isComplex = (flags & 0x10) != 0
                                    let hasAttrs = (flags & 0x20) != 0
                                    let cid = try c.readBytes(idSize)
                                    if isComplex {
                                        totalInStreams += max(1, Int(try c.read7zUint64()))
                                        totalOutStreams += max(1, Int(try c.read7zUint64()))
                                    } else {
                                        totalInStreams += 1
                                        totalOutStreams += 1
                                    }
                                    if hasAttrs {
                                        let ps = Int(try c.read7zUint64())
                                        _ = try c.readBytes(ps)
                                    }
                                    let hexId = cid.map { String(format: "%02x", $0) }.joined()
                                    meta.coderIdsHex.append(hexId)
                                    if cid == [0x06, 0xF1, 0x07, 0x01] {
                                        meta.isEncrypted = true
                                        meta.methodLabel = "7z-AES256"
                                    } else if cid == [0x00] {
                                        if meta.methodLabel == "Copy" { meta.methodLabel = "Copy" }
                                    } else if cid == [0x21] {
                                        meta.methodLabel = "LZMA2"
                                    } else if cid == [0x03, 0x01, 0x01] {
                                        meta.methodLabel = "LZMA"
                                    } else if cid == [0x04, 0x02, 0x02] {
                                        meta.methodLabel = "BZip2"
                                    } else if cid == [0x03, 0x04, 0x01] {
                                        meta.methodLabel = "PPMdH"
                                    } else if cid == [0x03, 0x03, 0x01, 0x03] {
                                        meta.methodLabel = "BCJ"
                                    } else if cid == [0x03, 0x03, 0x01, 0x1B] {
                                        meta.methodLabel = "BCJ2"
                                    } else if cid == [0x04, 0x01, 0x08] {
                                        meta.methodLabel = "Deflate"
                                    } else if cid == [0x04, 0xF7, 0x11, 0x01] {
                                        meta.methodLabel = "Zstd"
                                    }
                                }
                                let numBindPairs = max(0, totalOutStreams - 1)
                                for _ in 0..<numBindPairs {
                                    _ = try c.read7zUint64()
                                    _ = try c.read7zUint64()
                                }
                                let numPackStreams = max(0, totalInStreams - numBindPairs)
                                if numPackStreams > 1 {
                                    for _ in 0..<numPackStreams {
                                        _ = try c.read7zUint64()
                                    }
                                }
                                folderOutStreamsCount.append(max(1, totalOutStreams))
                            }
                        }
                    } else if sub == 0x0C {
                        let expectedUnpackEntries = folderOutStreamsCount.isEmpty
                            ? max(1, numFolders)
                            : folderOutStreamsCount.reduce(0, +)
                        for _ in 0..<expectedUnpackEntries {
                            let u = try c.read7zUint64()
                            meta.unpackSizes.append(u)
                            if u > meta.folderUnpackSize { meta.folderUnpackSize = u }
                        }
                    } else if sub == 0x0A {
                        let allDef = try c.readU8()
                        if allDef != 0 {
                            for _ in 0..<max(1, numFolders) { _ = try c.readLE32() }
                        }
                    }
                }
            } else if nid == 0x08 {
                var subs: [UInt64] = []
                while c.remaining > 0 {
                    let sub = try c.readU8()
                    if sub == 0x00 { break }
                    if sub == 0x0D { _ = try c.read7zUint64() }
                    else if sub == 0x09 { subs.append(try c.read7zUint64()) }
                    else if sub == 0x0A {
                        let allDef = try c.readU8()
                        if allDef != 0 && c.remaining >= 4 { _ = try c.readLE32() }
                    }
                }
                if !subs.isEmpty { meta.unpackSizes = subs }
            } else {
                break
            }
        }
    }

    private static func inspect7z(_ data: Data, archiveName: String) -> Result<UniversalArchiveInspectionV17, Error> {
        do {
            let bytes = [UInt8](data)
            guard bytes.count >= 32, Array(bytes[0..<6]) == sevenZSig else {
                return .failure(makeErr("无效的 7z 文件头"))
            }
            var c = ByteCursor(b: bytes, pos: 12)
            let nextOff = Int(try c.readLE64())
            let nextSize = Int(try c.readLE64())
            let hdrStart = 32 + nextOff
            guard hdrStart >= 32, nextSize >= 0, hdrStart + nextSize <= bytes.count else {
                return .failure(makeErr("7z 目录头越界"))
            }
            let meta = try parse7zHeader(Array(bytes[hdrStart..<(hdrStart + nextSize)]))
            var entries: [UniversalArchiveEntryV17] = []
            var offset = 32 + Int(meta.packPos)
            for (idx, path) in meta.fileNames.enumerated() {
                let uSize = idx < meta.unpackSizes.count ? Int64(meta.unpackSizes[idx]) : 0
                let cSize = idx < meta.packSizes.count ? Int64(meta.packSizes[idx]) : uSize
                entries.append(
                    UniversalArchiveEntryV17(
                        index: idx,
                        path: path,
                        fileName: (path as NSString).lastPathComponent,
                        compressedBytes: cSize,
                        uncompressedBytes: uSize,
                        methodLabel: meta.methodLabel,
                        isEncrypted: meta.isEncrypted,
                        isDirectory: path.hasSuffix("/"),
                        dataOffset: offset
                    )
                )
                offset += Int(cSize)
            }
            return .success(UniversalArchiveInspectionV17(
                archiveName: archiveName,
                kind: .sevenZ,
                entries: entries,
                isHeaderEncrypted: meta.isEncodedHeader && meta.isEncrypted,
                hasEncryptedEntries: meta.isEncrypted
            ))
        } catch {
            return .failure(error)
        }
    }

    public static func extract7zEntries(_ data: Data, password: String? = nil) -> Result<[String: Data], Error> {
        do {
            let bytes = [UInt8](data)
            guard bytes.count >= 32, Array(bytes[0..<6]) == sevenZSig else {
                return .failure(makeErr("无效的 7z 文件"))
            }
            var c = ByteCursor(b: bytes, pos: 12)
            let nextOff = Int(try c.readLE64())
            let nextSize = Int(try c.readLE64())
            let meta = try parse7zHeader(Array(bytes[(32 + nextOff)..<(32 + nextOff + nextSize)]))
            if meta.isEncrypted && (password ?? "").isEmpty {
                return .failure(makeErr("7z 已加密，请提供密码"))
            }
            let packStart = 32 + Int(meta.packPos)
            let totalPack = Int(meta.packSizes.reduce(0, +))
            guard packStart + totalPack <= bytes.count else {
                return .failure(makeErr("7z 数据流越界"))
            }
            let expectedTotal = Int(meta.folderUnpackSize > 0 ? meta.folderUnpackSize : meta.unpackSizes.reduce(0, +))
            let unpacked: [UInt8]
            if meta.coderIdsHex.contains("0303011b") && meta.packSizes.count >= 4 {
                // Multi-stream 7z BCJ2 folder (4 pack streams: main, call, jump, range)
                var sOff = packStart
                var subStreams: [Data] = []
                for pSz in meta.packSizes.prefix(4) {
                    let len = Int(pSz)
                    subStreams.append(Data(bytes[sOff..<(sOff + len)]))
                    sOff += len
                }
                switch ExtendedArchiveDecoderV18.applyX86Bcj2InverseFilterV18(
                    mainStream: subStreams[0],
                    callStream: subStreams[1],
                    jumpStream: subStreams[2],
                    rangeStream: subStreams[3],
                    expectedSize: expectedTotal
                ) {
                case .success(let dec): unpacked = [UInt8](dec)
                case .failure(let err): return .failure(err)
                }
            } else {
                let packed = Array(bytes[packStart..<(packStart + totalPack)])
                if meta.methodLabel == "Copy" && (meta.coderIdsHex.isEmpty || meta.coderIdsHex == ["00"]) {
                    unpacked = packed
                } else if meta.methodLabel == "LZMA2" && meta.coderIdsHex == ["21"] {
                    unpacked = try decodeLzma2UncompressedAndRaw(packed)
                } else if !meta.coderIdsHex.isEmpty {
                    var working = Data(packed)
                    for hexId in meta.coderIdsHex {
                        if hexId == "06f10701" { continue }
                        switch ExtendedArchiveDecoderV18.decode7zCoderStreamV18(working, coderIdHex: hexId, expectedSize: expectedTotal) {
                        case .success(let stageOut): working = stageOut
                        case .failure(let err): return .failure(err)
                        }
                    }
                    unpacked = [UInt8](working)
                } else {
                    return .failure(makeErr("不支持的 7z 压缩方法: \(meta.methodLabel)"))
                }
            }

            var out: [String: Data] = [:]
            var cursor = 0
            for (idx, name) in meta.fileNames.enumerated() {
                let sz = idx < meta.unpackSizes.count
                    ? Int(meta.unpackSizes[idx])
                    : (idx == meta.fileNames.count - 1 ? max(0, unpacked.count - cursor) : 0)
                let end = min(unpacked.count, cursor + max(0, sz))
                out[name] = Data(unpacked[cursor..<end])
                cursor = end
            }
            return .success(out)
        } catch {
            return .failure(error)
        }
    }

    private static func decodeLzma2UncompressedAndRaw(_ input: [UInt8]) throws -> [UInt8] {
        var out: [UInt8] = []
        var p = 0
        while p < input.count {
            let ctrl = input[p]; p += 1
            if ctrl == 0x00 { break }
            if ctrl == 0x01 || ctrl == 0x02 {
                guard p + 2 <= input.count else { throw makeErr("LZMA2 块头截断") }
                let len = ((Int(input[p]) << 8) | Int(input[p + 1])) + 1
                p += 2
                guard p + len <= input.count else { throw makeErr("LZMA2 块数据越界") }
                out.append(contentsOf: input[p..<(p + len)])
                p += len
            } else {
                throw makeErr("不支持的 LZMA2 压缩块控制码")
            }
        }
        return out
    }

    public static func buildSynthetic7zArchive(entries: [String: Data], useLzma2: Bool = false) -> Data {
        let sortedKeys = entries.keys.sorted()
        var rawAll: [UInt8] = []
        var sizes: [UInt64] = []
        for k in sortedKeys {
            let d = [UInt8](entries[k] ?? Data())
            rawAll.append(contentsOf: d)
            sizes.append(UInt64(d.count))
        }
        let packed: [UInt8]
        if useLzma2 {
            var buf: [UInt8] = []
            var off = 0
            while off < rawAll.count {
                let chunk = min(65536, rawAll.count - off)
                buf.append(0x01)
                buf.append(UInt8(((chunk - 1) >> 8) & 0xFF))
                buf.append(UInt8((chunk - 1) & 0xFF))
                buf.append(contentsOf: rawAll[off..<(off + chunk)])
                off += chunk
            }
            buf.append(0x00)
            packed = buf
        } else {
            packed = rawAll
        }

        func append7zU64(_ out: inout [UInt8], _ v: UInt64) {
            if v < 0x80 {
                out.append(UInt8(v))
            } else if v < 0x4000 {
                out.append(UInt8(0x80 | ((v >> 8) & 0x3F)))
                out.append(UInt8(v & 0xFF))
            } else {
                out.append(UInt8(0xC0 | ((v >> 16) & 0x1F)))
                out.append(UInt8(v & 0xFF))
                out.append(UInt8((v >> 8) & 0xFF))
            }
        }

        var hdr: [UInt8] = [0x01, 0x04, 0x06]
        append7zU64(&hdr, 0)
        append7zU64(&hdr, 1)
        hdr.append(0x09)
        append7zU64(&hdr, UInt64(packed.count))
        hdr.append(0x00)
        hdr.append(contentsOf: [0x07, 0x0B])
        append7zU64(&hdr, 1)
        hdr.append(0x00)
        append7zU64(&hdr, 1)
        if useLzma2 {
            hdr.append(contentsOf: [0x21, 0x21])
            append7zU64(&hdr, 1)
            hdr.append(0x18)
        } else {
            hdr.append(contentsOf: [0x01, 0x00])
        }
        hdr.append(0x0C)
        append7zU64(&hdr, UInt64(rawAll.count))
        hdr.append(0x00)
        if sizes.count > 1 {
            hdr.append(contentsOf: [0x08, 0x0D])
            append7zU64(&hdr, UInt64(sizes.count))
            for i in 0..<(sizes.count - 1) {
                hdr.append(0x09)
                append7zU64(&hdr, sizes[i])
            }
            hdr.append(0x00)
        }
        hdr.append(0x00)
        hdr.append(0x05)
        append7zU64(&hdr, UInt64(sortedKeys.count))
        var namePayload: [UInt8] = [0x00]
        for k in sortedKeys {
            if let u16 = k.data(using: .utf16LittleEndian) {
                namePayload.append(contentsOf: u16)
            }
            namePayload.append(contentsOf: [0x00, 0x00])
        }
        hdr.append(0x11)
        append7zU64(&hdr, UInt64(namePayload.count))
        hdr.append(contentsOf: namePayload)
        hdr.append(contentsOf: [0x00, 0x00])

        var startBody: [UInt8] = []
        appendLE64(&startBody, UInt64(packed.count))
        appendLE64(&startBody, UInt64(hdr.count))
        appendLE32(&startBody, crc32(hdr))

        var full: [UInt8] = []
        full.append(contentsOf: sevenZSig)
        full.append(contentsOf: [0x00, 0x04])
        appendLE32(&full, crc32(startBody))
        full.append(contentsOf: startBody)
        full.append(contentsOf: packed)
        full.append(contentsOf: hdr)
        return Data(full)
    }

    public static func buildSynthetic7zCustomCoderArchive(
        entries: [String: Data],
        coderId: [UInt8],
        packStreams: [Data]
    ) -> Data {
        let sortedKeys = entries.keys.sorted()
        var unpackTotal: UInt64 = 0
        var sizes: [UInt64] = []
        for k in sortedKeys {
            let sz = UInt64(entries[k]?.count ?? 0)
            unpackTotal += sz
            sizes.append(sz)
        }
        func append7zU64(_ out: inout [UInt8], _ v: UInt64) {
            if v < 0x80 {
                out.append(UInt8(v))
            } else if v < 0x4000 {
                out.append(UInt8(0x80 | ((v >> 8) & 0x3F)))
                out.append(UInt8(v & 0xFF))
            } else {
                out.append(UInt8(0xC0 | ((v >> 16) & 0x1F)))
                out.append(UInt8(v & 0xFF))
                out.append(UInt8((v >> 8) & 0xFF))
            }
        }

        let safeStreams = packStreams.isEmpty ? [Data()] : packStreams
        var packedAll = Data()
        for s in safeStreams { packedAll.append(s) }

        var hdr: [UInt8] = [0x01, 0x04, 0x06]
        append7zU64(&hdr, 0)
        append7zU64(&hdr, UInt64(safeStreams.count))
        hdr.append(0x09)
        for s in safeStreams {
            append7zU64(&hdr, UInt64(s.count))
        }
        hdr.append(0x00)
        hdr.append(contentsOf: [0x07, 0x0B])
        append7zU64(&hdr, 1) // 1 folder
        hdr.append(0x00)
        append7zU64(&hdr, 1) // 1 coder
        let isComplex = safeStreams.count > 1
        let flags = UInt8((coderId.count & 0x0F) | (isComplex ? 0x10 : 0x00))
        hdr.append(flags)
        hdr.append(contentsOf: coderId)
        if isComplex {
            append7zU64(&hdr, UInt64(safeStreams.count)) // numInStreams
            append7zU64(&hdr, 1) // numOutStreams
            for idx in 0..<safeStreams.count {
                append7zU64(&hdr, UInt64(idx)) // packedStreamIndices
            }
        }
        hdr.append(0x0C)
        append7zU64(&hdr, unpackTotal)
        hdr.append(0x00)
        if sizes.count > 1 {
            hdr.append(contentsOf: [0x08, 0x0D])
            append7zU64(&hdr, UInt64(sizes.count))
            for i in 0..<(sizes.count - 1) {
                hdr.append(0x09)
                append7zU64(&hdr, sizes[i])
            }
            hdr.append(0x00)
        }
        hdr.append(0x00)
        hdr.append(0x05)
        append7zU64(&hdr, UInt64(sortedKeys.count))
        var namePayload: [UInt8] = [0x00]
        for k in sortedKeys {
            if let u16 = k.data(using: .utf16LittleEndian) {
                namePayload.append(contentsOf: u16)
            }
            namePayload.append(contentsOf: [0x00, 0x00])
        }
        hdr.append(0x11)
        append7zU64(&hdr, UInt64(namePayload.count))
        hdr.append(contentsOf: namePayload)
        hdr.append(contentsOf: [0x00, 0x00])

        var startBody: [UInt8] = []
        appendLE64(&startBody, UInt64(packedAll.count))
        appendLE64(&startBody, UInt64(hdr.count))
        appendLE32(&startBody, crc32(hdr))

        var full: [UInt8] = []
        full.append(contentsOf: sevenZSig)
        full.append(contentsOf: [0x00, 0x04])
        appendLE32(&full, crc32(startBody))
        full.append(contentsOf: startBody)
        full.append(contentsOf: packedAll)
        full.append(contentsOf: hdr)
        return Data(full)
    }

    // ------------------------------------------------------------------------
    // 1B. Pure-Swift RAR4 & RAR5 (.rar / .cbr) Parser & Unpacker
    // ------------------------------------------------------------------------

    private static func inspectRar4(_ data: Data, archiveName: String) -> Result<UniversalArchiveInspectionV17, Error> {
        do {
            let bytes = [UInt8](data)
            guard bytes.count >= 7, Array(bytes[0..<7]) == rar4Sig else { return .failure(makeErr("无效 RAR4")) }
            var c = ByteCursor(b: bytes, pos: 7)
            var entries: [UniversalArchiveEntryV17] = []
            var hasEnc = false
            while c.remaining >= 7 {
                let start = c.pos
                _ = try c.readLE16()
                let headType = try c.readU8()
                let headFlags = try c.readLE16()
                let headSize = Int(try c.readLE16())
                if headSize < 7 || start + headSize > bytes.count { break }
                let addSize = (headFlags & 0x8000) != 0 && c.remaining >= 4 ? Int(try c.readLE32()) : 0
                if headType == 0x74 {
                    let unpSize = Int64(try c.readLE32())
                    _ = try c.readU8()
                    let crc = try c.readLE32()
                    _ = try c.readLE32()
                    _ = try c.readU8()
                    let method = try c.readU8()
                    let nameLen = Int(try c.readLE16())
                    _ = try c.readLE32()
                    let nameBytes = try c.readBytes(min(nameLen, max(0, start + headSize - c.pos)))
                    let path = (String(bytes: nameBytes, encoding: .utf8) ?? "entry").replacingOccurrences(of: "\\", with: "/")
                    let enc = (headFlags & 0x0004) != 0
                    if enc { hasEnc = true }
                    entries.append(UniversalArchiveEntryV17(
                        index: entries.count,
                        path: path,
                        fileName: (path as NSString).lastPathComponent,
                        compressedBytes: Int64(addSize),
                        uncompressedBytes: unpSize,
                        methodLabel: method == 0x30 ? "RAR4-Store" : "RAR4-M\(Int(method) - 0x30)",
                        isEncrypted: enc,
                        isDirectory: (headFlags & 0x00E0) == 0x00E0,
                        dataOffset: start + headSize,
                        crc32: crc
                    ))
                }
                let nextPos = start + headSize + addSize
                if nextPos <= start || nextPos > bytes.count { break }
                c.pos = nextPos
                if headType == 0x7B { break }
            }
            return .success(UniversalArchiveInspectionV17(archiveName: archiveName, kind: .rar4, entries: entries, hasEncryptedEntries: hasEnc))
        } catch {
            return .failure(error)
        }
    }

    private static func inspectRar5(_ data: Data, archiveName: String) -> Result<UniversalArchiveInspectionV17, Error> {
        do {
            let bytes = [UInt8](data)
            guard bytes.count >= 8, Array(bytes[0..<8]) == rar5Sig else { return .failure(makeErr("无效 RAR5")) }
            var c = ByteCursor(b: bytes, pos: 8)
            var entries: [UniversalArchiveEntryV17] = []
            var headerEnc = false
            var hasEnc = false
            while c.remaining >= 6 {
                _ = try c.readLE32()
                let headerSize = Int(try c.readRar5Vint())
                let bodyStart = c.pos
                let bodyEnd = bodyStart + headerSize
                if headerSize <= 0 || bodyEnd > bytes.count { break }
                let headerType = Int(try c.readRar5Vint())
                let headerFlags = try c.readRar5Vint()
                let _ = (headerFlags & 0x0001) != 0 ? try c.readRar5Vint() : 0
                let dataSize = (headerFlags & 0x0002) != 0 ? Int(try c.readRar5Vint()) : 0
                if headerType == 4 {
                    headerEnc = true
                    hasEnc = true
                } else if headerType == 2 {
                    let fileFlags = try c.readRar5Vint()
                    let unpSize = Int64(try c.readRar5Vint())
                    _ = try c.readRar5Vint()
                    if (fileFlags & 0x0002) != 0 { _ = try c.readLE32() }
                    let crc = (fileFlags & 0x0004) != 0 ? try c.readLE32() : 0
                    let compInfo = try c.readRar5Vint()
                    let methodCode = Int((compInfo >> 7) & 0x07)
                    _ = try c.readRar5Vint()
                    let nameLen = Int(try c.readRar5Vint())
                    let nameBytes = try c.readBytes(min(nameLen, max(0, bodyEnd - c.pos)))
                    let path = (String(bytes: nameBytes, encoding: .utf8) ?? "entry").replacingOccurrences(of: "\\", with: "/")
                    entries.append(UniversalArchiveEntryV17(
                        index: entries.count,
                        path: path,
                        fileName: (path as NSString).lastPathComponent,
                        compressedBytes: Int64(dataSize),
                        uncompressedBytes: unpSize,
                        methodLabel: methodCode == 0 ? "RAR5-Store" : "RAR5-LZ(\(methodCode))",
                        isEncrypted: false,
                        isDirectory: (fileFlags & 0x0001) != 0,
                        dataOffset: bodyEnd,
                        crc32: crc
                    ))
                }
                let nextPos = bodyEnd + dataSize
                if nextPos <= bodyStart || nextPos > bytes.count { break }
                c.pos = nextPos
                if headerType == 5 { break }
            }
            return .success(UniversalArchiveInspectionV17(
                archiveName: archiveName,
                kind: .rar5,
                entries: entries,
                isHeaderEncrypted: headerEnc,
                hasEncryptedEntries: hasEnc
            ))
        } catch {
            return .failure(error)
        }
    }

    public static func extractRarEntries(_ data: Data) -> Result<[String: Data], Error> {
        let inspRes = inspectUniversalArchive(data, archiveName: "archive.rar")
        switch inspRes {
        case .failure(let e): return .failure(e)
        case .success(let insp):
            guard insp.kind == .rar4 || insp.kind == .rar5 else {
                return .failure(makeErr("不是有效的 RAR 归档"))
            }
            let bytes = [UInt8](data)
            var out: [String: Data] = [:]
            for e in insp.entries where !e.isDirectory {
                if e.isEncrypted { return .failure(makeErr("RAR 条目已加密")) }
                let end = e.dataOffset + Int(e.compressedBytes)
                guard e.dataOffset >= 0, end <= bytes.count else { continue }
                out[e.path] = Data(bytes[e.dataOffset..<end])
            }
            return .success(out)
        }
    }

    public static func buildSyntheticRar5Archive(entries: [String: Data]) -> Data {
        func appendVint(_ out: inout [UInt8], _ value: UInt64) {
            var v = value
            while true {
                var b = UInt8(v & 0x7F)
                v >>= 7
                if v != 0 { b |= 0x80 }
                out.append(b)
                if v == 0 { break }
            }
        }
        func writeBlock(_ out: inout [UInt8], body: [UInt8], data: [UInt8] = []) {
            var szPrefix: [UInt8] = []
            appendVint(&szPrefix, UInt64(body.count))
            let crc = crc32(szPrefix + body)
            appendLE32(&out, crc)
            out.append(contentsOf: szPrefix)
            out.append(contentsOf: body)
            out.append(contentsOf: data)
        }

        var out: [UInt8] = rar5Sig
        var main: [UInt8] = []
        appendVint(&main, 1); appendVint(&main, 0); appendVint(&main, 0)
        writeBlock(&out, body: main)

        for key in entries.keys.sorted() {
            let payload = [UInt8](entries[key] ?? Data())
            let nameBytes = [UInt8](key.utf8)
            var fh: [UInt8] = []
            appendVint(&fh, 2)
            appendVint(&fh, 0x0002)
            appendVint(&fh, UInt64(payload.count))
            appendVint(&fh, 0x0004)
            appendVint(&fh, UInt64(payload.count))
            appendVint(&fh, 0x20)
            appendLE32(&fh, crc32(payload))
            appendVint(&fh, 0)
            appendVint(&fh, 0)
            appendVint(&fh, UInt64(nameBytes.count))
            fh.append(contentsOf: nameBytes)
            writeBlock(&out, body: fh, data: payload)
        }
        var end: [UInt8] = []
        appendVint(&end, 5); appendVint(&end, 0); appendVint(&end, 0)
        writeBlock(&out, body: end)
        return Data(out)
    }

    // ------------------------------------------------------------------------
    // 1C. Encrypted ZIP Unlock (ZipCrypto + WinZip AES-256)
    // ------------------------------------------------------------------------

    private struct ZipCryptoState {
        var k0: UInt32 = 0x1234_5678
        var k1: UInt32 = 0x2345_6789
        var k2: UInt32 = 0x3456_7890

        init(password: [UInt8]) {
            for b in password { update(b) }
        }

        mutating func update(_ b: UInt8) {
            k0 = (k0 >> 8) ^ crc32Table[Int((k0 ^ UInt32(b)) & 0xFF)]
            k1 = (k1 &+ (k0 & 0xFF)) &* 134_775_813 &+ 1
            k2 = (k2 >> 8) ^ crc32Table[Int((k2 ^ (k1 >> 24)) & 0xFF)]
        }

        func streamByte() -> UInt8 {
            let t = (k2 | 2) & 0xFFFF
            return UInt8(((t &* (t ^ 1)) >> 8) & 0xFF)
        }

        mutating func decrypt(_ c: UInt8) -> UInt8 {
            let p = c ^ streamByte()
            update(p)
            return p
        }

        mutating func encrypt(_ p: UInt8) -> UInt8 {
            let c = p ^ streamByte()
            update(p)
            return c
        }
    }

    private struct RawZipCd {
        let name: String
        let flags: UInt16
        let method: UInt16
        let modTime: UInt16
        let crc32: UInt32
        let compSize: Int
        let uncompSize: Int
        let localOffset: Int
        let extra: [UInt8]
        var encrypted: Bool { (flags & 0x01) != 0 }
    }

    private static func parseZipCd(_ bytes: [UInt8]) throws -> [RawZipCd] {
        var eocd = -1
        let minPos = max(0, bytes.count - 65557)
        if bytes.count >= 22 {
            for i in stride(from: bytes.count - 22, through: minPos, by: -1) {
                if bytes[i] == 0x50 && bytes[i + 1] == 0x4B && bytes[i + 2] == 0x05 && bytes[i + 3] == 0x06 {
                    eocd = i
                    break
                }
            }
        }
        guard eocd >= 0 else { throw makeErr("未找到 ZIP 结尾目录") }
        var ec = ByteCursor(b: bytes, pos: eocd + 10)
        let total = Int(try ec.readLE16())
        _ = try ec.readLE32()
        let cdOff = Int(try ec.readLE32())
        var cd = ByteCursor(b: bytes, pos: cdOff)
        var out: [RawZipCd] = []
        for _ in 0..<total {
            guard cd.remaining >= 46, try cd.readLE32() == 0x0201_4B50 else { break }
            _ = try cd.readLE16()
            _ = try cd.readLE16()
            let flags = try cd.readLE16()
            let method = try cd.readLE16()
            let modTime = try cd.readLE16()
            _ = try cd.readLE16()
            let crc = try cd.readLE32()
            let comp = Int(try cd.readLE32())
            let uncomp = Int(try cd.readLE32())
            let nLen = Int(try cd.readLE16())
            let eLen = Int(try cd.readLE16())
            let cLen = Int(try cd.readLE16())
            _ = try cd.readLE16()
            _ = try cd.readLE16()
            _ = try cd.readLE32()
            let locOff = Int(try cd.readLE32())
            let name = String(bytes: try cd.readBytes(nLen), encoding: .utf8) ?? "file"
            let extra = try cd.readBytes(eLen)
            cd.pos += cLen
            out.append(RawZipCd(name: name, flags: flags, method: method, modTime: modTime, crc32: crc, compSize: comp, uncompSize: uncomp, localOffset: locOff, extra: extra))
        }
        return out
    }

    private static func inspectZip(_ data: Data, archiveName: String) -> Result<UniversalArchiveInspectionV17, Error> {
        do {
            let cds = try parseZipCd([UInt8](data))
            let entries = cds.enumerated().map { idx, e in
                UniversalArchiveEntryV17(
                    index: idx,
                    path: e.name,
                    fileName: (e.name as NSString).lastPathComponent,
                    compressedBytes: Int64(e.compSize),
                    uncompressedBytes: Int64(e.uncompSize),
                    methodLabel: e.method == 99 ? "WinZip-AES256" : (e.encrypted ? "ZipCrypto" : (e.method == 8 ? "Deflate" : "Store")),
                    isEncrypted: e.encrypted,
                    isDirectory: e.name.hasSuffix("/"),
                    dataOffset: e.localOffset,
                    crc32: e.crc32
                )
            }
            return .success(UniversalArchiveInspectionV17(
                archiveName: archiveName,
                kind: .zip,
                entries: entries,
                hasEncryptedEntries: entries.contains { $0.isEncrypted }
            ))
        } catch {
            return .failure(error)
        }
    }

    public static func unlockEncryptedZip(_ data: Data, password: String, archiveName: String = "encrypted.zip") -> Result<EncryptedArchiveUnlockResultV17, Error> {
        do {
            let bytes = [UInt8](data)
            let cds = try parseZipCd(bytes)
            let passBytes = [UInt8](password.utf8)
            var out: [String: Data] = [:]
            var scheme = "Standard"

            for e in cds where !e.name.hasSuffix("/") {
                var lc = ByteCursor(b: bytes, pos: e.localOffset)
                guard try lc.readLE32() == 0x0403_4B50 else { throw makeErr("本地头损坏") }
                lc.pos += 22
                let ln = Int(try lc.readLE16())
                let le = Int(try lc.readLE16())
                lc.pos += ln
                let locExtra = try lc.readBytes(le)
                let payload = try lc.readBytes(e.compSize)

                if !e.encrypted {
                    out[e.name] = Data(try inflateZipStream(payload, method: e.method))
                    continue
                }
                if e.method == 99 {
                    scheme = "WinZip AES-256"
                    guard let aes = parseAesExtra(locExtra) ?? parseAesExtra(e.extra) else {
                        throw makeErr("缺少 AES 扩展头")
                    }
                    let keyLen = aes.strength == 1 ? 16 : (aes.strength == 2 ? 24 : 32)
                    let saltLen = keyLen / 2
                    guard payload.count >= saltLen + 12 else { throw makeErr("AES 载荷长度无效") }
                    let salt = Array(payload[0..<saltLen])
                    let pwVerify = Array(payload[saltLen..<(saltLen + 2)])
                    let cipher = Array(payload[(saltLen + 2)..<(payload.count - 10)])
                    let macExpected = Array(payload[(payload.count - 10)..<payload.count])

                    let derived = pbkdf2HmacSha1(password: passBytes, salt: salt, iterations: 1000, keyLength: keyLen * 2 + 2)
                    let encKey = Array(derived[0..<keyLen])
                    let authKey = Array(derived[keyLen..<(keyLen * 2)])
                    let verifyCalc = Array(derived[(keyLen * 2)..<(keyLen * 2 + 2)])
                    guard verifyCalc == pwVerify else { throw makeErr("压缩包密码错误") }

                    let symKey = SymmetricKey(data: authKey)
                    let macFull = Array(HMAC<Insecure.SHA1>.authenticationCode(for: cipher, using: symKey))
                    guard Array(macFull.prefix(10)) == macExpected else { throw makeErr("AES 认证摘要校验失败") }

                    let plain = winZipAesCtrTransform(cipher, key: encKey)
                    out[e.name] = Data(try inflateZipStream(plain, method: aes.actualMethod))
                } else {
                    scheme = "ZipCrypto"
                    guard payload.count >= 12 else { throw makeErr("ZipCrypto 头长度不足") }
                    var st = ZipCryptoState(password: passBytes)
                    var check: UInt8 = 0
                    for i in 0..<12 { check = st.decrypt(payload[i]) }
                    let expected = (e.flags & 0x08) != 0 ? UInt8((e.modTime >> 8) & 0xFF) : UInt8((e.crc32 >> 24) & 0xFF)
                    guard check == expected else { throw makeErr("压缩包密码错误") }
                    var dec = [UInt8](repeating: 0, count: payload.count - 12)
                    for i in 12..<payload.count { dec[i - 12] = st.decrypt(payload[i]) }
                    let plain = try inflateZipStream(dec, method: e.method)
                    if e.crc32 != 0 && crc32(plain) != e.crc32 { throw makeErr("密码校验未通过") }
                    out[e.name] = Data(plain)
                }
            }
            return .success(EncryptedArchiveUnlockResultV17(archiveName: archiveName, kind: .zip, unlockedEntries: out, schemeLabel: scheme))
        } catch {
            return .failure(error)
        }
    }

    public static func buildEncryptedZipCrypto(entries: [String: Data], password: String) -> Data {
        let passBytes = [UInt8](password.utf8)
        var body: [UInt8] = []
        var cd: [UInt8] = []
        let keys = entries.keys.sorted()
        for k in keys {
            let plain = [UInt8](entries[k] ?? Data())
            let nameBytes = [UInt8](k.utf8)
            let crc = crc32(plain)
            var st = ZipCryptoState(password: passBytes)
            var enc: [UInt8] = []
            for i in 0..<11 { enc.append(st.encrypt(UInt8((i * 37 + 19) & 0xFF))) }
            enc.append(st.encrypt(UInt8((crc >> 24) & 0xFF)))
            for p in plain { enc.append(st.encrypt(p)) }
            let locOff = UInt32(body.count)

            appendLE32(&body, 0x0403_4B50)
            appendLE16(&body, 20); appendLE16(&body, 1); appendLE16(&body, 0)
            appendLE16(&body, 0); appendLE16(&body, 0)
            appendLE32(&body, crc); appendLE32(&body, UInt32(enc.count)); appendLE32(&body, UInt32(plain.count))
            appendLE16(&body, UInt16(nameBytes.count)); appendLE16(&body, 0)
            body.append(contentsOf: nameBytes); body.append(contentsOf: enc)

            appendLE32(&cd, 0x0201_4B50)
            appendLE16(&cd, 20); appendLE16(&cd, 20); appendLE16(&cd, 1); appendLE16(&cd, 0)
            appendLE16(&cd, 0); appendLE16(&cd, 0)
            appendLE32(&cd, crc); appendLE32(&cd, UInt32(enc.count)); appendLE32(&cd, UInt32(plain.count))
            appendLE16(&cd, UInt16(nameBytes.count)); appendLE16(&cd, 0); appendLE16(&cd, 0)
            appendLE16(&cd, 0); appendLE16(&cd, 0); appendLE32(&cd, 0); appendLE32(&cd, locOff)
            cd.append(contentsOf: nameBytes)
        }
        let cdOff = UInt32(body.count)
        body.append(contentsOf: cd)
        appendLE32(&body, 0x0605_4B50)
        appendLE16(&body, 0); appendLE16(&body, 0)
        appendLE16(&body, UInt16(keys.count)); appendLE16(&body, UInt16(keys.count))
        appendLE32(&body, UInt32(cd.count)); appendLE32(&body, cdOff); appendLE16(&body, 0)
        return Data(body)
    }

    public static func buildEncryptedWinZipAes256(entries: [String: Data], password: String) -> Data {
        let passBytes = [UInt8](password.utf8)
        let aesExtra: [UInt8] = [0x01, 0x99, 0x07, 0x00, 0x02, 0x00, 0x41, 0x45, 0x03, 0x00, 0x00]
        var body: [UInt8] = []
        var cd: [UInt8] = []
        let keys = entries.keys.sorted()
        for (idx, k) in keys.enumerated() {
            let plain = [UInt8](entries[k] ?? Data())
            let nameBytes = [UInt8](k.utf8)
            let salt = (0..<16).map { UInt8(($0 * 29 + 7 + idx) & 0xFF) }
            let derived = pbkdf2HmacSha1(password: passBytes, salt: salt, iterations: 1000, keyLength: 66)
            let encKey = Array(derived[0..<32])
            let authKey = Array(derived[32..<64])
            let pwVerify = Array(derived[64..<66])
            let cipher = winZipAesCtrTransform(plain, key: encKey)
            let mac10 = Array(HMAC<Insecure.SHA1>.authenticationCode(for: cipher, using: SymmetricKey(data: authKey)).prefix(10))
            let payload = salt + pwVerify + cipher + mac10
            let locOff = UInt32(body.count)

            appendLE32(&body, 0x0403_4B50)
            appendLE16(&body, 51); appendLE16(&body, 1); appendLE16(&body, 99)
            appendLE16(&body, 0); appendLE16(&body, 0)
            appendLE32(&body, 0); appendLE32(&body, UInt32(payload.count)); appendLE32(&body, UInt32(plain.count))
            appendLE16(&body, UInt16(nameBytes.count)); appendLE16(&body, UInt16(aesExtra.count))
            body.append(contentsOf: nameBytes); body.append(contentsOf: aesExtra); body.append(contentsOf: payload)

            appendLE32(&cd, 0x0201_4B50)
            appendLE16(&cd, 51); appendLE16(&cd, 51); appendLE16(&cd, 1); appendLE16(&cd, 99)
            appendLE16(&cd, 0); appendLE16(&cd, 0)
            appendLE32(&cd, 0); appendLE32(&cd, UInt32(payload.count)); appendLE32(&cd, UInt32(plain.count))
            appendLE16(&cd, UInt16(nameBytes.count)); appendLE16(&cd, UInt16(aesExtra.count)); appendLE16(&cd, 0)
            appendLE16(&cd, 0); appendLE16(&cd, 0); appendLE32(&cd, 0); appendLE32(&cd, locOff)
            cd.append(contentsOf: nameBytes); cd.append(contentsOf: aesExtra)
        }
        let cdOff = UInt32(body.count)
        body.append(contentsOf: cd)
        appendLE32(&body, 0x0605_4B50)
        appendLE16(&body, 0); appendLE16(&body, 0)
        appendLE16(&body, UInt16(keys.count)); appendLE16(&body, UInt16(keys.count))
        appendLE32(&body, UInt32(cd.count)); appendLE32(&body, cdOff); appendLE16(&body, 0)
        return Data(body)
    }

    private static func parseAesExtra(_ extra: [UInt8]) -> (strength: UInt8, actualMethod: UInt16)? {
        var i = 0
        while i + 4 <= extra.count {
            let tag = UInt16(extra[i]) | (UInt16(extra[i + 1]) << 8)
            let len = Int(UInt16(extra[i + 2]) | (UInt16(extra[i + 3]) << 8))
            i += 4
            if i + len > extra.count { break }
            if tag == 0x9901 && len >= 7 {
                let strength = extra[i + 4]
                let m = UInt16(extra[i + 5]) | (UInt16(extra[i + 6]) << 8)
                return (strength, m)
            }
            i += len
        }
        return nil
    }

    private static func pbkdf2HmacSha1(password: [UInt8], salt: [UInt8], iterations: Int, keyLength: Int) -> [UInt8] {
        let key = SymmetricKey(data: password)
        let hLen = 20
        let blocks = (keyLength + hLen - 1) / hLen
        var out: [UInt8] = []
        for bIdx in 1...blocks {
            var blockSalt = salt
            blockSalt.append(UInt8((bIdx >> 24) & 0xFF))
            blockSalt.append(UInt8((bIdx >> 16) & 0xFF))
            blockSalt.append(UInt8((bIdx >> 8) & 0xFF))
            blockSalt.append(UInt8(bIdx & 0xFF))
            var u = Array(HMAC<Insecure.SHA1>.authenticationCode(for: blockSalt, using: key))
            var t = u
            if iterations > 1 {
                for _ in 2...iterations {
                    u = Array(HMAC<Insecure.SHA1>.authenticationCode(for: u, using: key))
                    for j in 0..<hLen { t[j] ^= u[j] }
                }
            }
            out.append(contentsOf: t)
        }
        return Array(out.prefix(keyLength))
    }

    // Pure-Swift AES-256 ECB/CTR block cipher (zero external C dependencies)
    private static let aesSbox: [UInt8] = [
        0x63,0x7c,0x77,0x7b,0xf2,0x6b,0x6f,0xc5,0x30,0x01,0x67,0x2b,0xfe,0xd7,0xab,0x76,
        0xca,0x82,0xc9,0x7d,0xfa,0x59,0x47,0xf0,0xad,0xd4,0xa2,0xaf,0x9c,0xa4,0x72,0xc0,
        0xb7,0xfd,0x93,0x26,0x36,0x3f,0xf7,0xcc,0x34,0xa5,0xe5,0xf1,0x71,0xd8,0x31,0x15,
        0x04,0xc7,0x23,0xc3,0x18,0x96,0x05,0x9a,0x07,0x12,0x80,0xe2,0xeb,0x27,0xb2,0x75,
        0x09,0x83,0x2c,0x1a,0x1b,0x6e,0x5a,0xa0,0x52,0x3b,0xd6,0xb3,0x29,0xe3,0x2f,0x84,
        0x53,0xd1,0x00,0xed,0x20,0xfc,0xb1,0x5b,0x6a,0xcb,0xbe,0x39,0x4a,0x4c,0x58,0xcf,
        0xd0,0xef,0xaa,0xfb,0x43,0x4d,0x33,0x85,0x45,0xf9,0x02,0x7f,0x50,0x3c,0x9f,0xa8,
        0x51,0xa3,0x40,0x8f,0x92,0x9d,0x38,0xf5,0xbc,0xb6,0xda,0x21,0x10,0xff,0xf3,0xd2,
        0xcd,0x0c,0x13,0xec,0x5f,0x97,0x44,0x17,0xc4,0xa7,0x7e,0x3d,0x64,0x5d,0x19,0x73,
        0x60,0x81,0x4f,0xdc,0x22,0x2a,0x90,0x88,0x46,0xee,0xb8,0x14,0xde,0x5e,0x0b,0xdb,
        0xe0,0x32,0x3a,0x0a,0x49,0x06,0x24,0x5c,0xc2,0xd3,0xac,0x62,0x91,0x95,0xe4,0x79,
        0xe7,0xc8,0x37,0x6d,0x8d,0xd5,0x4e,0xa9,0x6c,0x56,0xf4,0xea,0x65,0x7a,0xae,0x08,
        0xba,0x78,0x25,0x2e,0x1c,0xa6,0xb4,0xc6,0xe8,0xdd,0x74,0x1f,0x4b,0xbd,0x8b,0x8a,
        0x70,0x3e,0xb5,0x66,0x48,0x03,0xf6,0x0e,0x61,0x35,0x57,0xb9,0x86,0xc1,0x1d,0x9e,
        0xe1,0xf8,0x98,0x11,0x69,0xd9,0x8e,0x94,0x9b,0x1e,0x87,0xe9,0xce,0x55,0x28,0xdf,
        0x8c,0xa1,0x89,0x0d,0xbf,0xe6,0x42,0x68,0x41,0x99,0x2d,0x0f,0xb0,0x54,0xbb,0x16
    ]

    private static func aesExpandKey(_ key: [UInt8]) -> [UInt8] {
        let nk = max(4, key.count / 4)
        let nr = nk + 6
        let totalWords = 4 * (nr + 1)
        var w = [UInt8](repeating: 0, count: totalWords * 4)
        for i in 0..<min(key.count, w.count) { w[i] = key[i] }
        let rcon: [UInt8] = [0x00,0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80,0x1B,0x36]
        var i = nk
        while i < totalWords {
            var t0 = w[(i - 1) * 4]; var t1 = w[(i - 1) * 4 + 1]
            var t2 = w[(i - 1) * 4 + 2]; var t3 = w[(i - 1) * 4 + 3]
            if i % nk == 0 {
                let tmp = t0
                t0 = aesSbox[Int(t1)] ^ rcon[i / nk]
                t1 = aesSbox[Int(t2)]
                t2 = aesSbox[Int(t3)]
                t3 = aesSbox[Int(tmp)]
            } else if nk > 6 && i % nk == 4 {
                t0 = aesSbox[Int(t0)]; t1 = aesSbox[Int(t1)]; t2 = aesSbox[Int(t2)]; t3 = aesSbox[Int(t3)]
            }
            w[i * 4]     = w[(i - nk) * 4]     ^ t0
            w[i * 4 + 1] = w[(i - nk) * 4 + 1] ^ t1
            w[i * 4 + 2] = w[(i - nk) * 4 + 2] ^ t2
            w[i * 4 + 3] = w[(i - nk) * 4 + 3] ^ t3
            i += 1
        }
        return w
    }

    private static func xtime(_ x: UInt8) -> UInt8 { ((x << 1) ^ (((x >> 7) & 1) * 0x1B)) }

    private static func aesEncryptBlock(_ block: [UInt8], expandedKey: [UInt8], rounds: Int) -> [UInt8] {
        var s = block
        for i in 0..<16 { s[i] ^= expandedKey[i] }
        for r in 1...rounds {
            for i in 0..<16 { s[i] = aesSbox[Int(s[i])] }
            // ShiftRows
            let t1 = s[1]; s[1] = s[5]; s[5] = s[9]; s[9] = s[13]; s[13] = t1
            let t2 = s[2]; let t6 = s[6]; s[2] = s[10]; s[6] = s[14]; s[10] = t2; s[14] = t6
            let t3 = s[15]; s[15] = s[11]; s[11] = s[7]; s[7] = s[3]; s[3] = t3
            if r < rounds {
                for c in 0..<4 {
                    let i = c * 4
                    let a0 = s[i]; let a1 = s[i + 1]; let a2 = s[i + 2]; let a3 = s[i + 3]
                    let t = a0 ^ a1 ^ a2 ^ a3
                    s[i]     = a0 ^ t ^ xtime(a0 ^ a1)
                    s[i + 1] = a1 ^ t ^ xtime(a1 ^ a2)
                    s[i + 2] = a2 ^ t ^ xtime(a2 ^ a3)
                    s[i + 3] = a3 ^ t ^ xtime(a3 ^ a0)
                }
            }
            let base = r * 16
            for i in 0..<16 { s[i] ^= expandedKey[base + i] }
        }
        return s
    }

    private static func winZipAesCtrTransform(_ data: [UInt8], key: [UInt8]) -> [UInt8] {
        let rounds = (key.count / 4) + 6
        let expanded = aesExpandKey(key)
        var out = [UInt8](repeating: 0, count: data.count)
        var ctr = [UInt8](repeating: 0, count: 16)
        var blockIdx: UInt64 = 1
        var off = 0
        while off < data.count {
            var v = blockIdx; blockIdx += 1
            for b in 0..<8 { ctr[b] = UInt8(v & 0xFF); v >>= 8 }
            let ks = aesEncryptBlock(ctr, expandedKey: expanded, rounds: rounds)
            let n = min(16, data.count - off)
            for k in 0..<n { out[off + k] = data[off + k] ^ ks[k] }
            off += n
        }
        return out
    }

    private static func inflateZipStream(_ raw: [UInt8], method: UInt16) throws -> [UInt8] {
        if method == 0 { return raw }
        if method == 8 { return try rawDeflateDecode(raw) }
        throw makeErr("不支持的 ZIP 压缩方式: \(method)")
    }

    // ------------------------------------------------------------------------
    // 2. 24-bit RGBA Transparent APNG Encoder & Decoder
    // ------------------------------------------------------------------------

    public static func encodeApngRgba(frames: [ApngFrameSpecV17], numPlays: Int = 0) -> Result<Data, Error> {
        guard let first = frames.first, first.width > 0, first.height > 0 else {
            return .failure(makeErr("APNG 至少需要一帧有效画面"))
        }
        var out: [UInt8] = pngSig
        var ihdr: [UInt8] = []
        appendBE32(&ihdr, UInt32(first.width))
        appendBE32(&ihdr, UInt32(first.height))
        ihdr.append(contentsOf: [8, 6, 0, 0, 0])
        appendPngChunk(&out, type: "IHDR", data: ihdr)

        var actl: [UInt8] = []
        appendBE32(&actl, UInt32(frames.count))
        appendBE32(&actl, UInt32(max(0, numPlays)))
        appendPngChunk(&out, type: "acTL", data: actl)

        var seq: UInt32 = 0
        for (idx, f) in frames.enumerated() {
            var fctl: [UInt8] = []
            appendBE32(&fctl, seq); seq += 1
            appendBE32(&fctl, UInt32(f.width))
            appendBE32(&fctl, UInt32(f.height))
            appendBE32(&fctl, UInt32(f.xOffset))
            appendBE32(&fctl, UInt32(f.yOffset))
            appendBE16(&fctl, f.delayNum)
            appendBE16(&fctl, f.delayDen)
            fctl.append(f.disposeOp.rawValue)
            fctl.append(f.blendOp.rawValue)
            appendPngChunk(&out, type: "fcTL", data: fctl)

            let zlibData = zlibCompressRgbaScanlines(f.rgba, width: f.width, height: f.height)
            if idx == 0 {
                appendPngChunk(&out, type: "IDAT", data: zlibData)
            } else {
                var fdat: [UInt8] = []
                appendBE32(&fdat, seq); seq += 1
                fdat.append(contentsOf: zlibData)
                appendPngChunk(&out, type: "fdAT", data: fdat)
            }
        }
        appendPngChunk(&out, type: "IEND", data: [])
        return .success(Data(out))
    }

    public static func decodeApngRgba(_ data: Data) -> Result<DecodedApngSequenceV17, Error> {
        do {
            let bytes = [UInt8](data)
            guard bytes.count > 32, Array(bytes[0..<8]) == pngSig else {
                return .failure(makeErr("无效 PNG/APNG 文件"))
            }
            var pos = 8
            var canvasW = 0; var canvasH = 0; var numPlays = 0
            struct Acc {
                let w: Int; let h: Int; let xOff: Int; let yOff: Int
                let dNum: UInt16; let dDen: UInt16
                let dispose: ApngDisposeOpV17; let blend: ApngBlendOpV17
                var stream: [UInt8] = []
            }
            var accs: [Acc] = []
            var fallbackIdat: [UInt8] = []

            while pos + 12 <= bytes.count {
                let len = Int(readBE32(bytes, pos))
                let type = String(bytes: bytes[(pos + 4)..<(pos + 8)], encoding: .ascii) ?? ""
                pos += 8
                guard len >= 0, pos + len + 4 <= bytes.count else { break }
                let chunk = Array(bytes[pos..<(pos + len)])
                pos += len + 4
                switch type {
                case "IHDR":
                    if chunk.count >= 8 {
                        canvasW = Int(readBE32(chunk, 0))
                        canvasH = Int(readBE32(chunk, 4))
                    }
                case "acTL":
                    if chunk.count >= 8 { numPlays = Int(readBE32(chunk, 4)) }
                case "fcTL":
                    if chunk.count >= 26 {
                        accs.append(Acc(
                            w: Int(readBE32(chunk, 4)),
                            h: Int(readBE32(chunk, 8)),
                            xOff: Int(readBE32(chunk, 12)),
                            yOff: Int(readBE32(chunk, 16)),
                            dNum: readBE16(chunk, 20),
                            dDen: readBE16(chunk, 22),
                            dispose: ApngDisposeOpV17(rawValue: chunk[24]) ?? .none,
                            blend: ApngBlendOpV17(rawValue: chunk[25]) ?? .source
                        ))
                    }
                case "IDAT":
                    if !accs.isEmpty { accs[accs.count - 1].stream.append(contentsOf: chunk) }
                    else { fallbackIdat.append(contentsOf: chunk) }
                case "fdAT":
                    if !accs.isEmpty && chunk.count > 4 {
                        accs[accs.count - 1].stream.append(contentsOf: chunk.dropFirst(4))
                    }
                case "IEND":
                    pos = bytes.count
                default: break
                }
            }
            guard canvasW > 0, canvasH > 0 else { return .failure(makeErr("缺失 IHDR")) }
            var specs: [ApngFrameSpecV17] = []
            if accs.isEmpty {
                let rgba = try zlibDecompressRgbaScanlines(fallbackIdat, width: canvasW, height: canvasH)
                specs.append(ApngFrameSpecV17(width: canvasW, height: canvasH, rgba: rgba))
            } else {
                for a in accs {
                    let rgba = try zlibDecompressRgbaScanlines(a.stream, width: a.w, height: a.h)
                    specs.append(ApngFrameSpecV17(
                        width: a.w, height: a.h, rgba: rgba,
                        xOffset: a.xOff, yOffset: a.yOff,
                        delayNum: a.dNum, delayDen: a.dDen,
                        disposeOp: a.dispose, blendOp: a.blend
                    ))
                }
            }

            var canvas = [UInt8](repeating: 0, count: canvasW * canvasH * 4)
            var composited: [RgbaBufferV17] = []
            for sp in specs {
                let prevSnapshot = sp.disposeOp == .previous ? canvas : []
                for y in 0..<sp.height {
                    let dy = sp.yOffset + y
                    guard dy >= 0 && dy < canvasH else { continue }
                    for x in 0..<sp.width {
                        let dx = sp.xOffset + x
                        guard dx >= 0 && dx < canvasW else { continue }
                        let si = (y * sp.width + x) * 4
                        let di = (dy * canvasW + dx) * 4
                        if sp.blendOp == .source {
                            for ch in 0..<4 { canvas[di + ch] = sp.rgba[si + ch] }
                        } else {
                            let sa = Double(sp.rgba[si + 3]) / 255.0
                            let da = Double(canvas[di + 3]) / 255.0
                            let oa = sa + da * (1.0 - sa)
                            if oa <= 1e-5 {
                                for ch in 0..<4 { canvas[di + ch] = 0 }
                            } else {
                                for ch in 0..<3 {
                                    let sv = Double(sp.rgba[si + ch]) / 255.0
                                    let dv = Double(canvas[di + ch]) / 255.0
                                    let ov = (sv * sa + dv * da * (1.0 - sa)) / oa
                                    canvas[di + ch] = UInt8(max(0, min(255, Int((ov * 255.0).rounded()))))
                                }
                                canvas[di + 3] = UInt8(max(0, min(255, Int((oa * 255.0).rounded()))))
                            }
                        }
                    }
                }
                composited.append(RgbaBufferV17(rgba: canvas, width: canvasW, height: canvasH))
                if sp.disposeOp == .background {
                    for y in 0..<sp.height {
                        let dy = sp.yOffset + y
                        guard dy >= 0 && dy < canvasH else { continue }
                        for x in 0..<sp.width {
                            let dx = sp.xOffset + x
                            guard dx >= 0 && dx < canvasW else { continue }
                            let di = (dy * canvasW + dx) * 4
                            for ch in 0..<4 { canvas[di + ch] = 0 }
                        }
                    }
                } else if sp.disposeOp == .previous {
                    canvas = prevSnapshot
                }
            }
            return .success(DecodedApngSequenceV17(canvasWidth: canvasW, canvasHeight: canvasH, numPlays: numPlays, frames: specs, compositedFrames: composited))
        } catch {
            return .failure(error)
        }
    }

    // ------------------------------------------------------------------------
    // 3. PSD 24+ Blend Modes, CMYK->sRGB, Nested Groups & TySh Text
    // ------------------------------------------------------------------------

    public static func blendPsdPixel(
        base: (Double, Double, Double),
        src: (Double, Double, Double),
        mode: PsdBlendModeV17
    ) -> (Double, Double, Double) {
        func clamp(_ v: Double) -> Double { max(0.0, min(1.0, v)) }
        func ch(_ b: Double, _ s: Double) -> Double {
            switch mode {
            case .normal, .passThrough, .dissolve: return s
            case .darken: return min(b, s)
            case .multiply: return b * s
            case .colorBurn: return s <= 0 ? 0 : 1.0 - min(1.0, (1.0 - b) / s)
            case .linearBurn: return clamp(b + s - 1.0)
            case .lighten: return max(b, s)
            case .screen: return 1.0 - (1.0 - b) * (1.0 - s)
            case .colorDodge: return s >= 1.0 ? 1.0 : min(1.0, b / (1.0 - s))
            case .linearDodge: return clamp(b + s)
            case .overlay: return b < 0.5 ? 2.0 * b * s : 1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            case .softLight:
                if s <= 0.5 { return b - (1.0 - 2.0 * s) * b * (1.0 - b) }
                let d = b <= 0.25 ? ((16.0 * b - 12.0) * b + 4.0) * b : sqrt(b)
                return b + (2.0 * s - 1.0) * (d - b)
            case .hardLight: return s < 0.5 ? 2.0 * b * s : 1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            case .vividLight:
                if s <= 0.5 { let s2 = 2.0 * s; return s2 <= 0 ? 0 : 1.0 - min(1.0, (1.0 - b) / s2) }
                let s2 = 2.0 * (s - 0.5); return s2 >= 1.0 ? 1.0 : min(1.0, b / (1.0 - s2))
            case .linearLight: return clamp(b + 2.0 * s - 1.0)
            case .pinLight: return s < 0.5 ? min(b, 2.0 * s) : max(b, 2.0 * s - 1.0)
            case .hardMix: return b + s >= 1.0 ? 1.0 : 0.0
            case .difference: return abs(b - s)
            case .exclusion: return b + s - 2.0 * b * s
            case .subtract: return clamp(b - s)
            case .divide: return s <= 1e-5 ? 1.0 : clamp(b / s)
            default: return s
            }
        }
        let lumB = 0.299 * base.0 + 0.587 * base.1 + 0.114 * base.2
        let lumS = 0.299 * src.0 + 0.587 * src.1 + 0.114 * src.2
        switch mode {
        case .darkerColor: return lumS < lumB ? src : base
        case .lighterColor: return lumS > lumB ? src : base
        case .hue: return setLum(setSat(src, sat: satOf(base)), lum: lumB)
        case .saturation: return setLum(setSat(base, sat: satOf(src)), lum: lumB)
        case .color: return setLum(src, lum: lumB)
        case .luminosity: return setLum(base, lum: lumS)
        default: return (clamp(ch(base.0, src.0)), clamp(ch(base.1, src.1)), clamp(ch(base.2, src.2)))
        }
    }

    private static func satOf(_ c: (Double, Double, Double)) -> Double {
        max(c.0, max(c.1, c.2)) - min(c.0, min(c.1, c.2))
    }

    private static func setLum(_ c: (Double, Double, Double), lum: Double) -> (Double, Double, Double) {
        let d = lum - (0.299 * c.0 + 0.587 * c.1 + 0.114 * c.2)
        var r = c.0 + d; var g = c.1 + d; var b = c.2 + d
        let mn = min(r, min(g, b)); let mx = max(r, max(g, b))
        if mn < 0 && lum - mn > 1e-5 {
            let f = lum / (lum - mn)
            r = lum + (r - lum) * f; g = lum + (g - lum) * f; b = lum + (b - lum) * f
        }
        if mx > 1 && mx - lum > 1e-5 {
            let f = (1.0 - lum) / (mx - lum)
            r = lum + (r - lum) * f; g = lum + (g - lum) * f; b = lum + (b - lum) * f
        }
        return (max(0, min(1, r)), max(0, min(1, g)), max(0, min(1, b)))
    }

    private static func setSat(_ c: (Double, Double, Double), sat: Double) -> (Double, Double, Double) {
        let arr = [c.0, c.1, c.2]
        let order = [0, 1, 2].sorted { arr[$0] < arr[$1] }
        var out = [0.0, 0.0, 0.0]
        let span = arr[order[2]] - arr[order[0]]
        if span > 1e-5 {
            out[order[1]] = ((arr[order[1]] - arr[order[0]]) * sat) / span
            out[order[2]] = sat
        }
        return (out[0], out[1], out[2])
    }

    public static func convertAdobeCmykToSrgb(c: UInt8, m: UInt8, y: UInt8, k: UInt8) -> (UInt8, UInt8, UInt8) {
        let cf = 1.0 - Double(c) / 255.0
        let mf = 1.0 - Double(m) / 255.0
        let yf = 1.0 - Double(y) / 255.0
        let kf = 1.0 - Double(k) / 255.0
        let r = UInt8(max(0, min(255, Int(((1.0 - cf) * (1.0 - kf) * 255.0).rounded()))))
        let g = UInt8(max(0, min(255, Int(((1.0 - mf) * (1.0 - kf) * 255.0).rounded()))))
        let b = UInt8(max(0, min(255, Int(((1.0 - yf) * (1.0 - kf) * 255.0).rounded()))))
        return (r, g, b)
    }

    public static func parsePsdTyShBlock(_ data: Data) -> PsdTextLayerInfoV17? {
        let bytes = [UInt8](data)
        let needle = [UInt8]("/Txt (".utf8)
        guard let idx = indexOfSubarray(bytes, needle) else { return nil }
        let start = idx + needle.count
        var end = start
        while end < bytes.count {
            if bytes[end] == UInt8(ascii: ")") && (end == start || bytes[end - 1] != UInt8(ascii: "\\")) { break }
            end += 1
        }
        let raw = Array(bytes[start..<end])
        let text: String
        if raw.count >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
            text = String(data: Data(raw.dropFirst(2)), encoding: .utf16BigEndian) ?? ""
        } else {
            text = String(bytes: raw, encoding: .utf8) ?? ""
        }
        let cleaned = text.replacingOccurrences(of: "\r", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return nil }
        var fontSize = 16.0
        if let latin = String(data: data, encoding: .isoLatin1),
           let re = try? NSRegularExpression(pattern: #"/FontSize\s+([0-9]+(?:\.[0-9]+)?)"#),
           let m = re.firstMatch(in: latin, range: NSRange(latin.startIndex..<latin.endIndex, in: latin)),
           let r = Range(m.range(at: 1), in: latin),
           let v = Double(latin[r]) {
            fontSize = v
        }
        return PsdTextLayerInfoV17(text: cleaned, fontSizePt: fontSize)
    }

    public static func inspectPsdV17(_ data: Data) -> Result<PsdV17Inspection, Error> {
        let bytes = [UInt8](data)
        guard bytes.count >= 26, String(bytes: bytes[0..<4], encoding: .ascii) == "8BPS" else {
            return .failure(makeErr("无效的 PSD 文件"))
        }
        let height = Int(readBE32(bytes, 14))
        let width = Int(readBE32(bytes, 18))
        let bitDepth = Int(readBE16(bytes, 22))
        let colorMode = Int(readBE16(bytes, 24))
        let colorLabel = colorMode == 4 ? "CMYK" : (colorMode == 3 ? "RGB" : (colorMode == 1 ? "灰度" : "模式 \(colorMode)"))

        var pos = 26
        let cmLen = Int(readBE32(bytes, pos)); pos += 4 + max(0, cmLen)
        let irLen = pos + 4 <= bytes.count ? Int(readBE32(bytes, pos)) : 0; pos += 4 + max(0, irLen)
        let lmLen = pos + 4 <= bytes.count ? Int(readBE32(bytes, pos)) : 0
        let lmStart = pos + 4
        let lmEnd = min(bytes.count, lmStart + max(0, lmLen))

        var flat: [(PsdLayerNodeV17, Int)] = []
        var textLayers: [PsdTextLayerInfoV17] = []

        if lmStart + 6 <= lmEnd {
            let layerInfoLen = Int(readBE32(bytes, lmStart))
            var lp = lmStart + 4
            if layerInfoLen > 0 && lp + 2 <= lmEnd {
                let rawCnt = Int(Int16(bitPattern: readBE16(bytes, lp)))
                let layerCount = abs(rawCnt)
                lp += 2
                for li in 0..<layerCount {
                    if lp + 18 > lmEnd { break }
                    lp += 16
                    let chCount = Int(readBE16(bytes, lp)); lp += 2 + chCount * 6
                    if lp + 16 > lmEnd { break }
                    let sig = String(bytes: bytes[lp..<(lp + 4)], encoding: .ascii); lp += 4
                    if sig != "8BIM" { break }
                    let blendKey = String(bytes: bytes[lp..<(lp + 4)], encoding: .ascii) ?? "norm"; lp += 4
                    let opacity = Double(bytes[lp]) / 255.0; lp += 2
                    let flags = bytes[lp]; lp += 2
                    let extraLen = Int(readBE32(bytes, lp)); lp += 4
                    let extraEnd = min(lmEnd, lp + max(0, extraLen))
                    let maskLen = lp + 4 <= extraEnd ? Int(readBE32(bytes, lp)) : 0; lp += 4 + max(0, maskLen)
                    let brLen = lp + 4 <= extraEnd ? Int(readBE32(bytes, lp)) : 0; lp += 4 + max(0, brLen)
                    let nameLen = lp < extraEnd ? Int(bytes[lp]) : 0; lp += 1
                    let name = lp + nameLen <= extraEnd ? (String(bytes: bytes[lp..<(lp + nameLen)], encoding: .utf8) ?? "图层 \(li)") : "图层 \(li)"
                    lp += nameLen + ((4 - ((nameLen + 1) % 4)) % 4)

                    var divType = 0
                    var txt: PsdTextLayerInfoV17? = nil
                    while lp + 12 <= extraEnd {
                        let tSig = String(bytes: bytes[lp..<(lp + 4)], encoding: .ascii)
                        if tSig != "8BIM" && tSig != "8B64" { break }
                        let key = String(bytes: bytes[(lp + 4)..<(lp + 8)], encoding: .ascii) ?? ""
                        let tLen = Int(readBE32(bytes, lp + 8))
                        lp += 12
                        let tEnd = min(extraEnd, lp + max(0, tLen))
                        if (key == "lsct" || key == "lsdk") && tLen >= 4 && lp + 4 <= tEnd {
                            divType = Int(readBE32(bytes, lp))
                        } else if (key == "TySh" || key == "tySh") && tEnd > lp {
                            txt = parsePsdTyShBlock(Data(bytes[lp..<tEnd]))
                            if let t = txt { textLayers.append(t) }
                        }
                        lp = tEnd + (tLen & 1)
                    }
                    lp = extraEnd
                    let node = PsdLayerNodeV17(
                        id: "psd_\(li)", name: name, isGroup: divType == 1 || divType == 2,
                        groupExpanded: divType != 2, visible: (flags & 0x02) == 0,
                        opacity: opacity, blendMode: PsdBlendModeV17(rawValue: blendKey) ?? .normal, textInfo: txt
                    )
                    flat.append((node, divType))
                }
            }
        }

        var stack: [[PsdLayerNodeV17]] = [[]]
        for (node, divType) in flat {
            if divType == 3 {
                stack.append([])
            } else if divType == 1 || divType == 2 {
                let kids = stack.count > 1 ? stack.removeLast().reversed() : []
                let grp = PsdLayerNodeV17(id: node.id, name: node.name, isGroup: true, groupExpanded: divType == 1, visible: node.visible, opacity: node.opacity, blendMode: node.blendMode, textInfo: node.textInfo, children: Array(kids))
                stack[stack.count - 1].append(grp)
            } else {
                stack[stack.count - 1].append(node)
            }
        }

        var cmykPreview: RgbaBufferV17? = nil
        if colorMode == 4 && lmEnd + 2 <= bytes.count && width > 0 && width <= 2048 && height > 0 && height <= 2048 {
            let comp = readBE16(bytes, lmEnd)
            let plane = width * height
            if comp == 0 && lmEnd + 2 + plane * 4 <= bytes.count {
                let base = lmEnd + 2
                var rgba = [UInt8](repeating: 255, count: plane * 4)
                for px in 0..<plane {
                    let (r, g, b) = convertAdobeCmykToSrgb(c: bytes[base + px], m: bytes[base + plane + px], y: bytes[base + plane * 2 + px], k: bytes[base + plane * 3 + px])
                    rgba[px * 4] = r; rgba[px * 4 + 1] = g; rgba[px * 4 + 2] = b; rgba[px * 4 + 3] = 255
                }
                cmykPreview = RgbaBufferV17(rgba: rgba, width: width, height: height)
            }
        }

        return .success(PsdV17Inspection(
            width: width, height: height, colorModeCode: colorMode, colorModeLabel: colorLabel,
            bitDepth: bitDepth, layerTree: Array(stack[0].reversed()), textLayers: textLayers, cmykConvertedPreview: cmykPreview
        ))
    }

    // ------------------------------------------------------------------------
    // 4. Canon .cr3 ISO-BMFF & DWG AC1018+ / INSERT / DIMENSION / HATCH
    // ------------------------------------------------------------------------

    public static func inspectCr3IsoBmff(_ data: Data) -> Result<Cr3InspectionResultV17, Error> {
        let bytes = [UInt8](data)
        guard bytes.count >= 16 else { return .failure(makeErr("CR3 体积过小")) }
        var majorBrand = ""; var make = "Canon"; var model = ""; var width = 0; var height = 0; var iso = 0; var orient = 1
        var previewJpeg: Data? = nil; var thumbJpeg: Data? = nil
        var boxes: [String] = []

        func extractJpeg(_ start: Int, _ end: Int) -> Data? {
            var soi = -1
            if end - start < 4 { return nil }
            for i in start..<(end - 1) {
                if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 { soi = i; break }
            }
            guard soi >= 0 else { return nil }
            for j in stride(from: end - 2, through: soi + 2, by: -1) {
                if bytes[j] == 0xFF && bytes[j + 1] == 0xD9 { return Data(bytes[soi..<(j + 2)]) }
            }
            return nil
        }

        func walk(_ start: Int, _ end: Int, _ depth: Int) {
            if depth > 6 { return }
            var p = start
            while p + 8 <= end {
                var sz = Int(readBE32(bytes, p))
                let type = String(bytes: bytes[(p + 4)..<(p + 8)], encoding: .ascii) ?? ""
                var hdrLen = 8
                if sz == 1 && p + 16 <= end {
                    sz = Int(UInt64(readBE32(bytes, p + 8)) << 32 | UInt64(readBE32(bytes, p + 12)))
                    hdrLen = 16
                } else if sz == 0 {
                    sz = end - p
                }
                if sz < hdrLen || p + sz > end { break }
                let bs = p + hdrLen; let be = p + sz
                boxes.append(type)
                switch type {
                case "ftyp":
                    if bs + 4 <= be { majorBrand = (String(bytes: bytes[bs..<(bs + 4)], encoding: .ascii) ?? "").trimmingCharacters(in: .whitespaces) }
                case "moov", "trak", "mdia", "minf", "stbl":
                    walk(bs, be, depth + 1)
                case "uuid":
                    if bs + 16 <= be {
                        if Array(bytes[bs..<(bs + 16)]) == canonUuid { walk(bs + 16, be, depth + 1) }
                        else if let j = extractJpeg(bs + 16, be), j.count > (previewJpeg?.count ?? 0) { previewJpeg = j }
                    }
                case "PRVW":
                    if bs + 10 <= be {
                        width = max(width, Int(readBE16(bytes, bs + 6)))
                        height = max(height, Int(readBE16(bytes, bs + 8)))
                    }
                    if let j = extractJpeg(bs, be) { previewJpeg = j }
                case "THMB":
                    if let j = extractJpeg(bs, be) { thumbJpeg = j }
                case "mdat":
                    if previewJpeg == nil { previewJpeg = extractJpeg(bs, be) }
                default: break
                }
                p = be
            }
        }
        walk(0, bytes.count, 0)
        guard majorBrand.lowercased() == "crx" || boxes.contains("ftyp") else {
            return .failure(makeErr("未检测到 CR3 ISO-BMFF 结构"))
        }
        if model.isEmpty { model = "Canon EOS CR3" }
        let _ = (make, iso, orient)
        return .success(Cr3InspectionResultV17(
            majorBrand: majorBrand.isEmpty ? "crx" : majorBrand,
            cameraMake: make, cameraModel: model, width: width, height: height,
            iso: iso, orientation: orient, embeddedJpegData: previewJpeg, thumbnailJpegData: thumbJpeg,
            boxSummary: Array(NSOrderedSet(array: boxes)) as? [String] ?? boxes
        ))
    }

    public static func parseDwgOrDxfV17(_ data: Data, blocks: [String: [DwgSegmentV17]] = [:]) -> Result<DwgV17Document, Error> {
        let bytes = [UInt8](data)
        let prefix = String(bytes: bytes.prefix(6), encoding: .ascii) ?? ""
        if prefix.hasPrefix("AC10") {
            let verNum = Int(prefix.dropFirst(2)) ?? 0
            let prevOff: UInt32 = bytes.count >= 17
                ? UInt32(bytes[13]) | (UInt32(bytes[14]) << 8) | (UInt32(bytes[15]) << 16) | (UInt32(bytes[16]) << 24)
                : 0
            return .success(DwgV17Document(
                versionCode: prefix,
                versionLabel: "AutoCAD DWG (\(prefix))",
                isAc1018OrNewer: verNum >= 1018,
                previewOffset: prevOff,
                inserts: [], dimensions: [], hatches: [], expandedSegments: []
            ))
        }
        let text = String(data: data, encoding: .utf8) ?? ""
        let lines = text.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n", omittingEmptySubsequences: false).map { $0.trimmingCharacters(in: .whitespaces) }
        var inserts: [DwgInsertEntityV17] = []
        var dims: [DwgDimensionEntityV17] = []
        var hatches: [DwgHatchEntityV17] = []
        var segs: [DwgSegmentV17] = []

        var i = 0
        while i + 1 < lines.count {
            if lines[i] == "0" {
                let kind = lines[i + 1].uppercased()
                i += 2
                var pairs: [(Int, String)] = []
                while i + 1 < lines.count && lines[i] != "0" {
                    if let c = Int(lines[i]) { pairs.append((c, lines[i + 1])) }
                    i += 2
                }
                func str(_ code: Int, _ def: String = "") -> String { pairs.first(where: { $0.0 == code })?.1 ?? def }
                func dbl(_ code: Int, _ def: Double = 0.0) -> Double { pairs.first(where: { $0.0 == code }).flatMap { Double($0.1) } ?? def }
                switch kind {
                case "LINE":
                    segs.append(DwgSegmentV17(x1: dbl(10), y1: dbl(20), x2: dbl(11), y2: dbl(21), layer: str(8, "0"), sourceKind: "LINE"))
                case "INSERT":
                    inserts.append(DwgInsertEntityV17(blockName: str(2, "BLOCK"), insertX: dbl(10), insertY: dbl(20), scaleX: dbl(41, 1), scaleY: dbl(42, 1), rotationDeg: dbl(50, 0), layer: str(8, "0")))
                case "DIMENSION":
                    dims.append(DwgDimensionEntityV17(x1: dbl(13, dbl(10)), y1: dbl(23, dbl(20)), x2: dbl(14, dbl(11)), y2: dbl(24, dbl(21)), overrideText: str(1), layer: str(8, "0")))
                case "HATCH":
                    let xs = pairs.filter { $0.0 == 10 }.compactMap { Double($0.1) }
                    let ys = pairs.filter { $0.0 == 20 }.compactMap { Double($0.1) }
                    hatches.append(DwgHatchEntityV17(patternName: str(2, "ANSI31"), angleDeg: dbl(52, 45), spacing: max(0.5, dbl(41, 4)), boundaryX: xs, boundaryY: ys, layer: str(8, "0")))
                default: break
                }
            } else { i += 1 }
        }

        for ins in inserts {
            let bSegs = blocks[ins.blockName] ?? [
                DwgSegmentV17(x1: -5, y1: -5, x2: 5, y2: -5, layer: ins.layer, sourceKind: "INSERT"),
                DwgSegmentV17(x1: 5, y1: -5, x2: 5, y2: 5, layer: ins.layer, sourceKind: "INSERT")
            ]
            let rad = ins.rotationDeg * .pi / 180.0
            let ca = cos(rad); let sa = sin(rad)
            for s in bSegs {
                let sx1 = s.x1 * ins.scaleX; let sy1 = s.y1 * ins.scaleY
                let sx2 = s.x2 * ins.scaleX; let sy2 = s.y2 * ins.scaleY
                segs.append(DwgSegmentV17(
                    x1: ins.insertX + sx1 * ca - sy1 * sa, y1: ins.insertY + sx1 * sa + sy1 * ca,
                    x2: ins.insertX + sx2 * ca - sy2 * sa, y2: ins.insertY + sx2 * sa + sy2 * ca,
                    layer: ins.layer, sourceKind: "INSERT:\(ins.blockName)"
                ))
            }
        }
        for d in dims { segs.append(DwgSegmentV17(x1: d.x1, y1: d.y1, x2: d.x2, y2: d.y2, layer: d.layer, sourceKind: "DIMENSION")) }
        for h in hatches {
            let n = min(h.boundaryX.count, h.boundaryY.count)
            guard n >= 3 else { continue }
            for idx in 0..<n {
                let nxt = (idx + 1) % n
                segs.append(DwgSegmentV17(x1: h.boundaryX[idx], y1: h.boundaryY[idx], x2: h.boundaryX[nxt], y2: h.boundaryY[nxt], layer: h.layer, sourceKind: "HATCH_BORDER"))
            }
            let rad = h.angleDeg * .pi / 180.0
            let ca = cos(rad); let sa = sin(rad)
            let rot = (0..<n).map { (h.boundaryX[$0] * ca + h.boundaryY[$0] * sa, -h.boundaryX[$0] * sa + h.boundaryY[$0] * ca) }
            let minY = rot.map(\.1).min() ?? 0; let maxY = rot.map(\.1).max() ?? 0
            var y = minY + h.spacing
            var guardCnt = 0
            while y < maxY && guardCnt < 256 {
                guardCnt += 1
                var xs: [Double] = []
                for idx in 0..<n {
                    let (x1, y1) = rot[idx]; let (x2, y2) = rot[(idx + 1) % n]
                    if (y1 <= y && y2 > y) || (y2 <= y && y1 > y) {
                        xs.append(x1 + (y - y1) / (y2 - y1) * (x2 - x1))
                    }
                }
                xs.sort()
                var k = 0
                while k + 1 < xs.count {
                    let xa = xs[k]; let xb = xs[k + 1]
                    segs.append(DwgSegmentV17(
                        x1: xa * ca - y * sa, y1: xa * sa + y * ca,
                        x2: xb * ca - y * sa, y2: xb * sa + y * ca,
                        layer: h.layer, sourceKind: "HATCH_FILL"
                    ))
                    k += 2
                }
                y += h.spacing
            }
        }
        return .success(DwgV17Document(versionCode: "AC1027", versionLabel: "DXF/DWG CAD", isAc1018OrNewer: true, previewOffset: 0, inserts: inserts, dimensions: dims, hatches: hatches, expandedSegments: segs))
    }

    // ------------------------------------------------------------------------
    // Compression & Binary Helpers
    // ------------------------------------------------------------------------

    private static func rawDeflateEncode(_ src: [UInt8]) -> [UInt8] {
        let cap = max(64, src.count + 64)
        var dst = [UInt8](repeating: 0, count: cap)
        let n = src.withUnsafeBytes { sPtr in
            dst.withUnsafeMutableBytes { dPtr in
                compression_encode_buffer(
                    dPtr.bindMemory(to: UInt8.self).baseAddress!, cap,
                    sPtr.bindMemory(to: UInt8.self).baseAddress!, src.count,
                    nil, COMPRESSION_ZLIB
                )
            }
        }
        return n > 0 ? Array(dst.prefix(n)) : []
    }

    private static func rawDeflateDecode(_ src: [UInt8]) throws -> [UInt8] {
        var cap = max(1024, src.count * 8)
        for _ in 0..<5 {
            var dst = [UInt8](repeating: 0, count: cap)
            let n = src.withUnsafeBytes { sPtr in
                dst.withUnsafeMutableBytes { dPtr in
                    compression_decode_buffer(
                        dPtr.bindMemory(to: UInt8.self).baseAddress!, cap,
                        sPtr.bindMemory(to: UInt8.self).baseAddress!, src.count,
                        nil, COMPRESSION_ZLIB
                    )
                }
            }
            if n > 0 && n < cap { return Array(dst.prefix(n)) }
            cap *= 4
        }
        throw makeErr("解压缩失败")
    }

    private static func adler32(_ bytes: [UInt8]) -> UInt32 {
        var a: UInt32 = 1; var b: UInt32 = 0
        for x in bytes {
            a = (a + UInt32(x)) % 65521
            b = (b + a) % 65521
        }
        return (b << 16) | a
    }

    private static func zlibCompressRgbaScanlines(_ rgba: [UInt8], width: Int, height: Int) -> [UInt8] {
        let stride = width * 4
        var raw = [UInt8](repeating: 0, count: height * (stride + 1))
        for y in 0..<height {
            let dstRow = y * (stride + 1)
            raw[dstRow] = 0
            for x in 0..<stride { raw[dstRow + 1 + x] = rgba[y * stride + x] }
        }
        let deflated = rawDeflateEncode(raw)
        var zlib: [UInt8] = [0x78, 0x9C]
        zlib.append(contentsOf: deflated)
        appendBE32(&zlib, adler32(raw))
        return zlib
    }

    private static func zlibDecompressRgbaScanlines(_ zlib: [UInt8], width: Int, height: Int) throws -> [UInt8] {
        guard zlib.count > 6 else { throw makeErr("PNG 压缩流过短") }
        let raw = try rawDeflateDecode(Array(zlib[2..<(zlib.count - 4)]))
        let stride = width * 4
        var rgba = [UInt8](repeating: 0, count: width * height * 4)
        var inPos = 0
        for y in 0..<height {
            guard inPos < raw.count else { break }
            let filter = raw[inPos]; inPos += 1
            let rowStart = y * stride
            for x in 0..<stride {
                let cur = inPos < raw.count ? Int(raw[inPos]) : 0; inPos += 1
                let a = x >= 4 ? Int(rgba[rowStart + x - 4]) : 0
                let b = y > 0 ? Int(rgba[rowStart - stride + x]) : 0
                let c = (y > 0 && x >= 4) ? Int(rgba[rowStart - stride + x - 4]) : 0
                let recon: Int
                switch filter {
                case 1: recon = (cur + a) & 0xFF
                case 2: recon = (cur + b) & 0xFF
                case 3: recon = (cur + ((a + b) >> 1)) & 0xFF
                case 4:
                    let p = a + b - c
                    let pa = abs(p - a); let pb = abs(p - b); let pc = abs(p - c)
                    let pr = (pa <= pb && pa <= pc) ? a : (pb <= pc ? b : c)
                    recon = (cur + pr) & 0xFF
                default: recon = cur
                }
                rgba[rowStart + x] = UInt8(recon)
            }
        }
        return rgba
    }

    private static func appendPngChunk(_ out: inout [UInt8], type: String, data: [UInt8]) {
        let tb = [UInt8](type.utf8)
        appendBE32(&out, UInt32(data.count))
        out.append(contentsOf: tb)
        out.append(contentsOf: data)
        appendBE32(&out, crc32(tb + data))
    }

    private static func indexOfSubarray(_ haystack: [UInt8], _ needle: [UInt8]) -> Int? {
        guard !needle.isEmpty, haystack.count >= needle.count else { return nil }
        for i in 0...(haystack.count - needle.count) {
            if Array(haystack[i..<(i + needle.count)]) == needle { return i }
        }
        return nil
    }

    private static func appendLE16(_ out: inout [UInt8], _ v: UInt16) {
        out.append(UInt8(v & 0xFF)); out.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendLE32(_ out: inout [UInt8], _ v: UInt32) {
        out.append(UInt8(v & 0xFF)); out.append(UInt8((v >> 8) & 0xFF))
        out.append(UInt8((v >> 16) & 0xFF)); out.append(UInt8((v >> 24) & 0xFF))
    }

    private static func appendLE64(_ out: inout [UInt8], _ v: UInt64) {
        appendLE32(&out, UInt32(v & 0xFFFF_FFFF))
        appendLE32(&out, UInt32((v >> 32) & 0xFFFF_FFFF))
    }

    private static func appendBE16(_ out: inout [UInt8], _ v: UInt16) {
        out.append(UInt8((v >> 8) & 0xFF)); out.append(UInt8(v & 0xFF))
    }

    private static func appendBE32(_ out: inout [UInt8], _ v: UInt32) {
        out.append(UInt8((v >> 24) & 0xFF)); out.append(UInt8((v >> 16) & 0xFF))
        out.append(UInt8((v >> 8) & 0xFF)); out.append(UInt8(v & 0xFF))
    }

    private static func readBE16(_ b: [UInt8], _ off: Int) -> UInt16 {
        (UInt16(b[off]) << 8) | UInt16(b[off + 1])
    }

    private static func readBE32(_ b: [UInt8], _ off: Int) -> UInt32 {
        (UInt32(b[off]) << 24) | (UInt32(b[off + 1]) << 16) | (UInt32(b[off + 2]) << 8) | UInt32(b[off + 3])
    }

    private static func makeErr(_ msg: String) -> NSError {
        NSError(domain: "PinShotPhotoUltimateV17", code: 1, userInfo: [NSLocalizedDescriptionKey: msg])
    }
}
