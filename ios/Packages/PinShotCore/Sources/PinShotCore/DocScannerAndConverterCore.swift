import Foundation

// MARK: - Core Data Models

public struct NormPoint: Codable, Equatable, Sendable {
    public var x: Double
    public var y: Double

    public init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }
}

public struct ScanQuad: Codable, Equatable, Sendable {
    public var tl: NormPoint
    public var tr: NormPoint
    public var br: NormPoint
    public var bl: NormPoint

    public init(tl: NormPoint, tr: NormPoint, br: NormPoint, bl: NormPoint) {
        self.tl = tl
        self.tr = tr
        self.br = br
        self.bl = bl
    }

    public static let full = ScanQuad(
        tl: NormPoint(x: 0.0, y: 0.0),
        tr: NormPoint(x: 1.0, y: 0.0),
        br: NormPoint(x: 1.0, y: 1.0),
        bl: NormPoint(x: 0.0, y: 1.0)
    )
}

public enum ScanEnhanceFilter: String, CaseIterable, Codable, Sendable {
    case original
    case autoMagic
    case documentWhiten
    case bwCrisp
    case grayscalePrint
    case removeHandwriting
    case eraseHandwriting
    case eraseBlueRedInk
    case bookCurveClean
    case invoiceRedKeep

    public var label: String {
        switch self {
        case .original: return "原图"
        case .autoMagic: return "增亮锐化"
        case .documentWhiten: return "去阴影增白"
        case .bwCrisp: return "高清黑白"
        case .grayscalePrint: return "省墨灰度"
        case .removeHandwriting: return "去彩笔笔迹"
        case .eraseHandwriting: return "试卷去手写"
        case .eraseBlueRedInk: return "去蓝红笔迹"
        case .bookCurveClean: return "去底纹防眩"
        case .invoiceRedKeep: return "红章发票"
        }
    }
}

public enum IdCardTemplate: String, CaseIterable, Codable, Sendable {
    case idCardA4
    case passportA4
    case driverLicenseA4
    case bankCardA4
    case businessLicenseA4

    public var label: String {
        switch self {
        case .idCardA4: return "身份证双面 A4"
        case .passportA4: return "护照内页 A4"
        case .driverLicenseA4: return "驾驶证正副页 A4"
        case .bankCardA4: return "银行卡双面 A4"
        case .businessLicenseA4: return "营业执照 A4"
        }
    }

    public var ratioW: Double {
        switch self {
        case .idCardA4: return 85.6
        case .passportA4: return 125.0
        case .driverLicenseA4: return 88.0
        case .bankCardA4: return 85.6
        case .businessLicenseA4: return 297.0
        }
    }

    public var ratioH: Double {
        switch self {
        case .idCardA4: return 54.0
        case .passportA4: return 88.0
        case .driverLicenseA4: return 60.0
        case .bankCardA4: return 54.0
        case .businessLicenseA4: return 210.0
        }
    }
}

public struct OcrLineBox: Codable, Equatable, Sendable {
    public var text: String
    public var left: Double
    public var top: Double
    public var right: Double
    public var bottom: Double

    public init(text: String, left: Double, top: Double, right: Double, bottom: Double) {
        self.text = text
        self.left = left
        self.top = top
        self.right = right
        self.bottom = bottom
    }
}

public struct TableMergedSpan: Codable, Equatable, Sendable {
    public var startRow: Int
    public var startCol: Int
    public var rowSpan: Int
    public var colSpan: Int

    public init(startRow: Int, startCol: Int, rowSpan: Int, colSpan: Int) {
        self.startRow = max(0, startRow)
        self.startCol = max(0, startCol)
        self.rowSpan = max(1, rowSpan)
        self.colSpan = max(1, colSpan)
    }
}

public struct RecognizedTable: Codable, Equatable, Sendable {
    public var rows: [[String]]
    public var columnCount: Int
    public var mergedSpans: [TableMergedSpan]

    private enum CodingKeys: String, CodingKey {
        case rows, columnCount, mergedSpans
    }

    public init(rows: [[String]], columnCount: Int, mergedSpans: [TableMergedSpan] = []) {
        self.rows = rows
        self.columnCount = columnCount
        self.mergedSpans = mergedSpans
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.rows = try c.decode([[String]].self, forKey: .rows)
        self.columnCount = try c.decode(Int.self, forKey: .columnCount)
        self.mergedSpans = try c.decodeIfPresent([TableMergedSpan].self, forKey: .mergedSpans) ?? []
    }
}

public enum RecognizedFormulaKind: String, Codable, CaseIterable, Sendable {
    case math
    case chemistry

    public var label: String {
        switch self {
        case .math: return "数学公式"
        case .chemistry: return "化学方程式"
        }
    }
}

public struct RecognizedFormula: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var kind: RecognizedFormulaKind
    public var rawExpression: String
    public var latex: String
    public var mathML: String
    public var omml: String

    public init(
        id: String = UUID().uuidString,
        kind: RecognizedFormulaKind,
        rawExpression: String,
        latex: String,
        mathML: String,
        omml: String
    ) {
        self.id = id
        self.kind = kind
        self.rawExpression = rawExpression
        self.latex = latex
        self.mathML = mathML
        self.omml = omml
    }
}

public struct StructuredDocField: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var label: String
    public var value: String
    public var category: String

    public init(id: String = UUID().uuidString, label: String, value: String, category: String) {
        self.id = id
        self.label = label
        self.value = value
        self.category = category
    }
}

public struct OcrStructuredResult: Codable, Equatable, Sendable {
    public var rawText: String
    public var formattedText: String
    public var lines: [OcrLineBox]
    public var table: RecognizedTable?
    public var extractedFields: [StructuredDocField]
    public var charCount: Int
    public var formulas: [RecognizedFormula]
    public var isTwoColumnLayout: Bool

    private enum CodingKeys: String, CodingKey {
        case rawText, formattedText, lines, table, extractedFields, charCount, formulas, isTwoColumnLayout
    }

    public init(
        rawText: String,
        formattedText: String,
        lines: [OcrLineBox],
        table: RecognizedTable?,
        extractedFields: [StructuredDocField],
        charCount: Int,
        formulas: [RecognizedFormula] = [],
        isTwoColumnLayout: Bool = false
    ) {
        self.rawText = rawText
        self.formattedText = formattedText
        self.lines = lines
        self.table = table
        self.extractedFields = extractedFields
        self.charCount = charCount
        self.formulas = formulas
        self.isTwoColumnLayout = isTwoColumnLayout
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.rawText = try c.decode(String.self, forKey: .rawText)
        self.formattedText = try c.decode(String.self, forKey: .formattedText)
        self.lines = try c.decode([OcrLineBox].self, forKey: .lines)
        self.table = try c.decodeIfPresent(RecognizedTable.self, forKey: .table)
        self.extractedFields = try c.decode([StructuredDocField].self, forKey: .extractedFields)
        self.charCount = try c.decode(Int.self, forKey: .charCount)
        self.formulas = try c.decodeIfPresent([RecognizedFormula].self, forKey: .formulas) ?? []
        self.isTwoColumnLayout = try c.decodeIfPresent(Bool.self, forKey: .isTwoColumnLayout) ?? false
    }
}

public struct ScannedPageItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var originalPath: String
    public var processedPath: String
    public var quad: ScanQuad
    public var filter: ScanEnhanceFilter
    public var rotationDeg: Int
    public var ocrText: String

    public init(
        id: String,
        originalPath: String,
        processedPath: String,
        quad: ScanQuad = .full,
        filter: ScanEnhanceFilter = .documentWhiten,
        rotationDeg: Int = 0,
        ocrText: String = ""
    ) {
        self.id = id
        self.originalPath = originalPath
        self.processedPath = processedPath
        self.quad = quad
        self.filter = filter
        self.rotationDeg = rotationDeg
        self.ocrText = ocrText
    }
}

public struct ScannedDocumentRecord: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var title: String
    public var folderName: String
    public var pages: [ScannedPageItem]
    public var createdAtMs: Int64
    public var updatedAtMs: Int64
    public var watermarkText: String

    public init(
        id: String,
        title: String,
        folderName: String = "默认文档",
        pages: [ScannedPageItem],
        createdAtMs: Int64,
        updatedAtMs: Int64,
        watermarkText: String = ""
    ) {
        self.id = id
        self.title = title
        self.folderName = folderName
        self.pages = pages
        self.createdAtMs = createdAtMs
        self.updatedAtMs = updatedAtMs
        self.watermarkText = watermarkText
    }
}

public struct ConvertedFileRecord: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var title: String
    public var format: String
    public var filePath: String
    public var sizeBytes: Int64
    public var createdAtMs: Int64
    public var sourceTag: String

    public init(
        id: String,
        title: String,
        format: String,
        filePath: String,
        sizeBytes: Int64,
        createdAtMs: Int64,
        sourceTag: String = "扫描转换"
    ) {
        self.id = id
        self.title = title
        self.format = format
        self.filePath = filePath
        self.sizeBytes = sizeBytes
        self.createdAtMs = createdAtMs
        self.sourceTag = sourceTag
    }
}

public enum PptxLayoutMode: String, CaseIterable, Codable, Sendable {
    case editableOverlay = "editable_overlay"
    case editableTextOnly = "editable_text_only"
    case imageOnly = "image_only"

    public var label: String {
        switch self {
        case .editableOverlay: return "图文双层可编辑"
        case .editableTextOnly: return "纯文字可编辑"
        case .imageOnly: return "原图高清版"
        }
    }

    public var subtitle: String {
        switch self {
        case .editableOverlay: return "保留原页背景并在原位叠加可编辑文本框"
        case .editableTextOnly: return "白底纯原生文本框排版，便于二次编辑"
        case .imageOnly: return "整页高清图片展示，严格保持原始版面"
        }
    }
}

public struct CloudDriveDocItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var sourceId: String
    public var name: String
    public var remotePath: String
    public var isDirectory: Bool
    public var sizeBytes: Int64
    public var modifiedMs: Int64
    public var mimeType: String
    public var ext: String
    public var remoteFileId: String
    public var fsId: Int64

    private enum CodingKeys: String, CodingKey {
        case id, sourceId, name, remotePath, isDirectory, sizeBytes, modifiedMs, mimeType, ext, remoteFileId, fsId
    }

    public init(
        id: String,
        sourceId: String,
        name: String,
        remotePath: String,
        isDirectory: Bool,
        sizeBytes: Int64,
        modifiedMs: Int64,
        mimeType: String,
        ext: String,
        remoteFileId: String = "",
        fsId: Int64 = 0
    ) {
        self.id = id
        self.sourceId = sourceId
        self.name = name
        self.remotePath = remotePath
        self.isDirectory = isDirectory
        self.sizeBytes = sizeBytes
        self.modifiedMs = modifiedMs
        self.mimeType = mimeType
        self.ext = ext
        self.remoteFileId = remoteFileId
        self.fsId = fsId
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.id = try c.decode(String.self, forKey: .id)
        self.sourceId = try c.decode(String.self, forKey: .sourceId)
        self.name = try c.decode(String.self, forKey: .name)
        self.remotePath = try c.decode(String.self, forKey: .remotePath)
        self.isDirectory = try c.decode(Bool.self, forKey: .isDirectory)
        self.sizeBytes = try c.decode(Int64.self, forKey: .sizeBytes)
        self.modifiedMs = try c.decode(Int64.self, forKey: .modifiedMs)
        self.mimeType = try c.decode(String.self, forKey: .mimeType)
        self.ext = try c.decode(String.self, forKey: .ext)
        self.remoteFileId = try c.decodeIfPresent(String.self, forKey: .remoteFileId) ?? ""
        self.fsId = try c.decodeIfPresent(Int64.self, forKey: .fsId) ?? 0
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(sourceId, forKey: .sourceId)
        try c.encode(name, forKey: .name)
        try c.encode(remotePath, forKey: .remotePath)
        try c.encode(isDirectory, forKey: .isDirectory)
        try c.encode(sizeBytes, forKey: .sizeBytes)
        try c.encode(modifiedMs, forKey: .modifiedMs)
        try c.encode(mimeType, forKey: .mimeType)
        try c.encode(ext, forKey: .ext)
        try c.encode(remoteFileId, forKey: .remoteFileId)
        try c.encode(fsId, forKey: .fsId)
    }
}

public enum CloudDocFilter: String, CaseIterable, Codable, Sendable {
    case all
    case pdf
    case word
    case excel
    case image
    case other

    public var label: String {
        switch self {
        case .all: return "全部"
        case .pdf: return "PDF"
        case .word: return "Word"
        case .excel: return "Excel"
        case .image: return "图片"
        case .other: return "其他"
        }
    }
}

// MARK: - Document Scanner & Converter Pure Algorithms

public enum DocScannerAlgorithms {

    // MARK: 1. Document Boundary Auto-Detection

    public static func detectDocumentQuadRgba(rgba: Data, width: Int, height: Int) -> ScanQuad {
        guard width >= 16, height >= 16, rgba.count >= width * height * 4 else {
            return .full
        }

        // Downsample into a fast working grid (max edge 160 px)
        let maxWork = 160
        let scale = min(1.0, Double(maxWork) / Double(max(width, height)))
        let dw = max(16, Int((Double(width) * scale).rounded()))
        let dh = max(16, Int((Double(height) * scale).rounded()))
        let total = dw * dh

        var smallR = [Double](repeating: 0, count: total)
        var smallG = [Double](repeating: 0, count: total)
        var smallB = [Double](repeating: 0, count: total)

        rgba.withUnsafeBytes { raw in
            guard let base = raw.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for y in 0..<dh {
                let sy = min(height - 1, (y * height) / dh)
                let rowOff = sy * width
                for x in 0..<dw {
                    let sx = min(width - 1, (x * width) / dw)
                    let off = (rowOff + sx) * 4
                    let idx = y * dw + x
                    smallR[idx] = Double(base[off])
                    smallG[idx] = Double(base[off + 1])
                    smallB[idx] = Double(base[off + 2])
                }
            }
        }

        // Sample outer 2-pixel border ring to estimate desk/background median color
        var bR: [Double] = []
        var bG: [Double] = []
        var bB: [Double] = []
        bR.reserveCapacity((dw + dh) * 4)
        bG.reserveCapacity((dw + dh) * 4)
        bB.reserveCapacity((dw + dh) * 4)

        for y in 0..<dh {
            for x in 0..<dw {
                if x < 2 || x >= dw - 2 || y < 2 || y >= dh - 2 {
                    let idx = y * dw + x
                    bR.append(smallR[idx])
                    bG.append(smallG[idx])
                    bB.append(smallB[idx])
                }
            }
        }
        guard !bR.isEmpty else { return .full }
        bR.sort(); bG.sort(); bB.sort()
        let mid = bR.count / 2
        let bgR = bR[mid]
        let bgG = bG[mid]
        let bgB = bB[mid]

        var dist = [Double](repeating: 0, count: total)
        for i in 0..<total {
            dist[i] = abs(smallR[i] - bgR) + abs(smallG[i] - bgG) + abs(smallB[i] - bgB)
        }

        let sortedDist = dist.sorted()
        let p95 = sortedDist[min(total - 1, Int(Double(total) * 0.95))]
        // Uniform or already tightly cropped image
        if p95 < 42.0 {
            return .full
        }

        let thresh = max(36.0, min(140.0, p95 * 0.34))

        // Border-seeded BFS flood fill to separate background connected to frame edge
        var isBg = [Bool](repeating: false, count: total)
        var queue = [Int](repeating: 0, count: total)
        var qHead = 0
        var qTail = 0

        @inline(__always)
        func tryMarkBg(_ idx: Int) {
            if !isBg[idx] && dist[idx] <= thresh {
                isBg[idx] = true
                queue[qTail] = idx
                qTail += 1
            }
        }

        for x in 0..<dw {
            tryMarkBg(x)
            tryMarkBg((dh - 1) * dw + x)
        }
        for y in 1..<(dh - 1) {
            tryMarkBg(y * dw)
            tryMarkBg(y * dw + dw - 1)
        }

        while qHead < qTail {
            let cur = queue[qHead]
            qHead += 1
            let cx = cur % dw
            let cy = cur / dw
            if cx > 0 { tryMarkBg(cur - 1) }
            if cx + 1 < dw { tryMarkBg(cur + 1) }
            if cy > 0 { tryMarkBg(cur - dw) }
            if cy + 1 < dh { tryMarkBg(cur + dw) }
        }

        // Find the largest foreground connected component
        var visited = [Bool](repeating: false, count: total)
        var bestComp: [Int] = []
        var compQueue = [Int](repeating: 0, count: total)

        for i in 0..<total where !isBg[i] && !visited[i] {
            var ch = 0
            var ct = 0
            visited[i] = true
            compQueue[ct] = i
            ct += 1
            while ch < ct {
                let cur = compQueue[ch]
                ch += 1
                let cx = cur % dw
                let cy = cur / dw
                if cx > 0 && !isBg[cur - 1] && !visited[cur - 1] {
                    visited[cur - 1] = true; compQueue[ct] = cur - 1; ct += 1
                }
                if cx + 1 < dw && !isBg[cur + 1] && !visited[cur + 1] {
                    visited[cur + 1] = true; compQueue[ct] = cur + 1; ct += 1
                }
                if cy > 0 && !isBg[cur - dw] && !visited[cur - dw] {
                    visited[cur - dw] = true; compQueue[ct] = cur - dw; ct += 1
                }
                if cy + 1 < dh && !isBg[cur + dw] && !visited[cur + dw] {
                    visited[cur + dw] = true; compQueue[ct] = cur + dw; ct += 1
                }
            }
            if ct > bestComp.count {
                bestComp = Array(compQueue[0..<ct])
            }
        }

        let areaRatio = Double(bestComp.count) / Double(total)
        guard areaRatio >= 0.08 && areaRatio <= 0.99 else {
            return .full
        }

        // Collect boundary points of largest component & compute convex hull
        var inBest = [Bool](repeating: false, count: total)
        for idx in bestComp { inBest[idx] = true }

        var boundary: [(Double, Double)] = []
        boundary.reserveCapacity(min(bestComp.count, (dw + dh) * 4))
        for idx in bestComp {
            let x = idx % dw
            let y = idx / dw
            let isEdge = x == 0 || y == 0 || x == dw - 1 || y == dh - 1
                || !inBest[idx - 1] || !inBest[idx + 1] || !inBest[idx - dw] || !inBest[idx + dw]
            if isEdge {
                boundary.append((Double(x), Double(y)))
            }
        }
        guard boundary.count >= 4 else { return .full }

        let hull = convexHull(points: boundary)
        guard hull.count >= 4 else { return .full }

        // Extract 4 extremal corners from convex hull
        var tlPt = hull[0]
        var trPt = hull[0]
        var brPt = hull[0]
        var blPt = hull[0]
        var minSum = Double.greatestFiniteMagnitude
        var maxSum = -Double.greatestFiniteMagnitude
        var maxDiff = -Double.greatestFiniteMagnitude
        var minDiff = Double.greatestFiniteMagnitude

        for p in hull {
            let s = p.0 + p.1
            let d = p.0 - p.1
            if s < minSum { minSum = s; tlPt = p }
            if s > maxSum { maxSum = s; brPt = p }
            if d > maxDiff { maxDiff = d; trPt = p }
            if d < minDiff { minDiff = d; blPt = p }
        }

        let invW = 1.0 / Double(max(1, dw - 1))
        let invH = 1.0 / Double(max(1, dh - 1))
        let quad = ScanQuad(
            tl: NormPoint(x: clamp01(tlPt.0 * invW), y: clamp01(tlPt.1 * invH)),
            tr: NormPoint(x: clamp01(trPt.0 * invW), y: clamp01(trPt.1 * invH)),
            br: NormPoint(x: clamp01(brPt.0 * invW), y: clamp01(brPt.1 * invH)),
            bl: NormPoint(x: clamp01(blPt.0 * invW), y: clamp01(blPt.1 * invH))
        )

        let quadArea = quadSignedArea(quad)
        guard quadArea >= 0.08, isConvexQuad(quad) else {
            return .full
        }
        return quad
    }

    // MARK: 2. 3x3 Homography Solver & Perspective Warp

    public static func solveHomography3x3(src: [(Double, Double)], dst: [(Double, Double)]) -> [Double]? {
        guard src.count == 4, dst.count == 4 else { return nil }
        var a = Array(repeating: Array(repeating: 0.0, count: 9), count: 8)
        for i in 0..<4 {
            let x = src[i].0
            let y = src[i].1
            let u = dst[i].0
            let v = dst[i].1
            let r0 = i * 2
            let r1 = r0 + 1
            a[r0] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u]
            a[r1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v]
        }

        // Gaussian elimination with partial pivoting
        for col in 0..<8 {
            var pivotRow = col
            var maxVal = abs(a[col][col])
            for row in (col + 1)..<8 {
                let v = abs(a[row][col])
                if v > maxVal {
                    maxVal = v
                    pivotRow = row
                }
            }
            if !maxVal.isFinite || maxVal < 1e-12 {
                return nil
            }
            if pivotRow != col {
                a.swapAt(col, pivotRow)
            }
            let pivot = a[col][col]
            for j in col..<9 {
                a[col][j] /= pivot
            }
            for row in 0..<8 where row != col {
                let factor = a[row][col]
                if abs(factor) > 1e-15 {
                    for j in col..<9 {
                        a[row][j] -= factor * a[col][j]
                    }
                }
            }
        }

        var h = [Double](repeating: 0.0, count: 9)
        for i in 0..<8 {
            guard a[i][8].isFinite else { return nil }
            h[i] = a[i][8]
        }
        h[8] = 1.0
        return h
    }

    public static func computeTargetDimensions(
        srcWidth: Int,
        srcHeight: Int,
        quad: ScanQuad,
        maxEdge: Int = 1800
    ) -> (width: Int, height: Int) {
        let safeW = max(16, srcWidth)
        let safeH = max(16, srcHeight)
        let safeMax = max(64, maxEdge)

        let tlX = quad.tl.x * Double(safeW); let tlY = quad.tl.y * Double(safeH)
        let trX = quad.tr.x * Double(safeW); let trY = quad.tr.y * Double(safeH)
        let brX = quad.br.x * Double(safeW); let brY = quad.br.y * Double(safeH)
        let blX = quad.bl.x * Double(safeW); let blY = quad.bl.y * Double(safeH)

        let topW = hypot(trX - tlX, trY - tlY)
        let botW = hypot(brX - blX, brY - blY)
        let leftH = hypot(blX - tlX, blY - tlY)
        let rightH = hypot(brX - trX, brY - trY)

        var estW = max(topW, botW)
        var estH = max(leftH, rightH)
        if !estW.isFinite || !estH.isFinite || estW < 16.0 || estH < 16.0 {
            estW = Double(safeW)
            estH = Double(safeH)
        }

        let longest = max(estW, estH)
        if longest > Double(safeMax) {
            let ratio = Double(safeMax) / longest
            estW *= ratio
            estH *= ratio
        }
        return (max(16, Int(estW.rounded())), max(16, Int(estH.rounded())))
    }

    public static func perspectiveWarpRgba(
        rgba: Data,
        width: Int,
        height: Int,
        quad: ScanQuad,
        outWidth: Int,
        outHeight: Int
    ) -> Data {
        guard width >= 2, height >= 2, outWidth >= 2, outHeight >= 2, rgba.count >= width * height * 4 else {
            return rgba
        }

        let srcPts: [(Double, Double)] = [
            (quad.tl.x * Double(width - 1), quad.tl.y * Double(height - 1)),
            (quad.tr.x * Double(width - 1), quad.tr.y * Double(height - 1)),
            (quad.br.x * Double(width - 1), quad.br.y * Double(height - 1)),
            (quad.bl.x * Double(width - 1), quad.bl.y * Double(height - 1))
        ]
        let dstPts: [(Double, Double)] = [
            (0.0, 0.0),
            (Double(outWidth - 1), 0.0),
            (Double(outWidth - 1), Double(outHeight - 1)),
            (0.0, Double(outHeight - 1))
        ]

        // Inverse homography: maps destination pixel (dx, dy) -> source pixel (sx, sy)
        guard let h = solveHomography3x3(src: dstPts, dst: srcPts) else {
            return bilinearResizeRgba(rgba: rgba, width: width, height: height, outWidth: outWidth, outHeight: outHeight)
        }

        let h0 = h[0], h1 = h[1], h2 = h[2]
        let h3 = h[3], h4 = h[4], h5 = h[5]
        let h6 = h[6], h7 = h[7], h8 = h[8]

        var out = [UInt8](repeating: 255, count: outWidth * outHeight * 4)
        let maxX = Double(width - 1)
        let maxY = Double(height - 1)

        rgba.withUnsafeBytes { raw in
            guard let src = raw.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for oy in 0..<outHeight {
                let dy = Double(oy)
                let yTerm0 = h1 * dy + h2
                let yTerm1 = h4 * dy + h5
                let yTerm2 = h7 * dy + h8
                let outRowOff = oy * outWidth * 4

                for ox in 0..<outWidth {
                    let dx = Double(ox)
                    let denom = h6 * dx + yTerm2
                    guard abs(denom) > 1e-10 else { continue }
                    let sxRaw = (h0 * dx + yTerm0) / denom
                    let syRaw = (h3 * dx + yTerm1) / denom
                    guard sxRaw.isFinite && syRaw.isFinite else { continue }
                    if sxRaw < -1.0 || sxRaw > maxX + 1.0 || syRaw < -1.0 || syRaw > maxY + 1.0 {
                        continue
                    }

                    let sx = max(0.0, min(maxX, sxRaw))
                    let sy = max(0.0, min(maxY, syRaw))
                    let x0 = Int(sx)
                    let y0 = Int(sy)
                    let x1 = min(width - 1, x0 + 1)
                    let y1 = min(height - 1, y0 + 1)
                    let fx = sx - Double(x0)
                    let fy = sy - Double(y0)
                    let w00 = (1.0 - fx) * (1.0 - fy)
                    let w10 = fx * (1.0 - fy)
                    let w01 = (1.0 - fx) * fy
                    let w11 = fx * fy

                    let o00 = (y0 * width + x0) * 4
                    let o10 = (y0 * width + x1) * 4
                    let o01 = (y1 * width + x0) * 4
                    let o11 = (y1 * width + x1) * 4
                    let dstOff = outRowOff + ox * 4

                    out[dstOff] = clampByte(Double(src[o00]) * w00 + Double(src[o10]) * w10 + Double(src[o01]) * w01 + Double(src[o11]) * w11)
                    out[dstOff + 1] = clampByte(Double(src[o00 + 1]) * w00 + Double(src[o10 + 1]) * w10 + Double(src[o01 + 1]) * w01 + Double(src[o11 + 1]) * w11)
                    out[dstOff + 2] = clampByte(Double(src[o00 + 2]) * w00 + Double(src[o10 + 2]) * w10 + Double(src[o01 + 2]) * w01 + Double(src[o11 + 2]) * w11)
                    out[dstOff + 3] = clampByte(Double(src[o00 + 3]) * w00 + Double(src[o10 + 3]) * w10 + Double(src[o01 + 3]) * w01 + Double(src[o11 + 3]) * w11)
                }
            }
        }
        return Data(out)
    }

    // MARK: 3. Eight Real Document Scan Enhance Filters

    public static func applyScanEnhanceFilterRgba(
        rgba: Data,
        width: Int,
        height: Int,
        filter: ScanEnhanceFilter
    ) -> Data {
        let total = width * height
        guard width >= 2, height >= 2, rgba.count >= total * 4 else { return rgba }
        if filter == .original { return rgba }

        let src = [UInt8](rgba)
        var out = [UInt8](repeating: 255, count: total * 4)

        switch filter {
        case .original:
            return rgba

        case .autoMagic:
            // Auto percentile levels stretch + slight saturation lift + 3x3 unsharp mask
            var hist = [Int](repeating: 0, count: 256)
            for i in 0..<total {
                let o = i * 4
                let l = min(255, (Int(src[o]) * 77 + Int(src[o + 1]) * 150 + Int(src[o + 2]) * 29) >> 8)
                hist[l] += 1
            }
            let lowTarget = max(1, total / 50)
            let highTarget = max(1, (total * 97) / 100)
            var acc = 0
            var lo = 0
            var hi = 255
            for v in 0..<256 {
                acc += hist[v]
                if acc >= lowTarget { lo = v; break }
            }
            acc = 0
            for v in 0..<256 {
                acc += hist[v]
                if acc >= highTarget { hi = v; break }
            }
            let span = Double(max(24, hi - lo))
            let loD = Double(lo)

            var balanced = [UInt8](repeating: 255, count: total * 4)
            for i in 0..<total {
                let o = i * 4
                let r = max(0.0, min(255.0, (Double(src[o]) - loD) * 255.0 / span))
                let g = max(0.0, min(255.0, (Double(src[o + 1]) - loD) * 255.0 / span))
                let b = max(0.0, min(255.0, (Double(src[o + 2]) - loD) * 255.0 / span))
                let avg = (r + g + b) / 3.0
                let sat = 1.14
                balanced[o] = clampByte(avg + (r - avg) * sat + 6.0)
                balanced[o + 1] = clampByte(avg + (g - avg) * sat + 6.0)
                balanced[o + 2] = clampByte(avg + (b - avg) * sat + 6.0)
                balanced[o + 3] = src[o + 3]
            }
            // 3x3 unsharp mask
            let amount = 0.55
            for y in 0..<height {
                let ym = max(0, y - 1)
                let yp = min(height - 1, y + 1)
                for x in 0..<width {
                    let xm = max(0, x - 1)
                    let xp = min(width - 1, x + 1)
                    let o = (y * width + x) * 4
                    let oU = (ym * width + x) * 4
                    let oD = (yp * width + x) * 4
                    let oL = (y * width + xm) * 4
                    let oR = (y * width + xp) * 4
                    for c in 0..<3 {
                        let center = Double(balanced[o + c])
                        let blur = (Double(balanced[oU + c]) + Double(balanced[oD + c]) + Double(balanced[oL + c]) + Double(balanced[oR + c])) * 0.25
                        out[o + c] = clampByte(center + (center - blur) * amount)
                    }
                    out[o + 3] = balanced[o + 3]
                }
            }

        case .documentWhiten:
            // Local paper illumination map division -> shadow removal + clean white paper
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 14)
            for y in 0..<height {
                for x in 0..<width {
                    let o = (y * width + x) * 4
                    let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                    var nr = Double(src[o]) / max(28.0, bgR)
                    var ng = Double(src[o + 1]) / max(28.0, bgG)
                    var nb = Double(src[o + 2]) / max(28.0, bgB)
                    // Stretch light paper cleanly to pure white while deepening ink strokes
                    nr = contrastPaperCurve(nr, whitePoint: 0.88, gamma: 1.25)
                    ng = contrastPaperCurve(ng, whitePoint: 0.88, gamma: 1.25)
                    nb = contrastPaperCurve(nb, whitePoint: 0.88, gamma: 1.25)
                    out[o] = clampByte(nr * 255.0)
                    out[o + 1] = clampByte(ng * 255.0)
                    out[o + 2] = clampByte(nb * 255.0)
                    out[o + 3] = src[o + 3]
                }
            }

        case .bwCrisp:
            // Adaptive local background binarization for ultra-sharp black & white text
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 16)
            for y in 0..<height {
                for x in 0..<width {
                    let o = (y * width + x) * 4
                    let luma = Double(src[o]) * 0.299 + Double(src[o + 1]) * 0.587 + Double(src[o + 2]) * 0.114
                    let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                    let bgL = max(30.0, bgR * 0.299 + bgG * 0.587 + bgB * 0.114)
                    let ratio = luma / bgL
                    let v: UInt8
                    if ratio <= 0.74 {
                        v = 0
                    } else if ratio >= 0.84 {
                        v = 255
                    } else {
                        v = clampByte(((ratio - 0.74) / 0.10) * 255.0)
                    }
                    out[o] = v
                    out[o + 1] = v
                    out[o + 2] = v
                    out[o + 3] = src[o + 3]
                }
            }

        case .grayscalePrint:
            // Toner-saving grayscale: pure white background + high-contrast charcoal text
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 14)
            for y in 0..<height {
                for x in 0..<width {
                    let o = (y * width + x) * 4
                    let luma = Double(src[o]) * 0.299 + Double(src[o + 1]) * 0.587 + Double(src[o + 2]) * 0.114
                    let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                    let bgL = max(30.0, bgR * 0.299 + bgG * 0.587 + bgB * 0.114)
                    let ratio = luma / bgL
                    let mapped: Double
                    if ratio >= 0.84 {
                        mapped = 255.0
                    } else {
                        mapped = pow(max(0.0, ratio / 0.84), 1.35) * 245.0
                    }
                    let v = clampByte(mapped)
                    out[o] = v
                    out[o + 1] = v
                    out[o + 2] = v
                    out[o + 3] = src[o + 3]
                }
            }

        case .removeHandwriting:
            // Remove blue/red/green/colored pen handwriting while preserving crisp black printed text
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 14)
            for y in 0..<height {
                for x in 0..<width {
                    let o = (y * width + x) * 4
                    let r = Double(src[o])
                    let g = Double(src[o + 1])
                    let b = Double(src[o + 2])
                    let maxC = max(r, g, b)
                    let minC = min(r, g, b)
                    let chroma = maxC - minC
                    let sat = maxC > 1.0 ? (chroma / maxC) : 0.0

                    let isBlueInk = (b - r) > 18.0 && (b >= g - 8.0) && chroma > 20.0
                    let isRedInk = (r - g) > 22.0 && (r - b) > 22.0 && chroma > 24.0
                    let isColoredInk = chroma > 26.0 && sat > 0.17

                    if isBlueInk || isRedInk || isColoredInk {
                        out[o] = 255
                        out[o + 1] = 255
                        out[o + 2] = 255
                        out[o + 3] = src[o + 3]
                    } else {
                        let luma = r * 0.299 + g * 0.587 + b * 0.114
                        let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                        let bgL = max(32.0, bgR * 0.299 + bgG * 0.587 + bgB * 0.114)
                        let ratio = luma / bgL
                        let clean: Double
                        if ratio >= 0.82 {
                            clean = 255.0
                        } else if ratio <= 0.45 {
                            clean = ratio * 120.0
                        } else {
                            clean = pow((ratio - 0.45) / 0.37, 1.4) * 255.0
                        }
                        let v = clampByte(clean)
                        out[o] = v
                        out[o + 1] = v
                        out[o + 2] = v
                        out[o + 3] = src[o + 3]
                    }
                }
            }

        case .eraseBlueRedInk:
            // Detect chromatic blue/cyan/red/purple handwritten ink (chroma > 28) + 1px halo cleanup,
            // replacing colored ink cleanly with paper white while keeping neutral black print sharp
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 14)
            let inkMask = buildChromaticInkMask(src: src, width: width, height: height)
            for y in 0..<height {
                for x in 0..<width {
                    let idx = y * width + x
                    let o = idx * 4
                    if inkMask[idx] {
                        out[o] = 255
                        out[o + 1] = 255
                        out[o + 2] = 255
                        out[o + 3] = src[o + 3]
                    } else {
                        let r = Double(src[o])
                        let g = Double(src[o + 1])
                        let b = Double(src[o + 2])
                        let luma = r * 0.299 + g * 0.587 + b * 0.114
                        let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                        let bgL = max(32.0, bgR * 0.299 + bgG * 0.587 + bgB * 0.114)
                        let ratio = luma / bgL
                        let clean: Double
                        if ratio >= 0.82 {
                            clean = 255.0
                        } else if ratio <= 0.45 {
                            clean = ratio * 90.0
                        } else {
                            let t = max(0.0, min(1.0, (ratio - 0.45) / 0.37))
                            clean = 40.0 + pow(t, 1.35) * 215.0
                        }
                        let v = clampByte(clean)
                        out[o] = v
                        out[o + 1] = v
                        out[o + 2] = v
                        out[o + 3] = src[o + 3]
                    }
                }
            }

        case .eraseHandwriting:
            // Full exam handwriting eraser: erases BOTH chromatic pen strokes AND lower-density
            // gray pencil marks via adaptive local background lifting while keeping black print crisp
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 14)
            let inkMask = buildChromaticInkMask(src: src, width: width, height: height)
            for y in 0..<height {
                for x in 0..<width {
                    let idx = y * width + x
                    let o = idx * 4
                    if inkMask[idx] {
                        out[o] = 255
                        out[o + 1] = 255
                        out[o + 2] = 255
                        out[o + 3] = src[o + 3]
                    } else {
                        let r = Double(src[o])
                        let g = Double(src[o + 1])
                        let b = Double(src[o + 2])
                        let luma = r * 0.299 + g * 0.587 + b * 0.114
                        let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                        let bgL = max(32.0, bgR * 0.299 + bgG * 0.587 + bgB * 0.114)
                        let ratio = luma / bgL
                        let clean: Double
                        if ratio >= 0.58 {
                            clean = 255.0
                        } else if ratio <= 0.42 {
                            clean = (ratio / 0.42) * 32.0
                        } else {
                            let t = max(0.0, min(1.0, (ratio - 0.42) / 0.16))
                            clean = 32.0 + t * t * 223.0
                        }
                        let v = clampByte(clean)
                        out[o] = v
                        out[o + 1] = v
                        out[o + 2] = v
                        out[o + 3] = src[o + 3]
                    }
                }
            }

        case .bookCurveClean:
            // Fine-grid spine-shadow equalization + faint pattern/glare suppression
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 22)
            for y in 0..<height {
                for x in 0..<width {
                    let o = (y * width + x) * 4
                    let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                    let nr = Double(src[o]) / max(24.0, bgR)
                    let ng = Double(src[o + 1]) / max(24.0, bgG)
                    let nb = Double(src[o + 2]) / max(24.0, bgB)
                    let avg = (nr + ng + nb) / 3.0
                    if avg >= 0.79 {
                        out[o] = 255
                        out[o + 1] = 255
                        out[o + 2] = 255
                    } else {
                        // Desaturate paper glare tint slightly while keeping text razor sharp
                        let cr = contrastPaperCurve(nr, whitePoint: 0.79, gamma: 1.45)
                        let cg = contrastPaperCurve(ng, whitePoint: 0.79, gamma: 1.45)
                        let cb = contrastPaperCurve(nb, whitePoint: 0.79, gamma: 1.45)
                        let cl = cr * 0.299 + cg * 0.587 + cb * 0.114
                        out[o] = clampByte((cr * 0.6 + cl * 0.4) * 255.0)
                        out[o + 1] = clampByte((cg * 0.6 + cl * 0.4) * 255.0)
                        out[o + 2] = clampByte((cb * 0.6 + cl * 0.4) * 255.0)
                    }
                    out[o + 3] = src[o + 3]
                }
            }

        case .invoiceRedKeep:
            // Preserve & enhance crimson official stamps/seals while whitening paper & sharpening dark text
            let bg = buildLocalPaperIllumination(src: src, width: width, height: height, gridDivisor: 14)
            for y in 0..<height {
                for x in 0..<width {
                    let o = (y * width + x) * 4
                    let r = Double(src[o])
                    let g = Double(src[o + 1])
                    let b = Double(src[o + 2])
                    let maxGB = max(g, b)
                    let redLead = r - maxGB
                    let sat = r > 1.0 ? ((r - min(g, b)) / r) : 0.0

                    if r >= 95.0 && redLead >= 28.0 && sat >= 0.22 {
                        // Vivid red official stamp preservation
                        out[o] = clampByte(min(255.0, r * 1.12 + 12.0))
                        out[o + 1] = clampByte(g * 0.78)
                        out[o + 2] = clampByte(b * 0.78)
                        out[o + 3] = src[o + 3]
                    } else {
                        let luma = r * 0.299 + g * 0.587 + b * 0.114
                        let (bgR, bgG, bgB) = bg.sample(x: x, y: y)
                        let bgL = max(30.0, bgR * 0.299 + bgG * 0.587 + bgB * 0.114)
                        let ratio = luma / bgL
                        let clean: Double
                        if ratio >= 0.83 {
                            clean = 255.0
                        } else {
                            clean = pow(max(0.0, ratio / 0.83), 1.45) * 245.0
                        }
                        let v = clampByte(clean)
                        out[o] = v
                        out[o + 1] = v
                        out[o + 2] = v
                        out[o + 3] = src[o + 3]
                    }
                }
            }
        }

        return Data(out)
    }

    // MARK: 4. OCR Paragraph Reconstruction & Cleaning

    public static func reconstructParagraphs(lines: [OcrLineBox]) -> String {
        let valid = lines.filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        guard !valid.isEmpty else { return "" }

        // Group horizontally aligned boxes into visual rows
        let rows = groupIntoVisualRows(valid)
        struct MergedLine {
            let text: String
            let left: Double
            let top: Double
            let right: Double
            let bottom: Double
            var height: Double { max(0.001, bottom - top) }
        }

        let merged: [MergedLine] = rows.map { row -> MergedLine in
            let sorted = row.sorted { $0.left < $1.left }
            var lineText = ""
            var prevBox: OcrLineBox? = nil
            for box in sorted {
                let piece = box.text.trimmingCharacters(in: .whitespacesAndNewlines)
                if piece.isEmpty { continue }
                if let prev = prevBox, let lastCh = lineText.last, let firstCh = piece.first {
                    let h = max(0.001, ((prev.bottom - prev.top) + (box.bottom - box.top)) * 0.5)
                    let gap = box.left - prev.right
                    if !(isCjkChar(lastCh) && isCjkChar(firstCh) && gap < h * 0.65) {
                        lineText.append(" ")
                    }
                }
                lineText.append(piece)
                prevBox = box
            }
            let minL = sorted.map(\.left).min() ?? 0.0
            let minT = sorted.map(\.top).min() ?? 0.0
            let maxR = sorted.map(\.right).max() ?? 1.0
            let maxB = sorted.map(\.bottom).max() ?? 0.02
            return MergedLine(text: lineText, left: minL, top: minT, right: maxR, bottom: maxB)
        }
        guard !merged.isEmpty else { return "" }
        if merged.count == 1 { return merged[0].text }

        let heights = merged.map(\.height).sorted()
        let medianH = heights[heights.count / 2]
        var gaps: [Double] = []
        for i in 1..<merged.count {
            let g = merged[i].top - merged[i - 1].bottom
            if g >= 0 { gaps.append(g) }
        }
        gaps.sort()
        let medianGap = gaps.isEmpty ? (medianH * 0.35) : gaps[gaps.count / 2]
        let minLeft = merged.map(\.left).min() ?? 0.0
        let maxRight = merged.map(\.right).max() ?? 1.0
        let pageW = max(0.05, maxRight - minLeft)

        var paragraphs: [String] = [merged[0].text]
        for i in 1..<merged.count {
            let prev = merged[i - 1]
            let curr = merged[i]
            let vGap = curr.top - prev.bottom
            let largeGap = vGap > max(medianH * 0.65, medianGap * 1.55)
            let prevLast = prev.text.last
            let endsSentence = prevLast.map { "。！？.!?：:；;".contains($0) } ?? false
            let shortPrevLine = prev.right < (maxRight - pageW * 0.14)
            let currIndented = (curr.left - minLeft) > max(medianH * 1.15, pageW * 0.04)
            let prevIndented = (prev.left - minLeft) > max(medianH * 1.15, pageW * 0.04)
            let startsList = looksLikeListOrHeading(curr.text)

            let startNewParagraph = largeGap
                || (endsSentence && shortPrevLine)
                || (currIndented && !prevIndented)
                || startsList

            if startNewParagraph {
                paragraphs.append(curr.text)
            } else {
                var lastPara = paragraphs[paragraphs.count - 1]
                if let lCh = lastPara.last, let fCh = curr.text.first {
                    if lCh == "-" && lastPara.count >= 2 && fCh.isASCII && fCh.isLowercase {
                        lastPara.removeLast()
                    } else if !(isCjkChar(lCh) && isCjkChar(fCh)) {
                        lastPara.append(" ")
                    }
                }
                lastPara.append(curr.text)
                paragraphs[paragraphs.count - 1] = lastPara
            }
        }
        return paragraphs.joined(separator: "\n")
    }

    public static func cleanAndFormatOcrText(
        _ raw: String,
        addCjkSpacing: Bool = true,
        normalizePunctuation: Bool = true,
        removeBlankLines: Bool = true
    ) -> String {
        let unified = raw
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
        var rawLines = unified.components(separatedBy: "\n").map { line -> String in
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            return collapseHorizontalSpaces(trimmed)
        }
        if removeBlankLines {
            rawLines = rawLines.filter { !$0.isEmpty }
        }

        let processedLines = rawLines.map { line -> String in
            var s = line
            if normalizePunctuation {
                s = normalizeCjkPunctuation(s)
            }
            if addCjkSpacing {
                s = insertCjkAsciiSpacing(s)
            }
            return s.trimmingCharacters(in: .whitespaces)
        }

        return processedLines.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    // MARK: 5. 2D Table Reconstruction & Structured Field Extraction

    public static func reconstructTableFromBoxes(lines: [OcrLineBox]) -> RecognizedTable? {
        let valid = lines.filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        guard valid.count >= 4 else { return nil }

        let groupedRows = groupIntoVisualRows(valid)
        guard groupedRows.count >= 2 else { return nil }
        let multiCellRowCount = groupedRows.filter { $0.count >= 2 }.count
        guard multiCellRowCount >= 2 else { return nil }

        let allLeft = valid.map(\.left).min() ?? 0.0
        let allRight = valid.map(\.right).max() ?? 1.0
        let totalSpan = max(0.05, allRight - allLeft)

        struct ColAnchor {
            var minLeft: Double
            var maxRight: Double
            var avgCx: Double
            var count: Int
        }

        // Seed column anchors starting from rows with the highest cell counts
        let seedOrder = groupedRows.sorted { $0.count > $1.count }
        var anchors: [ColAnchor] = []

        for row in seedOrder {
            let sortedRow = row.sorted { $0.left < $1.left }
            var used = Set<Int>()
            for box in sortedRow {
                // Skip wide merged header cells when seeding/updating narrow column anchors
                if !anchors.isEmpty {
                    let multiHit = anchors.filter { col in
                        let ov = min(box.right, col.maxRight) - max(box.left, col.minLeft)
                        return ov >= max(0.01, (col.maxRight - col.minLeft) * 0.35)
                            || (box.left <= col.avgCx && box.right >= col.avgCx)
                    }
                    if multiHit.count >= 2 {
                        continue
                    }
                }
                let cx = (box.left + box.right) * 0.5
                var bestIdx: Int? = nil
                var bestScore = Double.greatestFiniteMagnitude
                for (idx, col) in anchors.enumerated() where !used.contains(idx) {
                    let overlap = min(box.right, col.maxRight) - max(box.left, col.minLeft)
                    let centerDist = abs(cx - col.avgCx)
                    let colSpan = max(0.04 * totalSpan, col.maxRight - col.minLeft)
                    if overlap > 0.0 || centerDist <= max(colSpan * 0.65, totalSpan * 0.055) {
                        let score = overlap > 0.0 ? (centerDist * 0.5) : centerDist
                        if score < bestScore {
                            bestScore = score
                            bestIdx = idx
                        }
                    }
                }
                if let idx = bestIdx {
                    used.insert(idx)
                    let n = Double(anchors[idx].count)
                    anchors[idx].minLeft = min(anchors[idx].minLeft, box.left)
                    anchors[idx].maxRight = max(anchors[idx].maxRight, box.right)
                    anchors[idx].avgCx = (anchors[idx].avgCx * n + cx) / (n + 1.0)
                    anchors[idx].count += 1
                } else {
                    anchors.append(ColAnchor(minLeft: box.left, maxRight: box.right, avgCx: cx, count: 1))
                    used.insert(anchors.count - 1)
                }
            }
        }

        anchors.sort { a, b in
            if abs(a.minLeft - b.minLeft) > 0.005 * totalSpan {
                return a.minLeft < b.minLeft
            }
            return a.avgCx < b.avgCx
        }

        let colCount = anchors.count
        guard colCount >= 2 else { return nil }

        struct RawPlacedCell {
            let rowIdx: Int
            let startCol: Int
            let endCol: Int
            let box: OcrLineBox
        }

        let rowBands: [(top: Double, bottom: Double)] = groupedRows.map { r in
            let tops = r.map(\.top).sorted()
            let bots = r.map(\.bottom).sorted()
            let medTop = tops[tops.count / 2]
            let medBot = bots[bots.count / 2]
            return (medTop, max(medTop + 0.004, medBot))
        }

        var matrix: [[String]] = []
        var placedCells: [RawPlacedCell] = []
        for (rIdx, row) in groupedRows.enumerated() {
            let sortedRow = row.sorted { $0.left < $1.left }
            var cells = Array(repeating: "", count: colCount)
            var minColAllowed = 0
            for box in sortedRow {
                let text = box.text.trimmingCharacters(in: .whitespacesAndNewlines)
                if text.isEmpty { continue }

                var spanned: [Int] = []
                for c in minColAllowed..<colCount {
                    let col = anchors[c]
                    let colW = max(0.01, col.maxRight - col.minLeft)
                    let ov = min(box.right, col.maxRight) - max(box.left, col.minLeft)
                    if ov >= colW * 0.35 || (box.left <= col.avgCx && box.right >= col.avgCx) {
                        spanned.append(c)
                    }
                }

                if spanned.count >= 2, let firstC = spanned.first, let lastC = spanned.last, lastC > firstC {
                    if cells[firstC].isEmpty {
                        cells[firstC] = text
                    } else {
                        cells[firstC] += " " + text
                    }
                    placedCells.append(RawPlacedCell(rowIdx: rIdx, startCol: firstC, endCol: lastC, box: box))
                    minColAllowed = min(colCount - 1, lastC + 1)
                    continue
                }

                let cx = (box.left + box.right) * 0.5
                var bestCol = min(minColAllowed, colCount - 1)
                var bestScore = Double.greatestFiniteMagnitude
                for c in minColAllowed..<colCount {
                    let col = anchors[c]
                    let overlap = min(box.right, col.maxRight) - max(box.left, col.minLeft)
                    let dist = abs(cx - col.avgCx)
                    let score = overlap > 0.0 ? (dist * 0.35) : dist
                    if score < bestScore {
                        bestScore = score
                        bestCol = c
                    }
                }
                if cells[bestCol].isEmpty {
                    cells[bestCol] = text
                } else if bestCol + 1 < colCount && cells[bestCol + 1].isEmpty {
                    cells[bestCol + 1] = text
                    bestCol += 1
                } else {
                    cells[bestCol] += " " + text
                }
                placedCells.append(RawPlacedCell(rowIdx: rIdx, startCol: bestCol, endCol: bestCol, box: box))
                minColAllowed = min(colCount - 1, bestCol + 1)
            }
            matrix.append(cells)
        }

        // Remove completely empty columns unless covered by a horizontal span
        var spannedColsSet = Set<Int>()
        for pc in placedCells where pc.endCol > pc.startCol {
            for c in pc.startCol...pc.endCol { spannedColsSet.insert(c) }
        }
        var keepCols: [Int] = []
        for c in 0..<colCount {
            if spannedColsSet.contains(c) || matrix.contains(where: { !$0[c].isEmpty }) {
                keepCols.append(c)
            }
        }
        guard keepCols.count >= 2 else { return nil }
        var colRemap: [Int: Int] = [:]
        for (newIdx, oldIdx) in keepCols.enumerated() {
            colRemap[oldIdx] = newIdx
        }
        let cleaned = matrix.map { row -> [String] in
            keepCols.map { row[$0] }
        }

        // Reconstruct horizontal colSpan & vertical rowSpan merged regions
        var mergedSpans: [TableMergedSpan] = []
        var occupied = Array(repeating: Array(repeating: false, count: keepCols.count), count: cleaned.count)
        for pc in placedCells {
            guard let mappedStart = colRemap[pc.startCol] else { continue }
            var mappedEnd = mappedStart
            for oldC in pc.startCol...pc.endCol {
                if let mc = colRemap[oldC] {
                    mappedEnd = max(mappedEnd, mc)
                }
            }
            let cSpan = mappedEnd - mappedStart + 1
            var rSpan = 1
            let bandH = max(0.005, rowBands[pc.rowIdx].bottom - rowBands[pc.rowIdx].top)
            if pc.box.bottom - pc.box.top > bandH * 1.65 {
                var probeRow = pc.rowIdx + 1
                while probeRow < cleaned.count {
                    let nextBand = rowBands[probeRow]
                    let nextMid = (nextBand.top + nextBand.bottom) * 0.5
                    let colsEmpty = (mappedStart...mappedEnd).allSatisfy { cleaned[probeRow][$0].isEmpty }
                    if pc.box.bottom >= nextMid && colsEmpty {
                        rSpan += 1
                        probeRow += 1
                    } else {
                        break
                    }
                }
            }
            if cSpan > 1 || rSpan > 1 {
                var conflict = false
                for rr in pc.rowIdx..<(pc.rowIdx + rSpan) {
                    for cc in mappedStart..<(mappedStart + cSpan) {
                        if occupied[rr][cc] { conflict = true }
                    }
                }
                if !conflict {
                    for rr in pc.rowIdx..<(pc.rowIdx + rSpan) {
                        for cc in mappedStart..<(mappedStart + cSpan) {
                            occupied[rr][cc] = true
                        }
                    }
                    mergedSpans.append(TableMergedSpan(
                        startRow: pc.rowIdx,
                        startCol: mappedStart,
                        rowSpan: rSpan,
                        colSpan: cSpan
                    ))
                }
            }
        }
        return RecognizedTable(rows: cleaned, columnCount: keepCols.count, mergedSpans: mergedSpans)
    }

    public static func extractStructuredFields(text: String) -> [StructuredDocField] {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return [] }

        var results: [StructuredDocField] = []
        var seen = Set<String>()

        func appendField(label: String, value: String, category: String) {
            let cleanVal = value.trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "：:，,;；")))
            guard !cleanVal.isEmpty else { return }
            let key = "\(label)|\(cleanVal)"
            guard !seen.contains(key) else { return }
            seen.insert(key)
            results.append(StructuredDocField(
                id: "field_\(results.count + 1)_\(label)",
                label: label,
                value: cleanVal,
                category: category
            ))
        }

        func captureFirst(_ pattern: String, label: String, category: String, group: Int = 1, prefix: String = "") {
            guard let re = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else { return }
            let ns = trimmed as NSString
            let range = NSRange(location: 0, length: ns.length)
            for match in re.matches(in: trimmed, range: range) {
                guard match.numberOfRanges > group else { continue }
                let r = match.range(at: group)
                guard r.location != NSNotFound else { continue }
                let val = ns.substring(with: r).trimmingCharacters(in: .whitespacesAndNewlines)
                if !val.isEmpty {
                    appendField(label: label, value: prefix + val, category: category)
                }
            }
        }

        // Invoice & fiscal fields
        captureFirst(#"发票代码[：:\s]*([0-9]{10,12})"#, label: "发票代码", category: "发票")
        captureFirst(#"发票号码[：:\s]*([0-9]{8,20})"#, label: "发票号码", category: "发票")
        captureFirst(#"(?:开票日期|日期)[：:\s]*(\d{4}[-年/.]\d{1,2}[-月/.]\d{1,2}日?)"#, label: "开票日期", category: "发票")
        captureFirst(#"(?:纳税人识别号|统一社会信用代码|税号)[：:\s]*([0-9A-HJ-NPQRTUWXY]{15,20})"#, label: "纳税人识别号", category: "发票")
        captureFirst(#"购买方名称[：:\s]*([^\n\r]{2,45})"#, label: "购买方", category: "发票")
        captureFirst(#"销售方名称[：:\s]*([^\n\r]{2,45})"#, label: "销售方", category: "发票")
        captureFirst(#"(?:公司名称|单位名称)[：:\s]*([^\n\r]{2,45})"#, label: "单位名称", category: "发票")
        captureFirst(#"(?:价税合计(?:[（(]小写[）)])?|合计金额|总金额|实付金额)[：:\s]*([¥￥$]?\s*\d[\d,]*(?:\.\d{1,2})?)"#, label: "合计金额", category: "财务")

        // Fallback standalone currency amount if no labeled total was found
        if !results.contains(where: { $0.label == "合计金额" }) {
            captureFirst(#"([¥￥$]\s*\d[\d,]*(?:\.\d{1,2})?)"#, label: "金额", category: "财务")
        }

        // Identity & license fields
        captureFirst(#"(?:姓\s*名|持卡人|法定代表人)[：:\s]*([\u4e00-\u9fff·]{2,8}|[A-Za-z][A-Za-z .'-]{1,28})"#, label: "姓名", category: "证件")
        captureFirst(#"(?:住\s*址|地\s*址)[：:\s]*([^\n\r]{4,60})"#, label: "地址", category: "证件")

        // Validated 18-digit CN ID Card (GB 11643-1999)
        if let idRe = try? NSRegularExpression(pattern: #"(?<![0-9A-Za-z])([1-9]\d{16}[0-9Xx])(?![0-9A-Za-z])"#) {
            let ns = trimmed as NSString
            for m in idRe.matches(in: trimmed, range: NSRange(location: 0, length: ns.length)) {
                let candidate = ns.substring(with: m.range(at: 1)).uppercased()
                if PiiRedactionEngine.isValidCnIdCard(candidate) {
                    appendField(label: "身份证号", value: candidate, category: "证件")
                }
            }
        }

        // Validated Luhn bank card numbers (16-19 digits)
        if let cardRe = try? NSRegularExpression(pattern: #"(?<!\d)((?:\d[ -]?){15,18}\d)(?!\d)"#) {
            let ns = trimmed as NSString
            for m in cardRe.matches(in: trimmed, range: NSRange(location: 0, length: ns.length)) {
                let raw = ns.substring(with: m.range(at: 1))
                let digits = raw.filter { $0.isASCII && $0.isNumber }
                if PiiRedactionEngine.isValidLuhnCard(digits) {
                    appendField(label: "银行卡号", value: digits, category: "财务")
                }
            }
        }

        // Contact fields: phone, email, URL
        captureFirst(#"(?<!\d)(1[3-9]\d{9})(?!\d)"#, label: "手机号", category: "联系方式")
        captureFirst(#"([A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,})"#, label: "电子邮箱", category: "联系方式")
        captureFirst(#"(https?://[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=%]+)"#, label: "网址", category: "联系方式")

        return results
    }

    // MARK: 6. Table Serializers (CSV BOM & Markdown)

    public static func tableToCsvData(_ table: RecognizedTable) -> Data {
        var data = Data([0xEF, 0xBB, 0xBF]) // UTF-8 BOM for Excel compatibility
        guard !table.rows.isEmpty else { return data }
        let cols = max(table.columnCount, table.rows.map(\.count).max() ?? 0)
        let lines: [String] = table.rows.map { row -> String in
            let padded = row + Array(repeating: "", count: max(0, cols - row.count))
            return padded.map { cell -> String in
                let needsQuote = cell.contains(",") || cell.contains("\"") || cell.contains("\n") || cell.contains("\r")
                if needsQuote {
                    return "\"\(cell.replacingOccurrences(of: "\"", with: "\"\""))\""
                }
                return cell
            }.joined(separator: ",")
        }
        data.append(contentsOf: lines.joined(separator: "\r\n").utf8)
        return data
    }

    public static func tableToMarkdown(_ table: RecognizedTable) -> String {
        guard !table.rows.isEmpty else { return "" }
        let cols = max(1, max(table.columnCount, table.rows.map(\.count).max() ?? 1))
        func escapeCell(_ s: String) -> String {
            s.replacingOccurrences(of: "|", with: "\\|")
                .replacingOccurrences(of: "\r\n", with: "<br>")
                .replacingOccurrences(of: "\n", with: "<br>")
                .trimmingCharacters(in: .whitespaces)
        }
        func formatRow(_ row: [String]) -> String {
            let padded = row + Array(repeating: "", count: max(0, cols - row.count))
            return "| " + padded.map(escapeCell).joined(separator: " | ") + " |"
        }

        var lines: [String] = []
        lines.append(formatRow(table.rows[0]))
        lines.append("| " + Array(repeating: "---", count: cols).joined(separator: " | ") + " |")
        for row in table.rows.dropFirst() {
            lines.append(formatRow(row))
        }
        return lines.joined(separator: "\n")
    }

    // MARK: 7. PDF Page Range Parser & Cloud Document Utilities

    public static func parsePdfPageRange(_ spec: String, totalPages: Int) -> [Int] {
        guard totalPages > 0 else { return [] }
        let trimmed = spec.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            return Array(0..<totalPages)
        }

        let normalized = trimmed
            .replacingOccurrences(of: "，", with: ",")
            .replacingOccurrences(of: "；", with: ",")
            .replacingOccurrences(of: ";", with: ",")
            .replacingOccurrences(of: "、", with: ",")
            .replacingOccurrences(of: "～", with: "-")
            .replacingOccurrences(of: "~", with: "-")
            .replacingOccurrences(of: "—", with: "-")
            .replacingOccurrences(of: "–", with: "-")

        var result: [Int] = []
        var seen = Set<Int>()
        let tokens = normalized.split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }

        for token in tokens {
            if token.contains("-") {
                let parts = token.split(separator: "-", omittingEmptySubsequences: false).map { String($0).trimmingCharacters(in: .whitespaces) }
                guard parts.count == 2 else { continue }
                let startPage: Int
                let endPage: Int
                if parts[0].isEmpty, let e = Int(parts[1]) {
                    startPage = 1
                    endPage = e
                } else if parts[1].isEmpty, let s = Int(parts[0]) {
                    startPage = s
                    endPage = totalPages
                } else if let s = Int(parts[0]), let e = Int(parts[1]) {
                    startPage = s
                    endPage = e
                } else {
                    continue
                }
                let lo = max(1, min(startPage, endPage))
                let hi = min(totalPages, max(startPage, endPage))
                if lo <= hi {
                    for p in lo...hi {
                        let idx = p - 1
                        if seen.insert(idx).inserted {
                            result.append(idx)
                        }
                    }
                }
            } else if let p = Int(token), (1...totalPages).contains(p) {
                let idx = p - 1
                if seen.insert(idx).inserted {
                    result.append(idx)
                }
            }
        }
        return result
    }

    public static func filterCloudDocs(
        _ items: [CloudDriveDocItem],
        filter: CloudDocFilter,
        query: String
    ) -> [CloudDriveDocItem] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let wordExts: Set<String> = ["doc", "docx", "rtf", "txt", "md", "pages"]
        let excelExts: Set<String> = ["xls", "xlsx", "csv", "tsv", "numbers"]
        let imageExts: Set<String> = ["jpg", "jpeg", "png", "heic", "heif", "webp", "bmp", "gif", "tif", "tiff"]

        let filtered = items.filter { item -> Bool in
            let qOk = q.isEmpty
                || item.name.lowercased().contains(q)
                || item.ext.lowercased().contains(q)
                || item.remotePath.lowercased().contains(q)
            guard qOk else { return false }

            let ext = item.ext.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". "))
            switch filter {
            case .all:
                return true
            case .pdf:
                return !item.isDirectory && ext == "pdf"
            case .word:
                return !item.isDirectory && wordExts.contains(ext)
            case .excel:
                return !item.isDirectory && excelExts.contains(ext)
            case .image:
                return !item.isDirectory && imageExts.contains(ext)
            case .other:
                return !item.isDirectory
                    && ext != "pdf"
                    && !wordExts.contains(ext)
                    && !excelExts.contains(ext)
                    && !imageExts.contains(ext)
            }
        }

        return filtered.sorted { a, b in
            if a.isDirectory != b.isDirectory {
                return a.isDirectory && !b.isDirectory
            }
            return PhotoViewerAlgorithms.compareNaturalNames(a.name, b.name) == .orderedAscending
        }
    }

    public static func normalizeRemoteDir(_ path: String) -> String {
        let replaced = path
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: "\\", with: "/")
        var stack: [String] = []
        for rawSeg in replaced.split(separator: "/") {
            let seg = String(rawSeg).trimmingCharacters(in: .whitespaces)
            if seg.isEmpty || seg == "." { continue }
            if seg == ".." {
                if !stack.isEmpty { stack.removeLast() }
                continue
            }
            stack.append(seg)
        }
        return stack.isEmpty ? "/" : "/" + stack.joined(separator: "/")
    }

    public static func parentRemoteDir(_ path: String) -> String {
        let norm = normalizeRemoteDir(path)
        if norm == "/" { return "/" }
        var parts = norm.split(separator: "/").map(String.init)
        if !parts.isEmpty { parts.removeLast() }
        return parts.isEmpty ? "/" : "/" + parts.joined(separator: "/")
    }

    /// Parses a WebDAV PROPFIND XML response safely (blocks XXE & traversal) into CloudDriveDocItem list.
    public static func parseWebDavDocListXML(
        _ xml: String,
        sourceId: String,
        currentRemoteDir: String,
        basePathPrefix: String = ""
    ) -> [CloudDriveDocItem] {
        guard !xml.isEmpty, xml.utf8.count <= 8 * 1024 * 1024 else { return [] }
        let probe = xml.prefix(4096).uppercased()
        if probe.contains("<!DOCTYPE") || probe.contains("<!ENTITY") {
            return []
        }
        guard let data = xml.data(using: .utf8) else { return [] }

        let delegate = DocWebDavXmlDelegate()
        let parser = XMLParser(data: data)
        parser.shouldProcessNamespaces = true
        parser.shouldResolveExternalEntities = false
        parser.delegate = delegate
        guard parser.parse() else { return [] }

        var cleanCurrent = normalizeRemoteDir(currentRemoteDir)
        let cleanBase = basePathPrefix.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let basePrefix = cleanBase.isEmpty ? "" : "/\(cleanBase)"
        if !basePrefix.isEmpty {
            if cleanCurrent.lowercased() == basePrefix.lowercased() {
                cleanCurrent = "/"
            } else if cleanCurrent.lowercased().hasPrefix(basePrefix.lowercased() + "/") {
                cleanCurrent = normalizeRemoteDir(String(cleanCurrent.dropFirst(basePrefix.count)))
            }
        }
        let originRegex = try? NSRegularExpression(pattern: #"^https?://[^/]+"#, options: [.caseInsensitive])

        var out: [CloudDriveDocItem] = []
        for (idx, raw) in delegate.responses.enumerated() {
            let hrefTrimmed = raw.href.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !hrefTrimmed.isEmpty else { continue }
            let decoded = hrefTrimmed.removingPercentEncoding ?? hrefTrimmed
            if MediaSourceScraper.containsPathTraversal(decoded) { continue }

            let pathOnly: String
            if let re = originRegex {
                let r = NSRange(decoded.startIndex..<decoded.endIndex, in: decoded)
                pathOnly = re.stringByReplacingMatches(in: decoded, range: r, withTemplate: "")
            } else {
                pathOnly = decoded
            }
            var relPath = normalizeRemoteDir(pathOnly)
            if !basePrefix.isEmpty {
                if relPath.lowercased() == basePrefix.lowercased() {
                    relPath = "/"
                } else if relPath.lowercased().hasPrefix(basePrefix.lowercased() + "/") {
                    relPath = normalizeRemoteDir(String(relPath.dropFirst(basePrefix.count)))
                }
            }
            // Skip self-directory entry
            if relPath.lowercased() == cleanCurrent.lowercased() || relPath == "/" {
                continue
            }
            let name = (relPath as NSString).lastPathComponent
            guard !name.isEmpty, name != "/" else { continue }
            let isDir = raw.isCollection || hrefTrimmed.hasSuffix("/")
            let ext = isDir ? "" : (name as NSString).pathExtension.lowercased()
            let mime = raw.contentType.trimmingCharacters(in: .whitespacesAndNewlines)
            let resolvedMime = isDir ? "inode/directory" : (mime.isEmpty ? inferMimeType(forExt: ext) : mime)
            let modMs = parseWebDavDateMs(raw.lastModified)

            out.append(CloudDriveDocItem(
                id: "\(sourceId)_\(idx)_\(relPath.hashValue)",
                sourceId: sourceId,
                name: name,
                remotePath: relPath,
                isDirectory: isDir,
                sizeBytes: max(0, raw.contentLength),
                modifiedMs: modMs,
                mimeType: resolvedMime,
                ext: ext
            ))
        }
        return filterCloudDocs(out, filter: .all, query: "")
    }

    // MARK: Private Helpers

    @inline(__always)
    private static func clamp01(_ v: Double) -> Double {
        guard v.isFinite else { return 0.0 }
        return max(0.0, min(1.0, v))
    }

    @inline(__always)
    private static func clampByte(_ v: Double) -> UInt8 {
        guard v.isFinite else { return 0 }
        if v <= 0.0 { return 0 }
        if v >= 255.0 { return 255 }
        return UInt8(v.rounded())
    }

    @inline(__always)
    private static func contrastPaperCurve(_ ratio: Double, whitePoint: Double, gamma: Double) -> Double {
        if ratio >= whitePoint { return 1.0 }
        let norm = max(0.0, ratio / max(0.1, whitePoint))
        return pow(norm, gamma)
    }

    private static func buildChromaticInkMask(src: [UInt8], width: Int, height: Int) -> [Bool] {
        let total = width * height
        var core = [Bool](repeating: false, count: total)
        for i in 0..<total {
            let o = i * 4
            let r = Int(src[o])
            let g = Int(src[o + 1])
            let b = Int(src[o + 2])
            let maxC = max(r, max(g, b))
            let minC = min(r, min(g, b))
            let chroma = maxC - minC
            if chroma <= 22 { continue }
            let isBlueCyan = (b - r >= 18 && b >= g - 12) || (g - r >= 22 && b - r >= 18)
            let isRedMagenta = r - g >= 22 && r - b >= 20
            let isPurple = r - g >= 16 && b - g >= 16
            let isStrongColor = chroma > 28 && (chroma * 100 >= max(1, maxC) * 18)
            core[i] = isBlueCyan || isRedMagenta || isPurple || isStrongColor
        }
        var expanded = core
        for y in 0..<height {
            for x in 0..<width {
                let idx = y * width + x
                if core[idx] { continue }
                let o = idx * 4
                let r = Int(src[o])
                let g = Int(src[o + 1])
                let b = Int(src[o + 2])
                let chroma = max(r, max(g, b)) - min(r, min(g, b))
                let luma = (r * 77 + g * 150 + b * 29) >> 8
                if chroma >= 12 && luma > 68 {
                    var near = false
                    outer: for dy in -1...1 {
                        let ny = y + dy
                        if ny < 0 || ny >= height { continue }
                        for dx in -1...1 {
                            let nx = x + dx
                            if nx < 0 || nx >= width { continue }
                            if core[ny * width + nx] {
                                near = true
                                break outer
                            }
                        }
                    }
                    if near { expanded[idx] = true }
                }
            }
        }
        return expanded
    }

    private struct LocalIlluminationGrid {
        let cols: Int
        let rows: Int
        let width: Int
        let height: Int
        let r: [Double]
        let g: [Double]
        let b: [Double]

        func sample(x: Int, y: Int) -> (Double, Double, Double) {
            let fx = Double(x) * Double(cols - 1) / Double(max(1, width - 1))
            let fy = Double(y) * Double(rows - 1) / Double(max(1, height - 1))
            let c0 = max(0, min(cols - 1, Int(fx)))
            let r0 = max(0, min(rows - 1, Int(fy)))
            let c1 = min(cols - 1, c0 + 1)
            let r1 = min(rows - 1, r0 + 1)
            let tx = fx - Double(c0)
            let ty = fy - Double(r0)
            let w00 = (1.0 - tx) * (1.0 - ty)
            let w10 = tx * (1.0 - ty)
            let w01 = (1.0 - tx) * ty
            let w11 = tx * ty

            let i00 = r0 * cols + c0
            let i10 = r0 * cols + c1
            let i01 = r1 * cols + c0
            let i11 = r1 * cols + c1

            let rv = r[i00] * w00 + r[i10] * w10 + r[i01] * w01 + r[i11] * w11
            let gv = g[i00] * w00 + g[i10] * w10 + g[i01] * w01 + g[i11] * w11
            let bv = b[i00] * w00 + b[i10] * w10 + b[i01] * w01 + b[i11] * w11
            return (rv, gv, bv)
        }
    }

    /// Estimates local paper background RGB on a coarse tile grid using the 85th brightness percentile,
    /// anchored against global paper luminance so solid dark graphics or bold titles never turn hollow.
    private static func buildLocalPaperIllumination(
        src: [UInt8],
        width: Int,
        height: Int,
        gridDivisor: Int
    ) -> LocalIlluminationGrid {
        // Estimate global paper brightness (90th percentile across sampled pixels)
        let totalPx = width * height
        let globalStep = max(1, totalPx / 4096)
        var globalSamples: [(luma: Int, r: Double, g: Double, b: Double)] = []
        globalSamples.reserveCapacity(min(totalPx, 4200))
        var pIdx = 0
        while pIdx < totalPx {
            let o = pIdx * 4
            let r = Int(src[o]); let g = Int(src[o + 1]); let b = Int(src[o + 2])
            let l = (r * 77 + g * 150 + b * 29) >> 8
            globalSamples.append((l, Double(r), Double(g), Double(b)))
            pIdx += globalStep
        }
        var globalPaperR = 240.0
        var globalPaperG = 240.0
        var globalPaperB = 240.0
        var globalPaperL = 240.0
        if !globalSamples.isEmpty {
            globalSamples.sort { $0.luma < $1.luma }
            let gStart = min(globalSamples.count - 1, Int(Double(globalSamples.count) * 0.88))
            let gSlice = globalSamples[gStart..<globalSamples.count]
            let gCnt = Double(max(1, gSlice.count))
            var sr = 0.0; var sg = 0.0; var sb = 0.0
            for s in gSlice { sr += s.r; sg += s.g; sb += s.b }
            globalPaperR = max(64.0, sr / gCnt)
            globalPaperG = max(64.0, sg / gCnt)
            globalPaperB = max(64.0, sb / gCnt)
            globalPaperL = globalPaperR * 0.299 + globalPaperG * 0.587 + globalPaperB * 0.114
        }

        let cols = max(3, min(12, min(gridDivisor, max(3, width / 8))))
        let rows = max(3, min(12, Int((Double(cols) * Double(height) / Double(max(1, width))).rounded())))
        var gridR = [Double](repeating: globalPaperR, count: cols * rows)
        var gridG = [Double](repeating: globalPaperG, count: cols * rows)
        var gridB = [Double](repeating: globalPaperB, count: cols * rows)
        let minPaperLuma = globalPaperL * 0.52

        for gy in 0..<rows {
            let y0 = (gy * height) / rows
            let y1 = min(height, ((gy + 1) * height) / rows)
            let stepY = max(1, (y1 - y0) / 10)
            for gx in 0..<cols {
                let x0 = (gx * width) / cols
                let x1 = min(width, ((gx + 1) * width) / cols)
                let stepX = max(1, (x1 - x0) / 10)
                var samples: [(luma: Int, r: Double, g: Double, b: Double)] = []
                samples.reserveCapacity(120)
                var y = y0
                while y < y1 {
                    var x = x0
                    while x < x1 {
                        let o = (y * width + x) * 4
                        let r = Int(src[o]); let g = Int(src[o + 1]); let b = Int(src[o + 2])
                        let l = (r * 77 + g * 150 + b * 29) >> 8
                        samples.append((l, Double(r), Double(g), Double(b)))
                        x += stepX
                    }
                    y += stepY
                }
                if !samples.isEmpty {
                    samples.sort { $0.luma < $1.luma }
                    let pStart = min(samples.count - 1, Int(Double(samples.count) * 0.88))
                    let topSlice = samples[pStart..<samples.count]
                    let cnt = Double(max(1, topSlice.count))
                    var sr = 0.0; var sg = 0.0; var sb = 0.0
                    for s in topSlice { sr += s.r; sg += s.g; sb += s.b }
                    let tr = sr / cnt
                    let tg = sg / cnt
                    let tb = sb / cnt
                    let tl = tr * 0.299 + tg * 0.587 + tb * 0.114
                    let idx = gy * cols + gx
                    if tl >= minPaperLuma {
                        gridR[idx] = max(32.0, tr)
                        gridG[idx] = max(32.0, tg)
                        gridB[idx] = max(32.0, tb)
                    } else {
                        gridR[idx] = globalPaperR
                        gridG[idx] = globalPaperG
                        gridB[idx] = globalPaperB
                    }
                }
            }
        }

        // 1-pass 3x3 smooth across tiles to eliminate tile seams
        var smR = gridR; var smG = gridG; var smB = gridB
        for gy in 0..<rows {
            for gx in 0..<cols {
                var sr = 0.0; var sg = 0.0; var sb = 0.0; var cnt = 0.0
                for dy in -1...1 {
                    let ny = gy + dy
                    guard ny >= 0 && ny < rows else { continue }
                    for dx in -1...1 {
                        let nx = gx + dx
                        guard nx >= 0 && nx < cols else { continue }
                        let w = (dx == 0 && dy == 0) ? 4.0 : 1.0
                        let i = ny * cols + nx
                        sr += gridR[i] * w; sg += gridG[i] * w; sb += gridB[i] * w; cnt += w
                    }
                }
                let idx = gy * cols + gx
                smR[idx] = sr / cnt
                smG[idx] = sg / cnt
                smB[idx] = sb / cnt
            }
        }
        return LocalIlluminationGrid(cols: cols, rows: rows, width: width, height: height, r: smR, g: smG, b: smB)
    }

    private static func bilinearResizeRgba(
        rgba: Data,
        width: Int,
        height: Int,
        outWidth: Int,
        outHeight: Int
    ) -> Data {
        var out = [UInt8](repeating: 255, count: outWidth * outHeight * 4)
        rgba.withUnsafeBytes { raw in
            guard let src = raw.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for oy in 0..<outHeight {
                let sy = Double(oy) * Double(height - 1) / Double(max(1, outHeight - 1))
                let y0 = Int(sy); let y1 = min(height - 1, y0 + 1); let fy = sy - Double(y0)
                for ox in 0..<outWidth {
                    let sx = Double(ox) * Double(width - 1) / Double(max(1, outWidth - 1))
                    let x0 = Int(sx); let x1 = min(width - 1, x0 + 1); let fx = sx - Double(x0)
                    let o00 = (y0 * width + x0) * 4
                    let o10 = (y0 * width + x1) * 4
                    let o01 = (y1 * width + x0) * 4
                    let o11 = (y1 * width + x1) * 4
                    let dst = (oy * outWidth + ox) * 4
                    let w00 = (1.0 - fx) * (1.0 - fy)
                    let w10 = fx * (1.0 - fy)
                    let w01 = (1.0 - fx) * fy
                    let w11 = fx * fy
                    for c in 0..<4 {
                        out[dst + c] = clampByte(
                            Double(src[o00 + c]) * w00 + Double(src[o10 + c]) * w10 +
                            Double(src[o01 + c]) * w01 + Double(src[o11 + c]) * w11
                        )
                    }
                }
            }
        }
        return Data(out)
    }

    private static func convexHull(points: [(Double, Double)]) -> [(Double, Double)] {
        let sorted = points.sorted { a, b in
            a.0 == b.0 ? a.1 < b.1 : a.0 < b.0
        }
        guard sorted.count >= 3 else { return sorted }
        func cross(_ o: (Double, Double), _ a: (Double, Double), _ b: (Double, Double)) -> Double {
            (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
        }
        var lower: [(Double, Double)] = []
        for p in sorted {
            while lower.count >= 2 && cross(lower[lower.count - 2], lower[lower.count - 1], p) <= 0 {
                lower.removeLast()
            }
            lower.append(p)
        }
        var upper: [(Double, Double)] = []
        for p in sorted.reversed() {
            while upper.count >= 2 && cross(upper[upper.count - 2], upper[upper.count - 1], p) <= 0 {
                upper.removeLast()
            }
            upper.append(p)
        }
        lower.removeLast()
        upper.removeLast()
        return lower + upper
    }

    private static func quadSignedArea(_ q: ScanQuad) -> Double {
        let pts = [q.tl, q.tr, q.br, q.bl]
        var sum = 0.0
        for i in 0..<4 {
            let a = pts[i]
            let b = pts[(i + 1) % 4]
            sum += a.x * b.y - b.x * a.y
        }
        return abs(sum) * 0.5
    }

    private static func isConvexQuad(_ q: ScanQuad) -> Bool {
        let pts = [q.tl, q.tr, q.br, q.bl]
        var sign = 0.0
        for i in 0..<4 {
            let a = pts[i]
            let b = pts[(i + 1) % 4]
            let c = pts[(i + 2) % 4]
            let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
            if abs(cross) < 1e-6 { return false }
            if sign == 0.0 {
                sign = cross > 0 ? 1.0 : -1.0
            } else if (cross > 0 ? 1.0 : -1.0) != sign {
                return false
            }
        }
        return true
    }

    private static func groupIntoVisualRows(_ boxes: [OcrLineBox]) -> [[OcrLineBox]] {
        let sorted = boxes.sorted { a, b in
            let ay = (a.top + a.bottom) * 0.5
            let by = (b.top + b.bottom) * 0.5
            return abs(ay - by) < 1e-6 ? a.left < b.left : ay < by
        }
        var clusters: [(avgY: Double, avgH: Double, items: [OcrLineBox])] = []
        for box in sorted {
            let h = max(0.002, box.bottom - box.top)
            let cy = (box.top + box.bottom) * 0.5
            if let bestIdx = clusters.indices.min(by: { abs(cy - clusters[$0].avgY) < abs(cy - clusters[$1].avgY) }),
               abs(cy - clusters[bestIdx].avgY) <= max(0.006, min(clusters[bestIdx].avgH, h) * 0.58) {
                let n = Double(clusters[bestIdx].items.count)
                clusters[bestIdx].avgY = (clusters[bestIdx].avgY * n + cy) / (n + 1.0)
                clusters[bestIdx].avgH = (clusters[bestIdx].avgH * n + h) / (n + 1.0)
                clusters[bestIdx].items.append(box)
            } else {
                clusters.append((cy, h, [box]))
            }
        }
        return clusters
            .sorted { $0.avgY < $1.avgY }
            .map { $0.items.sorted { $0.left < $1.left } }
    }

    private static func isCjkChar(_ c: Character) -> Bool {
        guard let v = c.unicodeScalars.first?.value else { return false }
        return (0x4E00...0x9FFF).contains(v)
            || (0x3400...0x4DBF).contains(v)
            || (0x3000...0x303F).contains(v)
            || (0xFF00...0xFFEF).contains(v)
    }

    private static func isAsciiAlnum(_ c: Character) -> Bool {
        c.isASCII && (c.isLetter || c.isNumber)
    }

    private static func looksLikeListOrHeading(_ text: String) -> Bool {
        let t = text.trimmingCharacters(in: .whitespaces)
        guard !t.isEmpty else { return false }
        if t.hasPrefix("- ") || t.hasPrefix("•") || t.hasPrefix("·") || t.hasPrefix("#") { return true }
        if t.hasPrefix("（") || t.hasPrefix("(") || t.hasPrefix("第") {
            if let re = try? NSRegularExpression(pattern: #"^(?:[（(]\d{1,2}[）)]|第[一二三四五六七八九十百\d]+[章节条款项])"#) {
                if re.firstMatch(in: t, range: NSRange(t.startIndex..<t.endIndex, in: t)) != nil {
                    return true
                }
            }
        }
        if let re = try? NSRegularExpression(pattern: #"^(?:\d{1,2}[.、)）]|[一二三四五六七八九十]+[、.])"#) {
            if re.firstMatch(in: t, range: NSRange(t.startIndex..<t.endIndex, in: t)) != nil {
                return true
            }
        }
        return false
    }

    private static func collapseHorizontalSpaces(_ s: String) -> String {
        var out = ""
        out.reserveCapacity(s.count)
        var prevSpace = false
        for ch in s {
            if ch == " " {
                if !prevSpace { out.append(ch) }
                prevSpace = true
            } else {
                out.append(ch)
                prevSpace = false
            }
        }
        return out
    }

    private static func normalizeCjkPunctuation(_ s: String) -> String {
        let chars = Array(s)
        let n = chars.count
        guard n > 0 else { return s }
        var out = ""
        out.reserveCapacity(n)
        for i in 0..<n {
            let ch = chars[i]
            let prev: Character? = i > 0 ? chars[i - 1] : nil
            let next: Character? = i + 1 < n ? chars[i + 1] : nil
            let prevCjk = prev.map(isCjkChar) ?? false
            let nextCjk = next.map(isCjkChar) ?? false

            switch ch {
            case ",":
                let betweenDigits = (prev?.isNumber ?? false) && (next?.isNumber ?? false)
                out.append((!betweenDigits && (prevCjk || nextCjk)) ? "，" : ",")
            case "?":
                out.append(prevCjk ? "？" : "?")
            case "!":
                out.append(prevCjk ? "！" : "!")
            case ";":
                out.append(prevCjk ? "；" : ";")
            case ":":
                let isUrlOrTime = (next == "/") || ((prev?.isNumber ?? false) && (next?.isNumber ?? false))
                out.append((!isUrlOrTime && prevCjk) ? "：" : ":")
            case "(":
                out.append((prevCjk || nextCjk) ? "（" : "(")
            case ")":
                out.append((prevCjk || nextCjk) ? "）" : ")")
            default:
                out.append(ch)
            }
        }
        // Strip unwanted spaces right before CJK punctuation
        var cleaned = out
        for p in ["，", "。", "！", "？", "；", "：", "）"] {
            cleaned = cleaned.replacingOccurrences(of: " \(p)", with: p)
        }
        cleaned = cleaned.replacingOccurrences(of: "（ ", with: "（")
        return cleaned
    }

    private static func insertCjkAsciiSpacing(_ s: String) -> String {
        let chars = Array(s)
        guard chars.count >= 2 else { return s }
        var out = ""
        out.reserveCapacity(chars.count + 8)
        for i in 0..<chars.count {
            let ch = chars[i]
            if i > 0 {
                let prev = chars[i - 1]
                let prevHan = isHanChar(prev)
                let currHan = isHanChar(ch)
                if (prevHan && isAsciiAlnum(ch)) || (isAsciiAlnum(prev) && currHan) {
                    out.append(" ")
                }
            }
            out.append(ch)
        }
        return out
    }

    private static func isHanChar(_ c: Character) -> Bool {
        guard let v = c.unicodeScalars.first?.value else { return false }
        return (0x4E00...0x9FFF).contains(v) || (0x3400...0x4DBF).contains(v)
    }

    private static func inferMimeType(forExt ext: String) -> String {
        switch ext.lowercased() {
        case "pdf": return "application/pdf"
        case "docx": return "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        case "doc": return "application/msword"
        case "xlsx": return "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        case "xls": return "application/vnd.ms-excel"
        case "csv": return "text/csv"
        case "txt": return "text/plain"
        case "md": return "text/markdown"
        case "jpg", "jpeg": return "image/jpeg"
        case "png": return "image/png"
        case "heic": return "image/heic"
        case "webp": return "image/webp"
        default: return "application/octet-stream"
        }
    }

    private static func parseWebDavDateMs(_ raw: String) -> Int64 {
        let t = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty else { return 0 }
        let rfc = DateFormatter()
        rfc.locale = Locale(identifier: "en_US_POSIX")
        rfc.timeZone = TimeZone(secondsFromGMT: 0)
        for fmt in [
            "EEE, dd MMM yyyy HH:mm:ss zzz",
            "EEE, dd MMM yyyy HH:mm:ss 'GMT'",
            "yyyy-MM-dd'T'HH:mm:ssZ",
            "yyyy-MM-dd'T'HH:mm:ss.SSSZ"
        ] {
            rfc.dateFormat = fmt
            if let d = rfc.date(from: t) {
                return Int64(d.timeIntervalSince1970 * 1000.0)
            }
        }
        return 0
    }

    private final class DocWebDavXmlDelegate: NSObject, XMLParserDelegate {
        struct RawEntry {
            var href: String = ""
            var isCollection: Bool = false
            var contentLength: Int64 = 0
            var lastModified: String = ""
            var contentType: String = ""
        }

        var responses: [RawEntry] = []
        private var current: RawEntry?
        private var captureTag: String?
        private var buffer: String = ""

        private func localName(_ name: String) -> String {
            if let idx = name.lastIndex(of: ":") {
                return String(name[name.index(after: idx)...]).lowercased()
            }
            return name.lowercased()
        }

        func parser(
            _ parser: XMLParser,
            didStartElement elementName: String,
            namespaceURI: String?,
            qualifiedName qName: String?,
            attributes attributeDict: [String: String] = [:]
        ) {
            let tag = localName(elementName)
            if tag == "response" {
                current = RawEntry()
                captureTag = nil
                buffer = ""
            } else if current != nil {
                if tag == "collection" {
                    current?.isCollection = true
                } else if tag == "href" || tag == "getcontentlength" || tag == "getlastmodified" || tag == "getcontenttype" {
                    captureTag = tag
                    buffer = ""
                }
            }
        }

        func parser(_ parser: XMLParser, foundCharacters string: String) {
            if captureTag != nil {
                buffer.append(string)
            }
        }

        func parser(
            _ parser: XMLParser,
            didEndElement elementName: String,
            namespaceURI: String?,
            qualifiedName qName: String?
        ) {
            let tag = localName(elementName)
            if tag == captureTag {
                let val = buffer.trimmingCharacters(in: .whitespacesAndNewlines)
                switch tag {
                case "href":
                    if current?.href.isEmpty == true { current?.href = val }
                case "getcontentlength":
                    if let sz = Int64(val) { current?.contentLength = sz }
                case "getlastmodified":
                    if current?.lastModified.isEmpty == true { current?.lastModified = val }
                case "getcontenttype":
                    if current?.contentType.isEmpty == true { current?.contentType = val }
                default:
                    break
                }
                captureTag = nil
                buffer = ""
            } else if tag == "response", let finished = current {
                responses.append(finished)
                current = nil
                captureTag = nil
                buffer = ""
            }
        }
    }
}

// MARK: - Pure-Swift Stored ZIP Writer (CRC32 IEEE 802.3, Zero External Dependencies)

public enum MinimalZipWriter {
    private static let crcTable: [UInt32] = {
        var table = [UInt32](repeating: 0, count: 256)
        for i in 0..<256 {
            var c = UInt32(i)
            for _ in 0..<8 {
                if (c & 1) != 0 {
                    c = 0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >>= 1
                }
            }
            table[i] = c
        }
        return table
    }()

    public static func crc32(_ data: Data) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        data.withUnsafeBytes { raw in
            guard let ptr = raw.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for i in 0..<data.count {
                let idx = Int((crc ^ UInt32(ptr[i])) & 0xFF)
                crc = crcTable[idx] ^ (crc >> 8)
            }
        }
        return crc ^ 0xFFFF_FFFF
    }

    public static func buildArchive(entries: [(path: String, data: Data)]) -> Data {
        var body = Data()
        var centralDir = Data()
        let dosTime: UInt16 = 0x0000
        let dosDate: UInt16 = 0x5C21 // 2026-01-01
        let utf8Flag: UInt16 = 0x0800
        var writtenCount: UInt16 = 0

        for entry in entries {
            let cleanPath = entry.path
                .replacingOccurrences(of: "\\", with: "/")
                .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            guard !cleanPath.isEmpty else { continue }
            let nameData = Data(cleanPath.utf8)
            guard nameData.count <= Int(UInt16.max) else { continue }

            let localOffset = UInt32(clamping: body.count)
            let crc = crc32(entry.data)
            let size = UInt32(clamping: entry.data.count)
            let nameLen = UInt16(clamping: nameData.count)

            // Local File Header (0x04034b50)
            appendUInt32LE(0x0403_4B50, to: &body)
            appendUInt16LE(20, to: &body)          // version needed
            appendUInt16LE(utf8Flag, to: &body)    // UTF-8 filename flag
            appendUInt16LE(0, to: &body)           // stored (method 0)
            appendUInt16LE(dosTime, to: &body)
            appendUInt16LE(dosDate, to: &body)
            appendUInt32LE(crc, to: &body)
            appendUInt32LE(size, to: &body)        // compressed size
            appendUInt32LE(size, to: &body)        // uncompressed size
            appendUInt16LE(nameLen, to: &body)
            appendUInt16LE(0, to: &body)           // extra length
            body.append(nameData)
            body.append(entry.data)

            // Central Directory Header (0x02014b50)
            appendUInt32LE(0x0201_4B50, to: &centralDir)
            appendUInt16LE(20, to: &centralDir)    // version made by
            appendUInt16LE(20, to: &centralDir)    // version needed
            appendUInt16LE(utf8Flag, to: &centralDir)
            appendUInt16LE(0, to: &centralDir)     // stored (method 0)
            appendUInt16LE(dosTime, to: &centralDir)
            appendUInt16LE(dosDate, to: &centralDir)
            appendUInt32LE(crc, to: &centralDir)
            appendUInt32LE(size, to: &centralDir)
            appendUInt32LE(size, to: &centralDir)
            appendUInt16LE(nameLen, to: &centralDir)
            appendUInt16LE(0, to: &centralDir)     // extra length
            appendUInt16LE(0, to: &centralDir)     // comment length
            appendUInt16LE(0, to: &centralDir)     // disk number start
            appendUInt16LE(0, to: &centralDir)     // internal attributes
            appendUInt32LE(0, to: &centralDir)     // external attributes
            appendUInt32LE(localOffset, to: &centralDir)
            centralDir.append(nameData)

            writtenCount = writtenCount &+ 1
        }

        let cdOffset = UInt32(clamping: body.count)
        let cdSize = UInt32(clamping: centralDir.count)
        body.append(centralDir)

        // End of Central Directory Record (0x06054b50)
        appendUInt32LE(0x0605_4B50, to: &body)
        appendUInt16LE(0, to: &body)               // disk number
        appendUInt16LE(0, to: &body)               // start disk
        appendUInt16LE(writtenCount, to: &body)    // entries on disk
        appendUInt16LE(writtenCount, to: &body)    // total entries
        appendUInt32LE(cdSize, to: &body)
        appendUInt32LE(cdOffset, to: &body)
        appendUInt16LE(0, to: &body)               // comment length

        return body
    }

    private static func appendUInt16LE(_ v: UInt16, to data: inout Data) {
        data.append(UInt8(v & 0xFF))
        data.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendUInt32LE(_ v: UInt32, to data: inout Data) {
        data.append(UInt8(v & 0xFF))
        data.append(UInt8((v >> 8) & 0xFF))
        data.append(UInt8((v >> 16) & 0xFF))
        data.append(UInt8((v >> 24) & 0xFF))
    }
}

// MARK: - Office Open XML (.docx & .xlsx) Exporter

public enum OfficeOpenXmlExporter {

    public static func buildDocx(
        title: String,
        paragraphs: [String],
        tables: [RecognizedTable] = [],
        embeddedPageJpegs: [(data: Data, widthPx: Int, heightPx: Int)] = [],
        includeImages: Bool = true,
        formulas: [RecognizedFormula] = [],
        columnCount: Int = 1
    ) -> Data {
        var entries: [(path: String, data: Data)] = []

        let activeImages = includeImages
            ? embeddedPageJpegs.filter { !$0.data.isEmpty && $0.widthPx > 0 && $0.heightPx > 0 }
            : []
        let hasImages = !activeImages.isEmpty
        var contentTypes = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
        """
        if hasImages {
            contentTypes += "\n  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>"
            contentTypes += "\n  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>"
        }
        contentTypes += """

          <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
        </Types>
        """

        let rootRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
        </Relationships>
        """

        var docRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        """
        for idx in 0..<activeImages.count {
            let n = idx + 1
            docRels += "\n  <Relationship Id=\"rIdImg\(n)\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image\(n).jpg\"/>"
        }
        docRels += "\n</Relationships>"

        let fontDecl = "<w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"PingFang SC\"/>"
        var bodyXml = ""
        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        if !cleanTitle.isEmpty {
            bodyXml += """
            <w:p>
              <w:pPr><w:spacing w:after="240"/></w:pPr>
              <w:r>
                <w:rPr>\(fontDecl)<w:b/><w:color w:val="0F172A"/><w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr>
                <w:t xml:space="preserve">\(escapeXml(cleanTitle))</w:t>
              </w:r>
            </w:p>
            """
        }

        for para in paragraphs {
            let subLines = para.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
            for rawLine in subLines {
                let trimmed = rawLine.trimmingCharacters(in: .whitespaces)
                if trimmed.hasPrefix("### ") {
                    let heading = String(trimmed.dropFirst(4)).trimmingCharacters(in: .whitespaces)
                    bodyXml += """
                    <w:p>
                      <w:pPr><w:spacing w:before="160" w:after="80"/><w:keepNext/></w:pPr>
                      <w:r>
                        <w:rPr>\(fontDecl)<w:b/><w:color w:val="1E293B"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr>
                        <w:t xml:space="preserve">\(escapeXml(heading))</w:t>
                      </w:r>
                    </w:p>
                    """
                } else if trimmed.hasPrefix("## ") || (trimmed.hasPrefix("--- ") && trimmed.hasSuffix(" ---")) {
                    let heading = trimmed.hasPrefix("## ")
                        ? String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
                        : trimmed.trimmingCharacters(in: CharacterSet(charactersIn: "- "))
                    bodyXml += """
                    <w:p>
                      <w:pPr><w:spacing w:before="220" w:after="100"/><w:keepNext/></w:pPr>
                      <w:r>
                        <w:rPr>\(fontDecl)<w:b/><w:color w:val="1E3A8A"/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr>
                        <w:t xml:space="preserve">\(escapeXml(heading))</w:t>
                      </w:r>
                    </w:p>
                    """
                } else if trimmed.hasPrefix("# ") {
                    let heading = String(trimmed.dropFirst(2)).trimmingCharacters(in: .whitespaces)
                    bodyXml += """
                    <w:p>
                      <w:pPr><w:spacing w:before="240" w:after="120"/><w:keepNext/></w:pPr>
                      <w:r>
                        <w:rPr>\(fontDecl)<w:b/><w:color w:val="0F172A"/><w:sz w:val="30"/><w:szCs w:val="30"/></w:rPr>
                        <w:t xml:space="preserve">\(escapeXml(heading))</w:t>
                      </w:r>
                    </w:p>
                    """
                } else if trimmed.hasPrefix("$$") && trimmed.hasSuffix("$$") && trimmed.count > 4 {
                    let expr = String(trimmed.dropFirst(2).dropLast(2)).trimmingCharacters(in: .whitespaces)
                    let parsedFormula = MathChemFormulaRecognizer.recognizeFormula(from: expr)
                    bodyXml += "<w:p><w:pPr><w:spacing w:after=\"120\"/></w:pPr>\(parsedFormula.omml)</w:p>"
                } else {
                    bodyXml += """
                    <w:p>
                      <w:pPr><w:spacing w:after="120" w:line="300" w:lineRule="auto"/></w:pPr>
                      <w:r>
                        <w:rPr>\(fontDecl)<w:color w:val="0F172A"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr>
                        <w:t xml:space="preserve">\(escapeXml(rawLine))</w:t>
                      </w:r>
                    </w:p>
                    """
                }
            }
        }

        for formula in formulas where !formula.omml.isEmpty {
            bodyXml += "<w:p><w:pPr><w:spacing w:before=\"80\" w:after=\"120\"/></w:pPr>\(formula.omml)</w:p>"
        }

        for table in tables where !table.rows.isEmpty {
            let cols = max(1, max(table.columnCount, table.rows.map(\.count).max() ?? 1))
            let totalTableWidth = 9638
            let colW = max(900, totalTableWidth / cols)
            let validSpans = sanitizeTableMergedSpans(table.mergedSpans, rowCount: table.rows.count, colCount: cols)
            bodyXml += """
            <w:tbl>
              <w:tblPr>
                <w:tblW w:w="\(totalTableWidth)" w:type="dxa"/>
                <w:tblBorders>
                  <w:top w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
                  <w:left w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
                  <w:bottom w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
                  <w:right w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
                  <w:insideH w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>
                  <w:insideV w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>
                </w:tblBorders>
                <w:tblCellMar>
                  <w:top w:w="80" w:type="dxa"/>
                  <w:left w:w="120" w:type="dxa"/>
                  <w:bottom w:w="80" w:type="dxa"/>
                  <w:right w:w="120" w:type="dxa"/>
                </w:tblCellMar>
                <w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/>
              </w:tblPr>
              <w:tblGrid>
            """
            for _ in 0..<cols {
                bodyXml += "<w:gridCol w:w=\"\(colW)\"/>"
            }
            bodyXml += "</w:tblGrid>"
            for (rowIdx, row) in table.rows.enumerated() {
                let padded = row + Array(repeating: "", count: max(0, cols - row.count))
                let isHeader = rowIdx == 0
                let trPr = isHeader ? "<w:trPr><w:tblHeader/><w:cantSplit/></w:trPr>" : "<w:trPr><w:cantSplit/></w:trPr>"
                bodyXml += "<w:tr>\(trPr)"
                var colIdx = 0
                while colIdx < cols {
                    let shd: String
                    if isHeader {
                        shd = "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"E2E8F0\"/>"
                    } else if rowIdx % 2 == 0 {
                        shd = "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F8FAFC\"/>"
                    } else {
                        shd = ""
                    }
                    let bold = isHeader ? "<w:b/>" : ""
                    if let span = validSpans.first(where: {
                        rowIdx >= $0.startRow && rowIdx < ($0.startRow + $0.rowSpan)
                            && colIdx >= $0.startCol && colIdx < ($0.startCol + $0.colSpan)
                    }) {
                        if colIdx > span.startCol {
                            colIdx += 1
                            continue
                        }
                        let gridSpanXml = span.colSpan > 1 ? "<w:gridSpan w:val=\"\(span.colSpan)\"/>" : ""
                        let tcWidth = colW * span.colSpan
                        if rowIdx == span.startRow {
                            let vMergeXml = span.rowSpan > 1 ? "<w:vMerge w:val=\"restart\"/>" : ""
                            let cell = padded[colIdx]
                            bodyXml += """
                            <w:tc>
                              <w:tcPr><w:tcW w:w="\(tcWidth)" w:type="dxa"/>\(gridSpanXml)\(vMergeXml)\(shd)<w:vAlign w:val="center"/></w:tcPr>
                              <w:p><w:pPr><w:spacing w:before="40" w:after="40"/></w:pPr><w:r><w:rPr>\(fontDecl)\(bold)<w:color w:val="0F172A"/><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr><w:t xml:space="preserve">\(escapeXml(cell))</w:t></w:r></w:p>
                            </w:tc>
                            """
                        } else {
                            bodyXml += """
                            <w:tc>
                              <w:tcPr><w:tcW w:w="\(tcWidth)" w:type="dxa"/>\(gridSpanXml)<w:vMerge/>\(shd)<w:vAlign w:val="center"/></w:tcPr>
                              <w:p/>
                            </w:tc>
                            """
                        }
                        colIdx += span.colSpan
                    } else {
                        let cell = padded[colIdx]
                        bodyXml += """
                        <w:tc>
                          <w:tcPr><w:tcW w:w="\(colW)" w:type="dxa"/>\(shd)<w:vAlign w:val="center"/></w:tcPr>
                          <w:p><w:pPr><w:spacing w:before="40" w:after="40"/></w:pPr><w:r><w:rPr>\(fontDecl)\(bold)<w:color w:val="0F172A"/><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr><w:t xml:space="preserve">\(escapeXml(cell))</w:t></w:r></w:p>
                        </w:tc>
                        """
                        colIdx += 1
                    }
                }
                bodyXml += "</w:tr>"
            }
            bodyXml += "</w:tbl><w:p/>"
        }

        for (idx, img) in activeImages.enumerated() {
            let n = idx + 1
            let maxCx: Double = 5_760_000.0
            let maxCy: Double = 8_200_000.0
            let pw = Double(max(1, img.widthPx))
            let ph = Double(max(1, img.heightPx))
            let scale = min(maxCx / pw, maxCy / ph)
            let cx = max(914_400, Int64((pw * scale).rounded()))
            let cy = max(914_400, Int64((ph * scale).rounded()))
            bodyXml += """
            <w:p>
              <w:r>
                <w:drawing>
                  <wp:inline distT="0" distB="0" distL="0" distR="0">
                    <wp:extent cx="\(cx)" cy="\(cy)"/>
                    <wp:docPr id="\(n)" name="Page \(n)"/>
                    <a:graphic>
                      <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
                        <pic:pic>
                          <pic:nvPicPr>
                            <pic:cNvPr id="\(n)" name="image\(n).jpg"/>
                            <pic:cNvPicPr/>
                          </pic:nvPicPr>
                          <pic:blipFill>
                            <a:blip r:embed="rIdImg\(n)"/>
                            <a:stretch><a:fillRect/></a:stretch>
                          </pic:blipFill>
                          <pic:spPr>
                            <a:xfrm><a:off x="0" y="0"/><a:ext cx="\(cx)" cy="\(cy)"/></a:xfrm>
                            <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
                          </pic:spPr>
                        </pic:pic>
                      </a:graphicData>
                    </a:graphic>
                  </wp:inline>
                </w:drawing>
              </w:r>
            </w:p>
            """
        }

        if bodyXml.isEmpty {
            bodyXml = "<w:p><w:r><w:t></w:t></w:r></w:p>"
        }

        let clampedColumns = max(1, min(4, columnCount))
        let colsSectXml = clampedColumns >= 2 ? "\n      <w:cols w:num=\"\(clampedColumns)\" w:space=\"720\"/>" : ""

        let documentXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
          <w:body>
            \(bodyXml)
            <w:sectPr>
              <w:pgSz w:w="11906" w:h="16838"/>
              <w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/>\(colsSectXml)
            </w:sectPr>
          </w:body>
        </w:document>
        """

        entries.append(("[Content_Types].xml", Data(contentTypes.utf8)))
        entries.append(("_rels/.rels", Data(rootRels.utf8)))
        entries.append(("word/_rels/document.xml.rels", Data(docRels.utf8)))
        entries.append(("word/document.xml", Data(documentXml.utf8)))
        for (idx, img) in activeImages.enumerated() {
            entries.append(("word/media/image\(idx + 1).jpg", img.data))
        }
        return MinimalZipWriter.buildArchive(entries: entries)
    }

    public static func buildXlsx(sheetName: String, table: RecognizedTable) -> Data {
        let safeSheet = sanitizeSheetName(sheetName)
        let rows = table.rows.isEmpty ? [[""]] : table.rows
        let colCount = max(1, max(table.columnCount, rows.map(\.count).max() ?? 1))

        var sharedStrings: [String] = []
        var stringIndexMap: [String: Int] = [:]
        var totalStringRefs = 0
        var colMaxWidths = Array(repeating: 10, count: colCount)

        func sharedIndex(for text: String) -> Int {
            totalStringRefs += 1
            if let existing = stringIndexMap[text] { return existing }
            let idx = sharedStrings.count
            sharedStrings.append(text)
            stringIndexMap[text] = idx
            return idx
        }

        var sheetRowsXml = ""
        for (rIdx, row) in rows.enumerated() {
            let rowNum = rIdx + 1
            let styleId = rIdx == 0 ? 2 : 1
            let padded = row + Array(repeating: "", count: max(0, colCount - row.count))
            sheetRowsXml += "<row r=\"\(rowNum)\">"
            for (cIdx, rawCell) in padded.enumerated() {
                let cell = rawCell.trimmingCharacters(in: .whitespacesAndNewlines)
                colMaxWidths[cIdx] = min(48, max(colMaxWidths[cIdx], cell.count * 2 + 4))
                let ref = "\(excelColumnName(cIdx))\(rowNum)"
                if rIdx > 0, let numStr = parseExcelNumericCell(cell) {
                    sheetRowsXml += "<c r=\"\(ref)\" s=\"\(styleId)\"><v>\(numStr)</v></c>"
                } else {
                    let sIdx = sharedIndex(for: cell)
                    sheetRowsXml += "<c r=\"\(ref)\" t=\"s\" s=\"\(styleId)\"><v>\(sIdx)</v></c>"
                }
            }
            sheetRowsXml += "</row>\n"
        }

        var colsXml = "<cols>"
        for (idx, w) in colMaxWidths.enumerated() {
            colsXml += "<col min=\"\(idx + 1)\" max=\"\(idx + 1)\" width=\"\(w)\" customWidth=\"1\"/>"
        }
        colsXml += "</cols>"

        let contentTypes = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
          <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
          <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
          <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
          <Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
        </Types>
        """

        let rootRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
        </Relationships>
        """

        let workbookXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
          <sheets>
            <sheet name="\(escapeXml(safeSheet))" sheetId="1" r:id="rId1"/>
          </sheets>
        </workbook>
        """

        let workbookRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
          <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
          <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
        </Relationships>
        """

        let stylesXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          <fonts count="2">
            <font><sz val="11"/><name val="Calibri"/></font>
            <font><b/><sz val="11"/><name val="Calibri"/></font>
          </fonts>
          <fills count="3">
            <fill><patternFill patternType="none"/></fill>
            <fill><patternFill patternType="gray125"/></fill>
            <fill><patternFill patternType="solid"><fgColor rgb="FFE2E8F0"/><bgColor indexed="64"/></patternFill></fill>
          </fills>
          <borders count="2">
            <border><left/><right/><top/><bottom/><diagonal/></border>
            <border>
              <left style="thin"><color rgb="FFCBD5E1"/></left>
              <right style="thin"><color rgb="FFCBD5E1"/></right>
              <top style="thin"><color rgb="FFCBD5E1"/></top>
              <bottom style="thin"><color rgb="FFCBD5E1"/></bottom>
              <diagonal/>
            </border>
          </borders>
          <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
          <cellXfs count="3">
            <xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
            <xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>
            <xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/>
          </cellXfs>
        </styleSheet>
        """

        var sstXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="\(totalStringRefs)" uniqueCount="\(sharedStrings.count)">
        """
        for s in sharedStrings {
            sstXml += "<si><t xml:space=\"preserve\">\(escapeXml(s))</t></si>"
        }
        sstXml += "</sst>"

        let validSpans = sanitizeTableMergedSpans(table.mergedSpans, rowCount: rows.count, colCount: colCount)
        var mergeCellsXml = ""
        if !validSpans.isEmpty {
            mergeCellsXml = "\n  <mergeCells count=\"\(validSpans.count)\">"
            for sp in validSpans {
                let startRef = "\(excelColumnName(sp.startCol))\(sp.startRow + 1)"
                let endRef = "\(excelColumnName(sp.startCol + sp.colSpan - 1))\(sp.startRow + sp.rowSpan)"
                mergeCellsXml += "<mergeCell ref=\"\(startRef):\(endRef)\"/>"
            }
            mergeCellsXml += "</mergeCells>"
        }

        let sheetXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          \(colsXml)
          <sheetData>
            \(sheetRowsXml)
          </sheetData>\(mergeCellsXml)
        </worksheet>
        """

        return MinimalZipWriter.buildArchive(entries: [
            ("[Content_Types].xml", Data(contentTypes.utf8)),
            ("_rels/.rels", Data(rootRels.utf8)),
            ("xl/workbook.xml", Data(workbookXml.utf8)),
            ("xl/_rels/workbook.xml.rels", Data(workbookRels.utf8)),
            ("xl/styles.xml", Data(stylesXml.utf8)),
            ("xl/sharedStrings.xml", Data(sstXml.utf8)),
            ("xl/worksheets/sheet1.xml", Data(sheetXml.utf8))
        ])
    }

    public static func buildPptx(
        title: String,
        slideJpegs: [(data: Data, widthPx: Int, heightPx: Int)],
        pageOcrBoxes: [[OcrLineBox]] = [],
        layoutMode: PptxLayoutMode = .editableOverlay
    ) -> Data {
        let validSlides = slideJpegs.filter { !$0.data.isEmpty && $0.widthPx > 0 && $0.heightPx > 0 }
        let slideCount: Int
        switch layoutMode {
        case .imageOnly:
            slideCount = validSlides.count
        case .editableOverlay:
            slideCount = max(validSlides.count, pageOcrBoxes.count)
        case .editableTextOnly:
            slideCount = max(slideJpegs.count, pageOcrBoxes.count)
        }
        let anyEmbeddedImages = (layoutMode != .editableTextOnly) && !validSlides.isEmpty

        let trimmedTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let safeTitle = escapeXml(trimmedTitle.isEmpty ? "演示文稿" : trimmedTitle)
        let slideCx: Int64 = 12_192_000
        let slideCy: Int64 = 6_858_000

        var contentTypes = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
        """
        if anyEmbeddedImages {
            contentTypes += "\n  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>"
            contentTypes += "\n  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>"
        }
        contentTypes += """

          <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
          <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
          <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
          <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
          <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
          <Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>
        """
        for idx in 0..<slideCount {
            let n = idx + 1
            contentTypes += "\n  <Override PartName=\"/ppt/slides/slide\(n).xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        }
        contentTypes += "\n</Types>"

        let rootRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
          <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
          <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>
        </Relationships>
        """

        let coreXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
          <dc:title>\(safeTitle)</dc:title>
          <dc:creator>PinShot</dc:creator>
        </cp:coreProperties>
        """

        let appXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">
          <Application>PinShot</Application>
          <Slides>\(slideCount)</Slides>
        </Properties>
        """

        var presXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
          <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdMaster1"/></p:sldMasterIdLst>
          <p:sldIdLst>
        """
        var presRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rIdMaster1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>
        """
        for idx in 0..<slideCount {
            let n = idx + 1
            presXml += "\n    <p:sldId id=\"\(255 + n)\" r:id=\"rIdSlide\(n)\"/>"
            presRels += "\n  <Relationship Id=\"rIdSlide\(n)\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide\(n).xml\"/>"
        }
        presXml += """

          </p:sldIdLst>
          <p:sldSz cx="\(slideCx)" cy="\(slideCy)"/>
          <p:notesSz cx="\(slideCy)" cy="9144000"/>
        </p:presentation>
        """
        presRels += "\n</Relationships>"

        let themeXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="PinShot Theme">
          <a:themeElements>
            <a:clrScheme name="PinShot">
              <a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
              <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
              <a:dk2><a:srgbClr val="1E293B"/></a:dk2>
              <a:lt2><a:srgbClr val="F8FAFC"/></a:lt2>
              <a:accent1><a:srgbClr val="004CCD"/></a:accent1>
              <a:accent2><a:srgbClr val="0F62FE"/></a:accent2>
              <a:accent3><a:srgbClr val="059669"/></a:accent3>
              <a:accent4><a:srgbClr val="D97706"/></a:accent4>
              <a:accent5><a:srgbClr val="7C3AED"/></a:accent5>
              <a:accent6><a:srgbClr val="DC2626"/></a:accent6>
              <a:hlink><a:srgbClr val="004CCD"/></a:hlink>
              <a:folHlink><a:srgbClr val="4F46E5"/></a:folHlink>
            </a:clrScheme>
            <a:fontScheme name="PinShot">
              <a:majorFont><a:latin typeface="Calibri"/><a:ea typeface="PingFang SC"/><a:cs typeface=""/></a:majorFont>
              <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface="PingFang SC"/><a:cs typeface=""/></a:minorFont>
            </a:fontScheme>
            <a:fmtScheme name="PinShot">
              <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
              <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="25400"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="38100"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
              <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
              <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
            </a:fmtScheme>
          </a:themeElements>
        </a:theme>
        """

        let slideMasterXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
          <p:cSld>
            <p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
            <p:spTree>
              <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
              <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
            </p:spTree>
          </p:cSld>
          <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
          <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
        </p:sldMaster>
        """

        let slideMasterRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
          <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
        </Relationships>
        """

        let slideLayoutXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
          <p:cSld name="Blank">
            <p:spTree>
              <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
              <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
            </p:spTree>
          </p:cSld>
          <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
        </p:sldLayout>
        """

        let slideLayoutRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
        </Relationships>
        """

        var entries: [(path: String, data: Data)] = [
            ("[Content_Types].xml", Data(contentTypes.utf8)),
            ("_rels/.rels", Data(rootRels.utf8)),
            ("docProps/core.xml", Data(coreXml.utf8)),
            ("docProps/app.xml", Data(appXml.utf8)),
            ("ppt/presentation.xml", Data(presXml.utf8)),
            ("ppt/_rels/presentation.xml.rels", Data(presRels.utf8)),
            ("ppt/slideMasters/slideMaster1.xml", Data(slideMasterXml.utf8)),
            ("ppt/slideMasters/_rels/slideMaster1.xml.rels", Data(slideMasterRels.utf8)),
            ("ppt/slideLayouts/slideLayout1.xml", Data(slideLayoutXml.utf8)),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", Data(slideLayoutRels.utf8)),
            ("ppt/theme/theme1.xml", Data(themeXml.utf8))
        ]

        let marginEmu = 180_000.0
        let availW = Double(slideCx) - marginEmu * 2.0
        let availH = Double(slideCy) - marginEmu * 2.0

        for idx in 0..<slideCount {
            let n = idx + 1
            let slideImg: (data: Data, widthPx: Int, heightPx: Int)? = idx < validSlides.count ? validSlides[idx] : nil
            let dimSource: (widthPx: Int, heightPx: Int)?
            if let img = slideImg {
                dimSource = (widthPx: img.widthPx, heightPx: img.heightPx)
            } else if idx < slideJpegs.count && slideJpegs[idx].widthPx > 0 && slideJpegs[idx].heightPx > 0 {
                dimSource = (widthPx: slideJpegs[idx].widthPx, heightPx: slideJpegs[idx].heightPx)
            } else {
                dimSource = nil
            }

            let offX: Int64
            let offY: Int64
            let cx: Int64
            let cy: Int64
            if let dims = dimSource {
                let pw = Double(max(1, dims.widthPx))
                let ph = Double(max(1, dims.heightPx))
                let scale = min(availW / pw, availH / ph)
                cx = max(914_400, min(slideCx, Int64((pw * scale).rounded())))
                cy = max(914_400, min(slideCy, Int64((ph * scale).rounded())))
                offX = (slideCx - cx) / 2
                offY = (slideCy - cy) / 2
            } else {
                offX = 360_000
                offY = 300_000
                cx = slideCx - 720_000
                cy = slideCy - 600_000
            }

            let shouldEmbedImage = (layoutMode != .editableTextOnly) && (slideImg != nil)
            var shapesXml = ""
            var nextShapeId = 2

            if shouldEmbedImage {
                shapesXml += """
                      <p:pic>
                        <p:nvPicPr>
                          <p:cNvPr id="\(nextShapeId)" name="SlideImage\(n)"/>
                          <p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>
                          <p:nvPr/>
                        </p:nvPicPr>
                        <p:blipFill>
                          <a:blip r:embed="rIdImg1"/>
                          <a:stretch><a:fillRect/></a:stretch>
                        </p:blipFill>
                        <p:spPr>
                          <a:xfrm><a:off x="\(offX)" y="\(offY)"/><a:ext cx="\(cx)" cy="\(cy)"/></a:xfrm>
                          <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
                        </p:spPr>
                      </p:pic>
                """
                nextShapeId += 1
            }

            if layoutMode != .imageOnly {
                let rawBoxes = idx < pageOcrBoxes.count ? pageOcrBoxes[idx] : []
                let validBoxes = rawBoxes.filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
                if !validBoxes.isEmpty {
                    let fillXml = shouldEmbedImage
                        ? "<a:solidFill><a:srgbClr val=\"FFFFFF\"><a:alpha val=\"90000\"/></a:srgbClr></a:solidFill>"
                        : "<a:noFill/>"
                    for box in validBoxes {
                        let cleanText = box.text.trimmingCharacters(in: .whitespacesAndNewlines)
                        let l = box.left.isFinite ? max(0.0, min(0.99, box.left)) : 0.05
                        let t = box.top.isFinite ? max(0.0, min(0.99, box.top)) : 0.05
                        let r = box.right.isFinite ? max(l + 0.01, min(1.0, box.right)) : min(1.0, l + 0.30)
                        let b = box.bottom.isFinite ? max(t + 0.01, min(1.0, box.bottom)) : min(1.0, t + 0.05)

                        let boxX = max(0, min(slideCx - 240_000, offX + Int64((l * Double(cx)).rounded())))
                        let boxY = max(0, min(slideCy - 180_000, offY + Int64((t * Double(cy)).rounded())))
                        let rawW = Int64(((r - l) * Double(cx) * 1.06).rounded())
                        let rawH = Int64(((b - t) * Double(cy)).rounded())
                        let boxW = max(240_000, min(slideCx - boxX, rawW))
                        let boxH = max(180_000, min(slideCy - boxY, rawH))

                        let rawPt = (Double(boxH) / 12_700.0) * 0.72
                        let clampedPt = max(9.0, min(44.0, rawPt))
                        let szVal = Int((clampedPt * 100.0).rounded())
                        let boldAttr = clampedPt >= 22.0 ? " b=\"1\"" : ""

                        shapesXml += """

                              <p:sp>
                                <p:nvSpPr>
                                  <p:cNvPr id="\(nextShapeId)" name="TextBox \(nextShapeId)"/>
                                  <p:cNvSpPr txBox="1"/>
                                  <p:nvPr/>
                                </p:nvSpPr>
                                <p:spPr>
                                  <a:xfrm><a:off x="\(boxX)" y="\(boxY)"/><a:ext cx="\(boxW)" cy="\(boxH)"/></a:xfrm>
                                  <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
                                  \(fillXml)
                                  <a:ln><a:noFill/></a:ln>
                                </p:spPr>
                                <p:txBody>
                                  <a:bodyPr wrap="square" lIns="25400" tIns="12700" rIns="25400" bIns="12700" rtlCol="0" anchor="ctr">
                                    <a:normAutofit/>
                                  </a:bodyPr>
                                  <a:lstStyle/>
                                  <a:p>
                                    <a:r>
                                      <a:rPr lang="zh-CN" sz="\(szVal)"\(boldAttr) dirty="0">
                                        <a:solidFill><a:srgbClr val="0F172A"/></a:solidFill>
                                        <a:latin typeface="Calibri"/>
                                        <a:ea typeface="PingFang SC"/>
                                      </a:rPr>
                                      <a:t>\(escapeXml(cleanText))</a:t>
                                    </a:r>
                                    <a:endParaRPr lang="zh-CN" sz="\(szVal)"/>
                                  </a:p>
                                </p:txBody>
                              </p:sp>
                        """
                        nextShapeId += 1
                    }
                } else if layoutMode == .editableTextOnly {
                    let phX = offX + 180_000
                    let phY = offY + 180_000
                    let phW = max(1_200_000, cx - 360_000)
                    let phH: Int64 = 480_000
                    shapesXml += """

                          <p:sp>
                            <p:nvSpPr>
                              <p:cNvPr id="\(nextShapeId)" name="TextBox \(nextShapeId)"/>
                              <p:cNvSpPr txBox="1"/>
                              <p:nvPr/>
                            </p:nvSpPr>
                            <p:spPr>
                              <a:xfrm><a:off x="\(phX)" y="\(phY)"/><a:ext cx="\(phW)" cy="\(phH)"/></a:xfrm>
                              <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
                              <a:noFill/>
                              <a:ln><a:noFill/></a:ln>
                            </p:spPr>
                            <p:txBody>
                              <a:bodyPr wrap="square" lIns="25400" tIns="12700" rIns="25400" bIns="12700" rtlCol="0" anchor="ctr">
                                <a:normAutofit/>
                              </a:bodyPr>
                              <a:lstStyle/>
                              <a:p>
                                <a:r>
                                  <a:rPr lang="zh-CN" sz="1600" dirty="0">
                                    <a:solidFill><a:srgbClr val="64748B"/></a:solidFill>
                                    <a:latin typeface="Calibri"/>
                                    <a:ea typeface="PingFang SC"/>
                                  </a:rPr>
                                  <a:t>（本页未检测到可编辑文字）</a:t>
                                </a:r>
                                <a:endParaRPr lang="zh-CN" sz="1600"/>
                              </a:p>
                            </p:txBody>
                          </p:sp>
                    """
                    nextShapeId += 1
                }
            }

            let slideBgXml = layoutMode == .editableTextOnly
                ? "\n    <p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"
                : ""

            let slideXml = """
            <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
            <p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
              <p:cSld>\(slideBgXml)
                <p:spTree>
                  <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
                  <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
            \(shapesXml)
                </p:spTree>
              </p:cSld>
              <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
            </p:sld>
            """

            var slideRels = """
            <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
            <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
              <Relationship Id="rIdLayout" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
            """
            if shouldEmbedImage, let img = slideImg {
                slideRels += "\n  <Relationship Id=\"rIdImg1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image\(n).jpg\"/>"
                entries.append(("ppt/media/image\(n).jpg", img.data))
            }
            slideRels += "\n</Relationships>"

            entries.append(("ppt/slides/slide\(n).xml", Data(slideXml.utf8)))
            entries.append(("ppt/slides/_rels/slide\(n).xml.rels", Data(slideRels.utf8)))
        }

        return MinimalZipWriter.buildArchive(entries: entries)
    }

    public static func sanitizeTableMergedSpans(
        _ rawSpans: [TableMergedSpan],
        rowCount: Int,
        colCount: Int
    ) -> [TableMergedSpan] {
        guard rowCount > 0, colCount > 0, !rawSpans.isEmpty else { return [] }
        var occupied = Array(repeating: Array(repeating: false, count: colCount), count: rowCount)
        var valid: [TableMergedSpan] = []
        for sp in rawSpans {
            guard sp.startRow >= 0, sp.startCol >= 0,
                  sp.startRow < rowCount, sp.startCol < colCount else { continue }
            let rSpan = min(sp.rowSpan, rowCount - sp.startRow)
            let cSpan = min(sp.colSpan, colCount - sp.startCol)
            guard rSpan > 1 || cSpan > 1 else { continue }
            var overlap = false
            for r in sp.startRow..<(sp.startRow + rSpan) {
                for c in sp.startCol..<(sp.startCol + cSpan) {
                    if occupied[r][c] {
                        overlap = true
                        break
                    }
                }
                if overlap { break }
            }
            if !overlap {
                for r in sp.startRow..<(sp.startRow + rSpan) {
                    for c in sp.startCol..<(sp.startCol + cSpan) {
                        occupied[r][c] = true
                    }
                }
                valid.append(TableMergedSpan(startRow: sp.startRow, startCol: sp.startCol, rowSpan: rSpan, colSpan: cSpan))
            }
        }
        return valid
    }

    public static func excelColumnName(_ zeroBasedIndex: Int) -> String {
        var n = max(0, zeroBasedIndex) + 1
        var out = ""
        while n > 0 {
            let rem = (n - 1) % 26
            if let scalar = UnicodeScalar(65 + rem) {
                out.insert(Character(scalar), at: out.startIndex)
            }
            n = (n - 1) / 26
        }
        return out
    }

    private static func sanitizeSheetName(_ raw: String) -> String {
        let invalid = CharacterSet(charactersIn: "\\/?*[]:")
        let cleaned = raw
            .components(separatedBy: invalid)
            .joined(separator: "_")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        if cleaned.isEmpty { return "识别表格" }
        return String(cleaned.prefix(31))
    }

    private static func parseExcelNumericCell(_ raw: String) -> String? {
        guard !raw.isEmpty, raw.count <= 15 else { return nil }
        let cleaned = raw.replacingOccurrences(of: ",", with: "")
        // Preserve leading-zero codes and long phone/ID strings as text
        if cleaned.count > 1 && cleaned.hasPrefix("0") && !cleaned.hasPrefix("0.") {
            return nil
        }
        if cleaned.count >= 11 && !cleaned.contains(".") {
            return nil
        }
        guard let v = Double(cleaned), v.isFinite else { return nil }
        return cleaned
    }

    private static func escapeXml(_ raw: String) -> String {
        var out = ""
        out.reserveCapacity(raw.count + 16)
        for scalar in raw.unicodeScalars {
            let v = scalar.value
            // Filter illegal XML 1.0 control characters
            if v < 0x20 && v != 0x09 && v != 0x0A && v != 0x0D {
                continue
            }
            switch scalar {
            case "&": out.append("&amp;")
            case "<": out.append("&lt;")
            case ">": out.append("&gt;")
            case "\"": out.append("&quot;")
            case "'": out.append("&apos;")
            default: out.unicodeScalars.append(scalar)
            }
        }
        return out
    }
}

// MARK: - Live Edge Stability Tracker (Auto-Shutter Lock)

public struct LiveEdgeStabilityState: Equatable, Sendable {
    public var isDocumentDetected: Bool
    public var stabilityScore: Double
    public var steadyFrameCount: Int
    public var requiredSteadyFrames: Int
    public var shouldAutoCapture: Bool
    public var lockedQuad: ScanQuad

    public init(
        isDocumentDetected: Bool,
        stabilityScore: Double,
        steadyFrameCount: Int,
        requiredSteadyFrames: Int,
        shouldAutoCapture: Bool,
        lockedQuad: ScanQuad
    ) {
        self.isDocumentDetected = isDocumentDetected
        self.stabilityScore = stabilityScore
        self.steadyFrameCount = steadyFrameCount
        self.requiredSteadyFrames = requiredSteadyFrames
        self.shouldAutoCapture = shouldAutoCapture
        self.lockedQuad = lockedQuad
    }
}

public struct LiveEdgeStabilityTracker: Sendable {
    private let requiredSteadyFrames: Int
    private let minIouThreshold: Double
    private let maxCornerDrift: Double
    private var lastQuad: ScanQuad?
    private var steadyCount: Int

    public init(
        requiredSteadyFrames: Int = 3,
        minIouThreshold: Double = 0.90,
        maxCornerDrift: Double = 0.035
    ) {
        self.requiredSteadyFrames = max(1, requiredSteadyFrames)
        self.minIouThreshold = minIouThreshold
        self.maxCornerDrift = maxCornerDrift
        self.lastQuad = nil
        self.steadyCount = 0
    }

    public mutating func reset() {
        lastQuad = nil
        steadyCount = 0
    }

    public mutating func update(quad: ScanQuad, isValidDocument: Bool = true) -> LiveEdgeStabilityState {
        let area = Self.polygonArea(Self.quadToPoints(quad))
        if !isValidDocument || area < 0.06 {
            reset()
            return LiveEdgeStabilityState(
                isDocumentDetected: false,
                stabilityScore: 0.0,
                steadyFrameCount: 0,
                requiredSteadyFrames: requiredSteadyFrames,
                shouldAutoCapture: false,
                lockedQuad: .full
            )
        }

        guard let prev = lastQuad else {
            lastQuad = quad
            steadyCount = 1
            let score = min(1.0, max(0.0, 1.0 / Double(requiredSteadyFrames)))
            return LiveEdgeStabilityState(
                isDocumentDetected: true,
                stabilityScore: score,
                steadyFrameCount: steadyCount,
                requiredSteadyFrames: requiredSteadyFrames,
                shouldAutoCapture: steadyCount >= requiredSteadyFrames,
                lockedQuad: quad
            )
        }

        let iou = Self.quadIoU(prev, quad)
        let drift = Self.maxCornerDistance(prev, quad)
        if iou >= minIouThreshold && drift <= maxCornerDrift {
            steadyCount += 1
            let blended = Self.blendQuad(prev, quad, alpha: 0.35)
            lastQuad = blended
            let progress = min(1.0, Double(steadyCount) / Double(requiredSteadyFrames))
            let score = min(1.0, max(0.0, progress * 0.65 + iou * 0.35))
            return LiveEdgeStabilityState(
                isDocumentDetected: true,
                stabilityScore: score,
                steadyFrameCount: steadyCount,
                requiredSteadyFrames: requiredSteadyFrames,
                shouldAutoCapture: steadyCount >= requiredSteadyFrames,
                lockedQuad: blended
            )
        } else {
            lastQuad = quad
            steadyCount = 1
            return LiveEdgeStabilityState(
                isDocumentDetected: true,
                stabilityScore: min(0.5, max(0.0, iou * 0.45)),
                steadyFrameCount: 1,
                requiredSteadyFrames: requiredSteadyFrames,
                shouldAutoCapture: false,
                lockedQuad: quad
            )
        }
    }

    private static func quadToPoints(_ q: ScanQuad) -> [NormPoint] {
        [q.tl, q.tr, q.br, q.bl]
    }

    public static func polygonArea(_ pts: [NormPoint]) -> Double {
        guard pts.count >= 3 else { return 0.0 }
        var sum = 0.0
        for i in 0..<pts.count {
            let a = pts[i]
            let b = pts[(i + 1) % pts.count]
            sum += a.x * b.y - b.x * a.y
        }
        return abs(sum) * 0.5
    }

    public static func maxCornerDistance(_ a: ScanQuad, _ b: ScanQuad) -> Double {
        let d0 = hypot(a.tl.x - b.tl.x, a.tl.y - b.tl.y)
        let d1 = hypot(a.tr.x - b.tr.x, a.tr.y - b.tr.y)
        let d2 = hypot(a.br.x - b.br.x, a.br.y - b.br.y)
        let d3 = hypot(a.bl.x - b.bl.x, a.bl.y - b.bl.y)
        return max(max(d0, d1), max(d2, d3))
    }

    private static func ensureCcw(_ pts: [NormPoint]) -> [NormPoint] {
        var signed = 0.0
        for i in 0..<pts.count {
            let a = pts[i]
            let b = pts[(i + 1) % pts.count]
            signed += a.x * b.y - b.x * a.y
        }
        return signed < 0.0 ? pts.reversed() : pts
    }

    private static func clipPolygonByEdge(
        _ poly: [NormPoint],
        edgeStart: NormPoint,
        edgeEnd: NormPoint
    ) -> [NormPoint] {
        guard !poly.isEmpty else { return [] }
        func isInside(_ p: NormPoint) -> Bool {
            let cross = (edgeEnd.x - edgeStart.x) * (p.y - edgeStart.y)
                - (edgeEnd.y - edgeStart.y) * (p.x - edgeStart.x)
            return cross >= -1e-9
        }
        func intersect(_ a: NormPoint, _ b: NormPoint) -> NormPoint {
            let denom = (a.x - b.x) * (edgeStart.y - edgeEnd.y)
                - (a.y - b.y) * (edgeStart.x - edgeEnd.x)
            if abs(denom) < 1e-12 { return a }
            let t = ((a.x - edgeStart.x) * (edgeStart.y - edgeEnd.y)
                - (a.y - edgeStart.y) * (edgeStart.x - edgeEnd.x)) / denom
            let tc = max(0.0, min(1.0, t))
            return NormPoint(x: a.x + tc * (b.x - a.x), y: a.y + tc * (b.y - a.y))
        }

        var output: [NormPoint] = []
        guard var prev = poly.last else { return [] }
        var prevIn = isInside(prev)
        for cur in poly {
            let curIn = isInside(cur)
            if curIn {
                if !prevIn { output.append(intersect(prev, cur)) }
                output.append(cur)
            } else if prevIn {
                output.append(intersect(prev, cur))
            }
            prev = cur
            prevIn = curIn
        }
        return output
    }

    public static func quadIoU(_ a: ScanQuad, _ b: ScanQuad) -> Double {
        let polyA = ensureCcw(quadToPoints(a))
        let polyB = ensureCcw(quadToPoints(b))
        let areaA = polygonArea(polyA)
        let areaB = polygonArea(polyB)
        guard areaA > 1e-6, areaB > 1e-6 else { return 0.0 }
        var clipped = polyA
        for i in 0..<polyB.count {
            clipped = clipPolygonByEdge(clipped, edgeStart: polyB[i], edgeEnd: polyB[(i + 1) % polyB.count])
            if clipped.count < 3 { return 0.0 }
        }
        let inter = polygonArea(clipped)
        let union = areaA + areaB - inter
        guard union > 1e-9 else { return 0.0 }
        return max(0.0, min(1.0, inter / union))
    }

    private static func blendQuad(_ a: ScanQuad, _ b: ScanQuad, alpha: Double) -> ScanQuad {
        let inv = 1.0 - alpha
        func mix(_ p: NormPoint, _ q: NormPoint) -> NormPoint {
            NormPoint(x: p.x * inv + q.x * alpha, y: p.y * inv + q.y * alpha)
        }
        return ScanQuad(
            tl: mix(a.tl, b.tl),
            tr: mix(a.tr, b.tr),
            br: mix(a.br, b.br),
            bl: mix(a.bl, b.bl)
        )
    }
}

// MARK: - Cloud Drive OpenAPI Codec (Aliyun Drive & Baidu Netdisk)

public struct CloudDriveApiError: Error, LocalizedError, Equatable, Sendable {
    public let code: String
    public let message: String

    public init(code: String, message: String) {
        self.code = code
        self.message = message
    }

    public var errorDescription: String? { message }
}

public struct AliyunDriveInfo: Equatable, Sendable {
    public let userId: String
    public let defaultDriveId: String
    public let resourceDriveId: String
    public let backupDriveId: String

    public init(userId: String, defaultDriveId: String, resourceDriveId: String, backupDriveId: String) {
        self.userId = userId
        self.defaultDriveId = defaultDriveId
        self.resourceDriveId = resourceDriveId
        self.backupDriveId = backupDriveId
    }

    public var preferredDriveId: String {
        if !defaultDriveId.isEmpty { return defaultDriveId }
        if !resourceDriveId.isEmpty { return resourceDriveId }
        return backupDriveId
    }
}

public struct AliyunFileListResult: Equatable, Sendable {
    public let items: [CloudDriveDocItem]
    public let nextMarker: String

    public init(items: [CloudDriveDocItem], nextMarker: String) {
        self.items = items
        self.nextMarker = nextMarker
    }
}

public struct AliyunUploadPartInfo: Equatable, Sendable {
    public let partNumber: Int
    public let uploadUrl: String

    public init(partNumber: Int, uploadUrl: String) {
        self.partNumber = partNumber
        self.uploadUrl = uploadUrl
    }
}

public struct AliyunUploadSession: Equatable, Sendable {
    public let fileId: String
    public let uploadId: String
    public let rapidUpload: Bool
    public let parts: [AliyunUploadPartInfo]

    public init(fileId: String, uploadId: String, rapidUpload: Bool, parts: [AliyunUploadPartInfo]) {
        self.fileId = fileId
        self.uploadId = uploadId
        self.rapidUpload = rapidUpload
        self.parts = parts
    }
}

public struct BaiduPrecreateSession: Equatable, Sendable {
    public let path: String
    public let uploadId: String
    public let returnType: Int
    public let blockList: [Int]

    public init(path: String, uploadId: String, returnType: Int, blockList: [Int]) {
        self.path = path
        self.uploadId = uploadId
        self.returnType = returnType
        self.blockList = blockList
    }
}

public enum CloudDriveOpenApiCodec {
    public static let defaultAliyunEndpoint = "https://openapi.alipan.com"
    public static let defaultBaiduEndpoint = "https://pan.baidu.com"
    public static let defaultBaiduUploadEndpoint = "https://d.pcs.baidu.com"

    // MARK: Aliyun Drive OpenAPI Helpers

    public static func normalizeBearerToken(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.lowercased().hasPrefix("bearer ") {
            return String(trimmed.dropFirst(7)).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return trimmed
    }

    public static func isAliyunWebDavBridge(endpoint: String) -> Bool {
        let trimmed = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              let url = URL(string: trimmed),
              let host = url.host?.lowercased() else {
            return false
        }
        if host == "openapi.alipan.com" || host.hasSuffix(".alipan.com") || host.hasSuffix(".aliyundrive.com") {
            return false
        }
        return true
    }

    public static func resolveAliyunBaseURL(_ endpoint: String) -> String {
        let trimmed = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if trimmed.isEmpty { return defaultAliyunEndpoint }
        guard let url = URL(string: trimmed),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http",
              url.host != nil else {
            return defaultAliyunEndpoint
        }
        return trimmed
    }

    public static func buildAliyunListRequestBody(
        driveId: String,
        parentFileId: String = "root",
        limit: Int = 100,
        marker: String = ""
    ) -> Data {
        var payload: [String: Any] = [
            "drive_id": driveId,
            "parent_file_id": parentFileId.isEmpty ? "root" : parentFileId,
            "limit": max(1, min(100, limit)),
            "order_by": "updated_at",
            "order_direction": "DESC"
        ]
        if !marker.isEmpty {
            payload["marker"] = marker
        }
        return (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
    }

    public static func buildAliyunGetByPathRequestBody(driveId: String, filePath: String) -> Data {
        let normPath = DocScannerAlgorithms.normalizeRemoteDir(filePath)
        let payload: [String: Any] = [
            "drive_id": driveId,
            "file_path": normPath
        ]
        return (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
    }

    public static func buildAliyunDownloadUrlRequestBody(driveId: String, fileId: String, expireSec: Int = 900) -> Data {
        let payload: [String: Any] = [
            "drive_id": driveId,
            "file_id": fileId,
            "expire_sec": max(60, min(115200, expireSec))
        ]
        return (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
    }

    public static func buildAliyunCreateFolderRequestBody(driveId: String, parentFileId: String, name: String) -> Data {
        let payload: [String: Any] = [
            "drive_id": driveId,
            "parent_file_id": parentFileId.isEmpty ? "root" : parentFileId,
            "name": name,
            "type": "folder",
            "check_name_mode": "refuse"
        ]
        return (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
    }

    public static func buildAliyunCreateUploadRequestBody(
        driveId: String,
        parentFileId: String,
        fileName: String,
        sizeBytes: Int64,
        partCount: Int = 1,
        sha1Hex: String = ""
    ) -> Data {
        let count = max(1, min(10000, partCount))
        let parts: [[String: Any]] = (1...count).map { ["part_number": $0] }
        var payload: [String: Any] = [
            "drive_id": driveId,
            "parent_file_id": parentFileId.isEmpty ? "root" : parentFileId,
            "name": fileName,
            "type": "file",
            "check_name_mode": "auto_rename",
            "size": max(0, sizeBytes),
            "part_info_list": parts
        ]
        if !sha1Hex.isEmpty {
            payload["content_hash"] = sha1Hex.uppercased()
            payload["content_hash_name"] = "sha1"
        }
        return (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
    }

    public static func buildAliyunCompleteUploadRequestBody(driveId: String, fileId: String, uploadId: String) -> Data {
        let payload: [String: Any] = [
            "drive_id": driveId,
            "file_id": fileId,
            "upload_id": uploadId
        ]
        return (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
    }

    public static func parseAliyunApiError(_ data: Data) -> CloudDriveApiError? {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let code = root["code"] as? String,
              !code.isEmpty else {
            return nil
        }
        let rawMsg = (root["message"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        switch code {
        case "AccessTokenInvalid", "AccessTokenExpired":
            return CloudDriveApiError(code: code, message: "阿里云盘访问令牌无效或已过期，请更新访问令牌后重试")
        case "NotFound.File", "NotFound.FileId":
            return CloudDriveApiError(code: code, message: "阿里云盘中未找到对应目录或文件")
        case "PermissionDenied", "ForbiddenFileInTheRecycleBin":
            return CloudDriveApiError(code: code, message: "阿里云盘无权访问该路径，请确认授权范围")
        default:
            let detail = rawMsg.isEmpty ? code : "\(code)：\(rawMsg)"
            return CloudDriveApiError(code: code, message: "阿里云盘请求失败（\(detail)）")
        }
    }

    public static func parseAliyunDriveInfoJSON(_ data: Data) -> Result<AliyunDriveInfo, CloudDriveApiError> {
        if let err = parseAliyunApiError(data) { return .failure(err) }
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析阿里云盘空间信息"))
        }
        let info = AliyunDriveInfo(
            userId: (root["user_id"] as? String) ?? "",
            defaultDriveId: (root["default_drive_id"] as? String) ?? "",
            resourceDriveId: (root["resource_drive_id"] as? String) ?? "",
            backupDriveId: (root["backup_drive_id"] as? String) ?? ""
        )
        guard !info.preferredDriveId.isEmpty else {
            return .failure(CloudDriveApiError(code: "MISSING_DRIVE_ID", message: "阿里云盘未返回有效空间 ID，请核对访问令牌权限"))
        }
        return .success(info)
    }

    public static func parseAliyunFileIdJSON(_ data: Data) -> Result<String, CloudDriveApiError> {
        if let err = parseAliyunApiError(data) { return .failure(err) }
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let fileId = root["file_id"] as? String,
              !fileId.isEmpty else {
            return .failure(CloudDriveApiError(code: "MISSING_FILE_ID", message: "阿里云盘未返回有效目录或文件标识"))
        }
        return .success(fileId)
    }

    public static func parseAliyunFileListJSON(
        _ data: Data,
        sourceId: String,
        currentRemoteDir: String
    ) -> Result<AliyunFileListResult, CloudDriveApiError> {
        if let err = parseAliyunApiError(data) { return .failure(err) }
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let rawItems = root["items"] as? [[String: Any]] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析阿里云盘目录列表"))
        }
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir)
        let nextMarker = (root["next_marker"] as? String) ?? ""
        var out: [CloudDriveDocItem] = []
        out.reserveCapacity(rawItems.count)

        for (idx, obj) in rawItems.enumerated() {
            let name = ((obj["name"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !name.isEmpty else { continue }
            let fileId = (obj["file_id"] as? String) ?? ""
            let typeStr = ((obj["type"] as? String) ?? "file").lowercased()
            let isDir = typeStr == "folder"
            let sizeBytes = extractInt64(obj["size"])
            let extRaw = ((obj["file_extension"] as? String) ?? "").lowercased()
            let ext = isDir ? "" : (extRaw.isEmpty ? (name as NSString).pathExtension.lowercased() : extRaw)
            let mimeRaw = ((obj["mime_type"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let mime = isDir ? "inode/directory" : (mimeRaw.isEmpty ? inferDocMimeType(forExt: ext) : mimeRaw)
            let modMs = parseIso8601Ms((obj["updated_at"] as? String) ?? "")
            let relPath = normDir == "/" ? "/\(name)" : "\(normDir)/\(name)"

            out.append(CloudDriveDocItem(
                id: "\(sourceId)_ali_\(fileId.isEmpty ? String(idx) : fileId)",
                sourceId: sourceId,
                name: name,
                remotePath: relPath,
                isDirectory: isDir,
                sizeBytes: max(0, sizeBytes),
                modifiedMs: modMs,
                mimeType: mime,
                ext: ext,
                remoteFileId: fileId,
                fsId: 0
            ))
        }
        let sorted = DocScannerAlgorithms.filterCloudDocs(out, filter: .all, query: "")
        return .success(AliyunFileListResult(items: sorted, nextMarker: nextMarker))
    }

    public static func parseAliyunDownloadUrlJSON(_ data: Data) -> Result<String, CloudDriveApiError> {
        if let err = parseAliyunApiError(data) { return .failure(err) }
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let urlStr = (root["url"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
              let url = URL(string: urlStr),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http" else {
            return .failure(CloudDriveApiError(code: "MISSING_DOWNLOAD_URL", message: "阿里云盘未返回有效文件下载地址"))
        }
        return .success(urlStr)
    }

    public static func parseAliyunCreateUploadJSON(_ data: Data) -> Result<AliyunUploadSession, CloudDriveApiError> {
        if let err = parseAliyunApiError(data) { return .failure(err) }
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let fileId = root["file_id"] as? String,
              !fileId.isEmpty else {
            return .failure(CloudDriveApiError(code: "INVALID_UPLOAD_SESSION", message: "阿里云盘创建上传任务失败"))
        }
        let uploadId = (root["upload_id"] as? String) ?? ""
        let rapidUpload = (root["rapid_upload"] as? Bool) ?? false
        var parts: [AliyunUploadPartInfo] = []
        if let rawParts = root["part_info_list"] as? [[String: Any]] {
            for p in rawParts {
                let pNum = Int(extractInt64(p["part_number"]))
                let uUrl = (p["upload_url"] as? String) ?? ""
                if pNum > 0 && !uUrl.isEmpty {
                    parts.append(AliyunUploadPartInfo(partNumber: pNum, uploadUrl: uUrl))
                }
            }
        }
        return .success(AliyunUploadSession(fileId: fileId, uploadId: uploadId, rapidUpload: rapidUpload, parts: parts))
    }

    // MARK: Baidu Netdisk OpenAPI Helpers

    public static func resolveBaiduBaseURL(_ endpoint: String) -> String {
        let trimmed = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if trimmed.isEmpty { return defaultBaiduEndpoint }
        guard let url = URL(string: trimmed),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http",
              url.host != nil else {
            return defaultBaiduEndpoint
        }
        return trimmed
    }

    public static func baiduErrnoMessage(_ errno: Int) -> String {
        switch errno {
        case 0: return "成功"
        case -6: return "百度网盘访问令牌无效或已过期，请更新访问令牌"
        case -7: return "文件名或目录名包含非法字符"
        case -8: return "目标目录已存在同名文件"
        case -9: return "百度网盘中不存在该目录或文件"
        case 2: return "请求参数有误，请核对目录路径"
        case 111: return "百度网盘访问令牌已失效，请重新授权"
        case 31024: return "无写入权限，请确认应用目录权限（通常为 /apps/应用名）"
        case 31034: return "请求频率过高，请稍后重试"
        default: return "百度网盘返回错误码 \(errno)"
        }
    }

    public static func buildBaiduListURL(
        baseEndpoint: String = defaultBaiduEndpoint,
        dir: String,
        accessToken: String,
        start: Int = 0,
        limit: Int = 100
    ) -> URL? {
        let base = resolveBaiduBaseURL(baseEndpoint)
        guard var comps = URLComponents(string: "\(base)/rest/2.0/xpan/file") else { return nil }
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(dir)
        comps.queryItems = [
            URLQueryItem(name: "method", value: "list"),
            URLQueryItem(name: "dir", value: normDir),
            URLQueryItem(name: "order", value: "time"),
            URLQueryItem(name: "desc", value: "1"),
            URLQueryItem(name: "start", value: String(max(0, start))),
            URLQueryItem(name: "limit", value: String(max(1, min(1000, limit)))),
            URLQueryItem(name: "web", value: "0"),
            URLQueryItem(name: "access_token", value: normalizeBearerToken(accessToken))
        ]
        return comps.url
    }

    public static func buildBaiduFileMetasURL(
        baseEndpoint: String = defaultBaiduEndpoint,
        fsId: Int64,
        accessToken: String
    ) -> URL? {
        guard fsId > 0 else { return nil }
        let base = resolveBaiduBaseURL(baseEndpoint)
        guard var comps = URLComponents(string: "\(base)/rest/2.0/xpan/multimedia") else { return nil }
        comps.queryItems = [
            URLQueryItem(name: "method", value: "filemetas"),
            URLQueryItem(name: "fsids", value: "[\(fsId)]"),
            URLQueryItem(name: "dlink", value: "1"),
            URLQueryItem(name: "access_token", value: normalizeBearerToken(accessToken))
        ]
        return comps.url
    }

    public static func buildBaiduDlinkDownloadURL(dlink: String, accessToken: String) -> URL? {
        let clean = dlink.trimmingCharacters(in: .whitespacesAndNewlines)
        guard var comps = URLComponents(string: clean),
              let scheme = comps.scheme?.lowercased(),
              scheme == "https" || scheme == "http" else {
            return nil
        }
        var qItems = comps.queryItems ?? []
        if !qItems.contains(where: { $0.name == "access_token" }) {
            qItems.append(URLQueryItem(name: "access_token", value: normalizeBearerToken(accessToken)))
        }
        comps.queryItems = qItems
        return comps.url
    }

    public static func buildBaiduPrecreateURL(
        baseEndpoint: String = defaultBaiduEndpoint,
        accessToken: String
    ) -> URL? {
        let base = resolveBaiduBaseURL(baseEndpoint)
        guard var comps = URLComponents(string: "\(base)/rest/2.0/xpan/file") else { return nil }
        comps.queryItems = [
            URLQueryItem(name: "method", value: "precreate"),
            URLQueryItem(name: "access_token", value: normalizeBearerToken(accessToken))
        ]
        return comps.url
    }

    public static func buildBaiduSuperfileUploadURL(
        uploadEndpoint: String = defaultBaiduUploadEndpoint,
        remotePath: String,
        uploadId: String,
        partSeq: Int,
        accessToken: String
    ) -> URL? {
        let base = uploadEndpoint.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard var comps = URLComponents(string: "\(base.isEmpty ? defaultBaiduUploadEndpoint : base)/rest/2.0/pcs/superfile2") else {
            return nil
        }
        comps.queryItems = [
            URLQueryItem(name: "method", value: "upload"),
            URLQueryItem(name: "access_token", value: normalizeBearerToken(accessToken)),
            URLQueryItem(name: "type", value: "tmpfile"),
            URLQueryItem(name: "path", value: DocScannerAlgorithms.normalizeRemoteDir(remotePath)),
            URLQueryItem(name: "uploadid", value: uploadId),
            URLQueryItem(name: "partseq", value: String(max(0, partSeq)))
        ]
        return comps.url
    }

    public static func buildBaiduCreateURL(
        baseEndpoint: String = defaultBaiduEndpoint,
        accessToken: String
    ) -> URL? {
        let base = resolveBaiduBaseURL(baseEndpoint)
        guard var comps = URLComponents(string: "\(base)/rest/2.0/xpan/file") else { return nil }
        comps.queryItems = [
            URLQueryItem(name: "method", value: "create"),
            URLQueryItem(name: "access_token", value: normalizeBearerToken(accessToken))
        ]
        return comps.url
    }

    public static func percentEncodeFormComponent(_ value: String) -> String {
        var allowed = CharacterSet.alphanumerics
        allowed.insert(charactersIn: "-._~")
        return value.addingPercentEncoding(withAllowedCharacters: allowed) ?? value
    }

    public static func buildFormURLEncodedBody(_ pairs: [(String, String)]) -> Data {
        let encoded = pairs.map { "\(percentEncodeFormComponent($0.0))=\(percentEncodeFormComponent($0.1))" }
            .joined(separator: "&")
        return Data(encoded.utf8)
    }

    public static func parseBaiduFileListJSON(
        _ data: Data,
        sourceId: String
    ) -> Result<[CloudDriveDocItem], CloudDriveApiError> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析百度网盘目录列表"))
        }
        let errno = Int(extractInt64(root["errno"]))
        if errno != 0 {
            return .failure(CloudDriveApiError(code: String(errno), message: baiduErrnoMessage(errno)))
        }
        let rawList = (root["list"] as? [[String: Any]]) ?? []
        var out: [CloudDriveDocItem] = []
        out.reserveCapacity(rawList.count)

        for (idx, obj) in rawList.enumerated() {
            let rawPath = ((obj["path"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let normPath = DocScannerAlgorithms.normalizeRemoteDir(rawPath)
            let serverName = ((obj["server_filename"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let name = serverName.isEmpty ? (normPath as NSString).lastPathComponent : serverName
            guard !name.isEmpty, name != "/" else { continue }
            let fsId = extractInt64(obj["fs_id"])
            let isDir = extractInt64(obj["isdir"]) != 0 || ((obj["isdir"] as? Bool) ?? false)
            let sizeBytes = extractInt64(obj["size"])
            let mtimeSec = extractInt64(obj["server_mtime"])
            let ext = isDir ? "" : (name as NSString).pathExtension.lowercased()
            let mime = isDir ? "inode/directory" : inferDocMimeType(forExt: ext)

            out.append(CloudDriveDocItem(
                id: "\(sourceId)_bd_\(fsId > 0 ? String(fsId) : String(idx))",
                sourceId: sourceId,
                name: name,
                remotePath: normPath,
                isDirectory: isDir,
                sizeBytes: max(0, sizeBytes),
                modifiedMs: mtimeSec > 0 ? mtimeSec * 1000 : 0,
                mimeType: mime,
                ext: ext,
                remoteFileId: fsId > 0 ? String(fsId) : "",
                fsId: fsId
            ))
        }
        return .success(DocScannerAlgorithms.filterCloudDocs(out, filter: .all, query: ""))
    }

    public static func parseBaiduFileMetasDlinkJSON(_ data: Data) -> Result<String, CloudDriveApiError> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析百度网盘文件元数据"))
        }
        let errno = Int(extractInt64(root["errno"]))
        if errno != 0 {
            return .failure(CloudDriveApiError(code: String(errno), message: baiduErrnoMessage(errno)))
        }
        guard let list = root["list"] as? [[String: Any]],
              let first = list.first,
              let dlink = (first["dlink"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
              !dlink.isEmpty else {
            return .failure(CloudDriveApiError(code: "MISSING_DLINK", message: "百度网盘未返回该文件的下载链接"))
        }
        return .success(dlink)
    }

    public static func parseBaiduPrecreateJSON(_ data: Data) -> Result<BaiduPrecreateSession, CloudDriveApiError> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析百度网盘预上传响应"))
        }
        let errno = Int(extractInt64(root["errno"]))
        if errno != 0 {
            return .failure(CloudDriveApiError(code: String(errno), message: baiduErrnoMessage(errno)))
        }
        let path = (root["path"] as? String) ?? ""
        let uploadId = (root["uploadid"] as? String) ?? ""
        let returnType = Int(extractInt64(root["return_type"]))
        var blocks: [Int] = []
        if let arr = root["block_list"] as? [Any] {
            for item in arr {
                blocks.append(Int(extractInt64(item)))
            }
        }
        return .success(BaiduPrecreateSession(path: path, uploadId: uploadId, returnType: returnType, blockList: blocks))
    }

    public static func parseBaiduCreateFileJSON(_ data: Data) -> Result<String, CloudDriveApiError> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析百度网盘文件合并响应"))
        }
        let errno = Int(extractInt64(root["errno"]))
        if errno != 0 {
            return .failure(CloudDriveApiError(code: String(errno), message: baiduErrnoMessage(errno)))
        }
        let path = (root["path"] as? String) ?? ""
        return .success(path)
    }

    // MARK: Private JSON Parsing Utilities

    private static func extractInt64(_ raw: Any?) -> Int64 {
        if let v = raw as? Int64 { return v }
        if let v = raw as? Int { return Int64(v) }
        if let v = raw as? NSNumber { return v.int64Value }
        if let s = raw as? String, let v = Int64(s) { return v }
        return 0
    }

    private static func parseIso8601Ms(_ raw: String) -> Int64 {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return 0 }
        let df = DateFormatter()
        df.locale = Locale(identifier: "en_US_POSIX")
        df.timeZone = TimeZone(secondsFromGMT: 0)
        for fmt in ["yyyy-MM-dd'T'HH:mm:ss.SSSZ", "yyyy-MM-dd'T'HH:mm:ssZ"] {
            df.dateFormat = fmt
            if let dt = df.date(from: trimmed) {
                return Int64(dt.timeIntervalSince1970 * 1000.0)
            }
        }
        return 0
    }

    private static func inferDocMimeType(forExt ext: String) -> String {
        switch ext.lowercased() {
        case "pdf": return "application/pdf"
        case "docx": return "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        case "doc": return "application/msword"
        case "xlsx": return "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        case "xls": return "application/vnd.ms-excel"
        case "pptx": return "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        case "ppt": return "application/vnd.ms-powerpoint"
        case "csv": return "text/csv"
        case "txt": return "text/plain"
        case "md": return "text/markdown"
        case "jpg", "jpeg": return "image/jpeg"
        case "png": return "image/png"
        case "heic": return "image/heic"
        case "webp": return "image/webp"
        default: return "application/octet-stream"
        }
    }
}
