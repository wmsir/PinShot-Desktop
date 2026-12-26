import Foundation

public enum ViewerBackdropMode: String, CaseIterable, Codable, Sendable {
    case followApp = "follow_app"
    case obsidian = "obsidian"
    case neutral = "neutral"
    case light = "light"
    case checker = "checker"

    public static let defaultMode: ViewerBackdropMode = .followApp

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        let raw = ((try? container.decode(String.self)) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        switch raw.lowercased() {
        case "follow_app", "followapp", "":
            self = .followApp
        case "obsidian":
            self = .obsidian
        case "neutral":
            self = .neutral
        case "light":
            self = .light
        case "checker":
            self = .checker
        default:
            self = .followApp
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(rawValue)
    }

    public var label: String {
        switch self {
        case .followApp: return "随主界面"
        case .obsidian: return "暗夜护眼"
        case .neutral: return "中性影灰"
        case .light: return "纯净亮白"
        case .checker: return "透明棋盘"
        }
    }
}

public enum ViewerSortField: String, CaseIterable, Codable, Sendable {
    case name, modified, size, format, rating

    public var label: String {
        switch self {
        case .name: return "文件名"
        case .modified: return "修改时间"
        case .size: return "文件大小"
        case .format: return "格式"
        case .rating: return "星级评分"
        }
    }
}

public enum PhotoColorTag: String, CaseIterable, Codable, Sendable {
    case none, red, amber, green, blue, purple

    public var label: String {
        switch self {
        case .none: return "无标签"
        case .red: return "红标"
        case .amber: return "橙黄"
        case .green: return "绿标"
        case .blue: return "蓝标"
        case .purple: return "紫标"
        }
    }

    public var hexColor: String {
        switch self {
        case .none: return "#64748B"
        case .red: return "#EF4444"
        case .amber: return "#F59E0B"
        case .green: return "#10B981"
        case .blue: return "#3B82F6"
        case .purple: return "#A855F7"
        }
    }
}

public struct PhotoGpsCluster: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var label: String
    public var centerLat: Double
    public var centerLon: Double
    public var itemKeys: [String]

    public init(id: String, label: String, centerLat: Double, centerLon: Double, itemKeys: [String]) {
        self.id = id
        self.label = label
        self.centerLat = centerLat
        self.centerLon = centerLon
        self.itemKeys = itemKeys
    }
}

public enum CollageTemplateId: String, CaseIterable, Codable, Sendable {
    case grid2H = "grid_2_h"
    case grid2V = "grid_2_v"
    case grid3Cols = "grid_3_cols"
    case grid1Plus2 = "grid_1_plus_2"
    case grid2x2 = "grid_2x2"
    case verticalStrip = "vertical_strip"
    case grid3x2 = "grid_3x2"
    case grid3x3 = "grid_3x3"

    public var label: String {
        switch self {
        case .grid2H: return "2图左右"
        case .grid2V: return "2图上下"
        case .grid3Cols: return "3图三联"
        case .grid1Plus2: return "1大+2小"
        case .grid2x2: return "4宫格"
        case .verticalStrip: return "竖向长条"
        case .grid3x2: return "6宫格"
        case .grid3x3: return "9宫格"
        }
    }

    public var cellCount: Int {
        switch self {
        case .grid2H, .grid2V: return 2
        case .grid3Cols, .grid1Plus2: return 3
        case .grid2x2, .verticalStrip: return 4
        case .grid3x2: return 6
        case .grid3x3: return 9
        }
    }
}

public enum IdPhotoPreset: String, CaseIterable, Codable, Sendable {
    case oneInch = "1inch"
    case smallOneInch = "small_1inch"
    case twoInch = "2inch"
    case smallTwoInch = "small_2inch"
    case visaSquare = "visa_51"

    public var label: String {
        switch self {
        case .oneInch: return "标准1寸"
        case .smallOneInch: return "小1寸"
        case .twoInch: return "标准2寸"
        case .smallTwoInch: return "小2寸"
        case .visaSquare: return "美签51×51"
        }
    }

    public var widthPx: Int {
        switch self {
        case .oneInch: return 295
        case .smallOneInch: return 260
        case .twoInch: return 413
        case .smallTwoInch: return 413
        case .visaSquare: return 600
        }
    }

    public var heightPx: Int {
        switch self {
        case .oneInch: return 413
        case .smallOneInch: return 378
        case .twoInch: return 579
        case .smallTwoInch: return 531
        case .visaSquare: return 600
        }
    }
}

public enum CutoutBackdropPreset: String, CaseIterable, Codable, Sendable {
    case transparent, white, idBlue, idRed, businessGray

    public var label: String {
        switch self {
        case .transparent: return "透明PNG"
        case .white: return "证件纯白"
        case .idBlue: return "经典证件蓝"
        case .idRed: return "标准证件红"
        case .businessGray: return "高级灰"
        }
    }

    public var rgb: (UInt8, UInt8, UInt8)? {
        switch self {
        case .transparent: return nil
        case .white: return (255, 255, 255)
        case .idBlue: return (67, 142, 219)
        case .idRed: return (217, 45, 32)
        case .businessGray: return (148, 163, 184)
        }
    }
}

public struct PhotoViewerAlbumItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var sourceKey: String
    public var displayName: String
    public var albumName: String
    public var formatLabel: String
    public var sizeBytes: Int64
    public var modifiedSec: Int64
    public var width: Int
    public var height: Int
    public var isPdf: Bool
    public var isPhotosAsset: Bool
    public var gpsLat: Double?
    public var gpsLon: Double?

    public init(
        id: String,
        sourceKey: String,
        displayName: String,
        albumName: String = "相册",
        formatLabel: String = "JPG",
        sizeBytes: Int64 = 0,
        modifiedSec: Int64 = 0,
        width: Int = 0,
        height: Int = 0,
        isPdf: Bool = false,
        isPhotosAsset: Bool = false,
        gpsLat: Double? = nil,
        gpsLon: Double? = nil
    ) {
        self.id = id
        self.sourceKey = sourceKey
        self.displayName = displayName
        self.albumName = albumName
        self.formatLabel = formatLabel
        self.sizeBytes = sizeBytes
        self.modifiedSec = modifiedSec
        self.width = width
        self.height = height
        self.isPdf = isPdf
        self.isPhotosAsset = isPhotosAsset
        self.gpsLat = gpsLat
        self.gpsLon = gpsLon
    }
}

public struct PhotoExifInfo: Equatable, Sendable {
    public var hasExif: Bool
    public var cameraMake: String
    public var cameraModel: String
    public var lensModel: String
    public var dateTaken: String
    public var exposureTime: String
    public var fNumber: String
    public var iso: String
    public var focalLength: String
    public var flash: String
    public var whiteBalance: String
    public var gpsLat: Double?
    public var gpsLon: Double?

    public init(
        hasExif: Bool = false,
        cameraMake: String = "",
        cameraModel: String = "",
        lensModel: String = "",
        dateTaken: String = "",
        exposureTime: String = "",
        fNumber: String = "",
        iso: String = "",
        focalLength: String = "",
        flash: String = "",
        whiteBalance: String = "",
        gpsLat: Double? = nil,
        gpsLon: Double? = nil
    ) {
        self.hasExif = hasExif
        self.cameraMake = cameraMake
        self.cameraModel = cameraModel
        self.lensModel = lensModel
        self.dateTaken = dateTaken
        self.exposureTime = exposureTime
        self.fNumber = fNumber
        self.iso = iso
        self.focalLength = focalLength
        self.flash = flash
        self.whiteBalance = whiteBalance
        self.gpsLat = gpsLat
        self.gpsLon = gpsLon
    }
}

public struct PhotoHistogram: Equatable, Sendable {
    public var r: [Int]
    public var g: [Int]
    public var b: [Int]
    public var luma: [Int]
    public var maxCount: Int

    public init(r: [Int], g: [Int], b: [Int], luma: [Int], maxCount: Int) {
        self.r = r; self.g = g; self.b = b; self.luma = luma; self.maxCount = maxCount
    }
}

public struct MinimapViewport: Equatable, Sendable {
    public var visible: Bool
    public var x: Double
    public var y: Double
    public var w: Double
    public var h: Double

    public init(visible: Bool, x: Double, y: Double, w: Double, h: Double) {
        self.visible = visible; self.x = x; self.y = y; self.w = w; self.h = h
    }
}

public struct CollageSlotRect: Equatable, Sendable {
    public var x: Double
    public var y: Double
    public var w: Double
    public var h: Double

    public init(x: Double, y: Double, w: Double, h: Double) {
        self.x = x; self.y = y; self.w = w; self.h = h
    }
}

public struct DuplicateProbe: Identifiable, Equatable, Sendable {
    public var id: String
    public var sourceKey: String
    public var displayName: String
    public var width: Int
    public var height: Int
    public var sizeBytes: Int64
    public var sha256: String
    public var dhash: UInt64

    public init(
        id: String,
        sourceKey: String,
        displayName: String,
        width: Int,
        height: Int,
        sizeBytes: Int64,
        sha256: String,
        dhash: UInt64
    ) {
        self.id = id
        self.sourceKey = sourceKey
        self.displayName = displayName
        self.width = width
        self.height = height
        self.sizeBytes = sizeBytes
        self.sha256 = sha256
        self.dhash = dhash
    }
}

public struct DuplicateCluster: Identifiable, Equatable, Sendable {
    public var id: String
    public var exactMatch: Bool
    public var similarityPct: Int
    public var items: [DuplicateProbe]

    public init(id: String, exactMatch: Bool, similarityPct: Int, items: [DuplicateProbe]) {
        self.id = id; self.exactMatch = exactMatch; self.similarityPct = similarityPct; self.items = items
    }
}

public struct BatchRenamePreview: Equatable, Sendable {
    public var before: String
    public var after: String
    public init(before: String, after: String) { self.before = before; self.after = after }
}

/// Pure-Foundation cross-platform Photo Viewer & Studio algorithms (100% covered by `swift test`).
public enum PhotoViewerAlgorithms {

    public static func compareNaturalNames(_ a: String, _ b: String) -> ComparisonResult {
        let ab = Array(a.utf8)
        let bb = Array(b.utf8)
        var i = 0
        var j = 0
        while i < ab.count && j < bb.count {
            let ca = ab[i]
            let cb = bb[j]
            let aIsDigit = ca >= 48 && ca <= 57
            let bIsDigit = cb >= 48 && cb <= 57
            if aIsDigit && bIsDigit {
                var ai = i
                while ai < ab.count && ab[ai] == 48 { ai += 1 }
                var aj = j
                while aj < bb.count && bb[aj] == 48 { aj += 1 }
                var ae = ai
                while ae < ab.count && ab[ae] >= 48 && ab[ae] <= 57 { ae += 1 }
                var be = aj
                while be < bb.count && bb[be] >= 48 && bb[be] <= 57 { be += 1 }
                let alen = ae - ai
                let blen = be - aj
                if alen != blen { return alen < blen ? .orderedAscending : .orderedDescending }
                for k in 0..<alen {
                    if ab[ai + k] != bb[aj + k] {
                        return ab[ai + k] < bb[aj + k] ? .orderedAscending : .orderedDescending
                    }
                }
                if (ae - i) != (be - j) {
                    return (ae - i) < (be - j) ? .orderedAscending : .orderedDescending
                }
                i = ae
                j = be
            } else {
                let la = (ca >= 65 && ca <= 90) ? ca + 32 : ca
                let lb = (cb >= 65 && cb <= 90) ? cb + 32 : cb
                if la != lb { return la < lb ? .orderedAscending : .orderedDescending }
                i += 1
                j += 1
            }
        }
        if ab.count == bb.count { return .orderedSame }
        return ab.count < bb.count ? .orderedAscending : .orderedDescending
    }

    public static func sortAndFilterAlbum(
        items: [PhotoViewerAlbumItem],
        sortField: ViewerSortField,
        ascending: Bool,
        query: String = "",
        albumFilter: String = "",
        favoritesOnly: Bool = false,
        favoriteKeys: Set<String> = [],
        minStarRating: Int = 0,
        colorTagFilter: PhotoColorTag = .none,
        gpsClusterKeys: Set<String>? = nil,
        ratingsByKey: [String: Int] = [:],
        colorTagsByKey: [String: PhotoColorTag] = [:]
    ) -> [PhotoViewerAlbumItem] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let clampedMinStar = max(0, min(5, minStarRating))
        let filtered = items.filter { item in
            let albumOk = albumFilter.isEmpty || albumFilter == "全部" || item.albumName == albumFilter
            let favOk = !favoritesOnly || favoriteKeys.contains(item.sourceKey)
            let starOk = clampedMinStar <= 0 || (ratingsByKey[item.sourceKey] ?? 0) >= clampedMinStar
            let tagOk = colorTagFilter == .none || (colorTagsByKey[item.sourceKey] ?? .none) == colorTagFilter
            let gpsOk = gpsClusterKeys == nil || gpsClusterKeys?.contains(item.sourceKey) == true
            let qOk = q.isEmpty
                || item.displayName.lowercased().contains(q)
                || item.formatLabel.lowercased().contains(q)
                || item.albumName.lowercased().contains(q)
            return albumOk && favOk && starOk && tagOk && gpsOk && qOk
        }
        return filtered.sorted { a, b in
            let primary: ComparisonResult
            switch sortField {
            case .name:
                primary = compareNaturalNames(a.displayName, b.displayName)
            case .modified:
                primary = a.modifiedSec == b.modifiedSec ? .orderedSame : (a.modifiedSec < b.modifiedSec ? .orderedAscending : .orderedDescending)
            case .size:
                primary = a.sizeBytes == b.sizeBytes ? .orderedSame : (a.sizeBytes < b.sizeBytes ? .orderedAscending : .orderedDescending)
            case .format:
                primary = a.formatLabel.caseInsensitiveCompare(b.formatLabel)
            case .rating:
                let ra = ratingsByKey[a.sourceKey] ?? 0
                let rb = ratingsByKey[b.sourceKey] ?? 0
                primary = ra == rb ? .orderedSame : (ra < rb ? .orderedAscending : .orderedDescending)
            }
            let final = primary == .orderedSame ? compareNaturalNames(a.displayName, b.displayName) : primary
            return ascending ? (final == .orderedAscending) : (final == .orderedDescending)
        }
    }

    public static func computeRgbaDhash(rgba: Data, width: Int, height: Int) -> UInt64 {
        guard width > 0, height > 0, rgba.count >= width * height * 4 else { return 0 }
        let cols = 9
        let rows = 8
        var luma = [Int](repeating: 0, count: cols * rows)
        rgba.withUnsafeBytes { ptr in
            guard let base = ptr.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for row in 0..<rows {
                let sy = min(height - 1, (row * height) / rows)
                for col in 0..<cols {
                    let sx = min(width - 1, (col * width) / cols)
                    let off = (sy * width + sx) * 4
                    let r = Int(base[off])
                    let g = Int(base[off + 1])
                    let b = Int(base[off + 2])
                    luma[row * cols + col] = (r * 77 + g * 150 + b * 29) >> 8
                }
            }
        }
        var hash: UInt64 = 0
        var bit: UInt64 = 0
        for row in 0..<rows {
            for col in 0..<8 {
                if luma[row * cols + col] > luma[row * cols + col + 1] {
                    hash |= (1 &<< bit)
                }
                bit += 1
            }
        }
        return hash
    }

    public static func dhashHammingDistance(_ a: UInt64, _ b: UInt64) -> Int {
        (a ^ b).nonzeroBitCount
    }

    public static func groupDuplicates(probes: [DuplicateProbe], maxHamming: Int = 6) -> [DuplicateCluster] {
        let threshold = max(0, min(14, maxHamming))
        let n = probes.count
        var visited = [Bool](repeating: false, count: n)
        var clusters: [DuplicateCluster] = []
        for i in 0..<n {
            if visited[i] { continue }
            var group = [i]
            var allExact = true
            var worstDist = 0
            for j in (i + 1)..<n {
                if visited[j] { continue }
                let exact = !probes[i].sha256.isEmpty && probes[i].sha256 == probes[j].sha256
                let dist = exact ? 0 : dhashHammingDistance(probes[i].dhash, probes[j].dhash)
                if exact || dist <= threshold {
                    visited[j] = true
                    group.append(j)
                    if !exact {
                        allExact = false
                        worstDist = max(worstDist, dist)
                    }
                }
            }
            if group.count >= 2 {
                visited[i] = true
                let sorted = group.map { probes[$0] }.sorted { lhs, rhs in
                    let pa = Int64(lhs.width) * Int64(lhs.height)
                    let pb = Int64(rhs.width) * Int64(rhs.height)
                    return pa != pb ? pa > pb : lhs.sizeBytes > rhs.sizeBytes
                }
                let sim = allExact ? 100 : max(70, min(99, ((64 - worstDist) * 100) / 64))
                clusters.append(DuplicateCluster(id: "dup_\(clusters.count + 1)", exactMatch: allExact, similarityPct: sim, items: sorted))
            }
        }
        return clusters
    }

    public static func computeHistogram(rgba: Data, width: Int, height: Int) -> PhotoHistogram {
        var r = [Int](repeating: 0, count: 256)
        var g = [Int](repeating: 0, count: 256)
        var b = [Int](repeating: 0, count: 256)
        var luma = [Int](repeating: 0, count: 256)
        let totalPx = max(0, min(width * height, rgba.count / 4))
        let stride = max(1, totalPx / 40_000)
        rgba.withUnsafeBytes { ptr in
            guard let base = ptr.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            var px = 0
            while px < totalPx {
                let off = px * 4
                if base[off + 3] > 0 {
                    let rv = Int(base[off])
                    let gv = Int(base[off + 1])
                    let bv = Int(base[off + 2])
                    let lv = min(255, (rv * 77 + gv * 150 + bv * 29) >> 8)
                    r[rv] += 1; g[gv] += 1; b[bv] += 1; luma[lv] += 1
                }
                px += stride
            }
        }
        var maxCount = 1
        for i in 1..<255 {
            maxCount = max(maxCount, r[i], g[i], b[i], luma[i])
        }
        if maxCount <= 1 {
            maxCount = max(1, r[0], r[255], g[0], g[255], b[0], b[255], luma[0], luma[255])
        }
        return PhotoHistogram(r: r, g: g, b: b, luma: luma, maxCount: maxCount)
    }

    public static func computeMinimapViewport(
        scale: Double,
        offsetX: Double,
        offsetY: Double,
        stageW: Double,
        stageH: Double
    ) -> MinimapViewport {
        guard scale > 1.15, stageW > 1, stageH > 1 else {
            return MinimapViewport(visible: false, x: 0, y: 0, w: 1, h: 1)
        }
        let cw = stageW * scale
        let ch = stageH * scale
        let imgLeft = stageW * 0.5 + offsetX - cw * 0.5
        let imgTop = stageH * 0.5 + offsetY - ch * 0.5
        let rawX = -imgLeft / cw
        let rawY = -imgTop / ch
        let rawW = stageW / cw
        let rawH = stageH / ch
        let x = max(0, min(1, rawX))
        let y = max(0, min(1, rawY))
        let x2 = max(x, min(1, rawX + rawW))
        let y2 = max(y, min(1, rawY + rawH))
        return MinimapViewport(visible: true, x: x, y: y, w: max(0.06, x2 - x), h: max(0.06, y2 - y))
    }

    /// Border-seeded BFS foreground cutout + soft feather + optional ID photo backdrop replacement.
    public static func applySmartCutoutRgba(
        rgba: Data,
        width: Int,
        height: Int,
        tolerance: Int = 42,
        feather: Int = 18,
        replaceRgb: (UInt8, UInt8, UInt8)? = nil
    ) -> Data {
        let total = width * height
        guard width >= 2, height >= 2, rgba.count >= total * 4 else { return rgba }
        var bytes = [UInt8](rgba)

        var sumR = 0; var sumG = 0; var sumB = 0; var samples = 0
        let stepX = max(1, width / 24)
        let stepY = max(1, height / 24)
        var x = 0
        while x < width {
            let oT = x * 4
            let oB = ((height - 1) * width + x) * 4
            sumR += Int(bytes[oT]) + Int(bytes[oB])
            sumG += Int(bytes[oT + 1]) + Int(bytes[oB + 1])
            sumB += Int(bytes[oT + 2]) + Int(bytes[oB + 2])
            samples += 2
            x += stepX
        }
        var y = 0
        while y < height {
            let oL = y * width * 4
            let oR = (y * width + width - 1) * 4
            sumR += Int(bytes[oL]) + Int(bytes[oR])
            sumG += Int(bytes[oL + 1]) + Int(bytes[oR + 1])
            sumB += Int(bytes[oL + 2]) + Int(bytes[oR + 2])
            samples += 2
            y += stepY
        }
        let bgR = Double(sumR) / Double(max(1, samples))
        let bgG = Double(sumG) / Double(max(1, samples))
        let bgB = Double(sumB) / Double(max(1, samples))

        let tol = Double(max(5, min(160, tolerance)))
        let fea = Double(max(0, min(80, feather)))
        let hardCut = tol + fea
        let hardCutSq = hardCut * hardCut
        let expandSq = (tol + fea * 0.65) * (tol + fea * 0.65)

        var visited = [Bool](repeating: false, count: total)
        var keepAlpha = [Double](repeating: 1.0, count: total)
        var queue = [Int](repeating: 0, count: total)
        var head = 0
        var tail = 0

        @inline(__always)
        func distSq(_ idx: Int) -> Double {
            let o = idx * 4
            let dr = Double(bytes[o]) - bgR
            let dg = Double(bytes[o + 1]) - bgG
            let db = Double(bytes[o + 2]) - bgB
            return dr * dr + dg * dg + db * db
        }

        @inline(__always)
        func enqueue(_ idx: Int) {
            if !visited[idx] && distSq(idx) <= hardCutSq {
                visited[idx] = true
                queue[tail] = idx
                tail += 1
            }
        }

        for px in 0..<width {
            enqueue(px)
            enqueue((height - 1) * width + px)
        }
        for py in 1..<(height - 1) {
            enqueue(py * width)
            enqueue(py * width + width - 1)
        }

        while head < tail {
            let idx = queue[head]
            head += 1
            let dSq = distSq(idx)
            let d = dSq.squareRoot()
            if d <= tol {
                keepAlpha[idx] = 0
            } else if fea > 0.5 && d < hardCut {
                keepAlpha[idx] = max(0, min(1, (d - tol) / fea))
            }
            if dSq <= expandSq {
                let px = idx % width
                let py = idx / width
                if px > 0 { enqueue(idx - 1) }
                if px + 1 < width { enqueue(idx + 1) }
                if py > 0 { enqueue(idx - width) }
                if py + 1 < height { enqueue(idx + width) }
            }
        }

        for idx in 0..<total {
            let o = idx * 4
            let origA = Double(bytes[o + 3]) / 255.0
            let finalA = max(0, min(1, origA * keepAlpha[idx]))
            if let rep = replaceRgb {
                let inv = 1.0 - finalA
                bytes[o] = UInt8(max(0, min(255, Int((Double(bytes[o]) * finalA + Double(rep.0) * inv).rounded()))))
                bytes[o + 1] = UInt8(max(0, min(255, Int((Double(bytes[o + 1]) * finalA + Double(rep.1) * inv).rounded()))))
                bytes[o + 2] = UInt8(max(0, min(255, Int((Double(bytes[o + 2]) * finalA + Double(rep.2) * inv).rounded()))))
                bytes[o + 3] = 255
            } else {
                bytes[o + 3] = UInt8(max(0, min(255, Int((finalA * 255.0).rounded()))))
            }
        }
        return Data(bytes)
    }

    /// Directional boundary-interpolated + harmonic diffusion Magic Eraser (watermark/object removal).
    public static func applyMagicEraserRgba(
        rgba: Data,
        width: Int,
        height: Int,
        rx: Int,
        ry: Int,
        rw: Int,
        rh: Int
    ) -> Data {
        guard width > 2, height > 2, rgba.count >= width * height * 4 else { return rgba }
        var out = [UInt8](rgba)
        let x0 = max(0, min(width - 1, rx))
        let y0 = max(0, min(height - 1, ry))
        let x1 = max(x0 + 1, min(width, rx + rw))
        let y1 = max(y0 + 1, min(height, ry + rh))
        let w = x1 - x0
        let h = y1 - y0
        let topY = y0 > 0 ? y0 - 1 : y0
        let botY = y1 < height ? y1 : y1 - 1
        let leftX = x0 > 0 ? x0 - 1 : x0
        let rightX = x1 < width ? x1 : x1 - 1
        let hasTop = y0 > 0
        let hasBot = y1 < height
        let hasLeft = x0 > 0
        let hasRight = x1 < width

        var buf = [Double](repeating: 0, count: w * h * 3)
        for ly in 0..<h {
            let py = y0 + ly
            let wTop = hasTop ? 1.0 / Double((ly + 1) * (ly + 1)) : 0.0
            let wBot = hasBot ? 1.0 / Double((h - ly) * (h - ly)) : 0.0
            let leftOff = (py * width + leftX) * 4
            let rightOff = (py * width + rightX) * 4
            for lx in 0..<w {
                let px = x0 + lx
                let wLeft = hasLeft ? 1.0 / Double((lx + 1) * (lx + 1)) : 0.0
                let wRight = hasRight ? 1.0 / Double((w - lx) * (w - lx)) : 0.0
                let wSum = wTop + wBot + wLeft + wRight
                let bIdx = (ly * w + lx) * 3
                let topOff = (topY * width + px) * 4
                let botOff = (botY * width + px) * 4
                if wSum > 0 {
                    for c in 0..<3 {
                        let v = Double(out[topOff + c]) * wTop
                            + Double(out[botOff + c]) * wBot
                            + Double(out[leftOff + c]) * wLeft
                            + Double(out[rightOff + c]) * wRight
                        buf[bIdx + c] = v / wSum
                    }
                } else {
                    buf[bIdx] = 255; buf[bIdx + 1] = 255; buf[bIdx + 2] = 255
                }
            }
        }

        if w >= 3 && h >= 3 && w * h <= 220_000 {
            var tmp = buf
            for _ in 0..<4 {
                tmp = buf
                for ly in 1..<(h - 1) {
                    for lx in 1..<(w - 1) {
                        let i = (ly * w + lx) * 3
                        let up = ((ly - 1) * w + lx) * 3
                        let dn = ((ly + 1) * w + lx) * 3
                        let lt = (ly * w + lx - 1) * 3
                        let rt = (ly * w + lx + 1) * 3
                        for c in 0..<3 {
                            buf[i + c] = (tmp[up + c] + tmp[dn + c] + tmp[lt + c] + tmp[rt + c]) * 0.25
                        }
                    }
                }
            }
        }

        for ly in 0..<h {
            for lx in 0..<w {
                let off = ((y0 + ly) * width + (x0 + lx)) * 4
                let bIdx = (ly * w + lx) * 3
                out[off] = UInt8(max(0, min(255, Int(buf[bIdx].rounded()))))
                out[off + 1] = UInt8(max(0, min(255, Int(buf[bIdx + 1].rounded()))))
                out[off + 2] = UInt8(max(0, min(255, Int(buf[bIdx + 2].rounded()))))
                out[off + 3] = 255
            }
        }
        return Data(out)
    }

    public static func computeCollageCells(template: CollageTemplateId) -> ([CollageSlotRect], Double) {
        switch template {
        case .grid2H:
            return ([CollageSlotRect(x: 0, y: 0, w: 0.5, h: 1), CollageSlotRect(x: 0.5, y: 0, w: 0.5, h: 1)], 1.6)
        case .grid2V:
            return ([CollageSlotRect(x: 0, y: 0, w: 1, h: 0.5), CollageSlotRect(x: 0, y: 0.5, w: 1, h: 0.5)], 0.75)
        case .grid3Cols:
            return ([
                CollageSlotRect(x: 0, y: 0, w: 1.0 / 3.0, h: 1),
                CollageSlotRect(x: 1.0 / 3.0, y: 0, w: 1.0 / 3.0, h: 1),
                CollageSlotRect(x: 2.0 / 3.0, y: 0, w: 1.0 / 3.0, h: 1)
            ], 1.8)
        case .grid1Plus2:
            return ([
                CollageSlotRect(x: 0, y: 0, w: 0.58, h: 1),
                CollageSlotRect(x: 0.58, y: 0, w: 0.42, h: 0.5),
                CollageSlotRect(x: 0.58, y: 0.5, w: 0.42, h: 0.5)
            ], 1.45)
        case .grid2x2:
            return ([
                CollageSlotRect(x: 0, y: 0, w: 0.5, h: 0.5),
                CollageSlotRect(x: 0.5, y: 0, w: 0.5, h: 0.5),
                CollageSlotRect(x: 0, y: 0.5, w: 0.5, h: 0.5),
                CollageSlotRect(x: 0.5, y: 0.5, w: 0.5, h: 0.5)
            ], 1.0)
        case .verticalStrip:
            return ([
                CollageSlotRect(x: 0, y: 0, w: 1.0, h: 0.25),
                CollageSlotRect(x: 0, y: 0.25, w: 1.0, h: 0.25),
                CollageSlotRect(x: 0, y: 0.5, w: 1.0, h: 0.25),
                CollageSlotRect(x: 0, y: 0.75, w: 1.0, h: 0.25)
            ], 0.42)
        case .grid3x2:
            return ([
                CollageSlotRect(x: 0, y: 0, w: 1.0 / 3.0, h: 0.5),
                CollageSlotRect(x: 1.0 / 3.0, y: 0, w: 1.0 / 3.0, h: 0.5),
                CollageSlotRect(x: 2.0 / 3.0, y: 0, w: 1.0 / 3.0, h: 0.5),
                CollageSlotRect(x: 0, y: 0.5, w: 1.0 / 3.0, h: 0.5),
                CollageSlotRect(x: 1.0 / 3.0, y: 0.5, w: 1.0 / 3.0, h: 0.5),
                CollageSlotRect(x: 2.0 / 3.0, y: 0.5, w: 1.0 / 3.0, h: 0.5)
            ], 1.5)
        case .grid3x3:
            var out: [CollageSlotRect] = []
            for r in 0..<3 {
                for c in 0..<3 {
                    out.append(CollageSlotRect(x: Double(c) / 3.0, y: Double(r) / 3.0, w: 1.0 / 3.0, h: 1.0 / 3.0))
                }
            }
            return (out, 1.0)
        }
    }

    public static func previewBatchRename(
        fileNames: [String],
        enabled: Bool,
        prefix: String,
        startIndex: Int,
        padDigits: Int,
        ext: String
    ) -> [BatchRenamePreview] {
        let trimmed = prefix.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanPrefix = (trimmed.isEmpty ? "Photo" : trimmed)
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: ":", with: "_")
        let pad = max(1, min(6, padDigits))
        let start = max(0, startIndex)
        return fileNames.enumerated().map { idx, name in
            let stem = (name as NSString).deletingPathExtension
            let nextStem: String
            if enabled {
                let numStr = String(start + idx)
                let padded = String(repeating: "0", count: max(0, pad - numStr.count)) + numStr
                nextStem = "\(cleanPrefix)_\(padded)"
            } else {
                nextStem = stem
            }
            return BatchRenamePreview(before: name, after: "\(nextStem).\(ext)")
        }
    }

    public static func formatFileSize(_ bytes: Int64) -> String {
        if bytes < 1024 { return "\(bytes) B" }
        let kb = Double(bytes) / 1024.0
        if kb < 1024.0 { return String(format: "%.1f KB", kb) }
        return String(format: "%.2f MB", kb / 1024.0)
    }

    public static func formatExifSummary(item: PhotoViewerAlbumItem, exif: PhotoExifInfo) -> String {
        var lines = [
            "文件名：\(item.displayName)",
            "格式：\(item.formatLabel)",
            "分辨率：\(item.width) × \(item.height) px",
            "大小：\(formatFileSize(item.sizeBytes))"
        ]
        if exif.hasExif {
            let cam = [exif.cameraMake, exif.cameraModel].filter { !$0.isEmpty }.joined(separator: " ")
            if !cam.isEmpty { lines.append("拍摄设备：\(cam)") }
            if !exif.lensModel.isEmpty { lines.append("镜头型号：\(exif.lensModel)") }
            if !exif.dateTaken.isEmpty { lines.append("拍摄时间：\(exif.dateTaken)") }
            let shot = [exif.focalLength, exif.fNumber, exif.exposureTime, exif.iso.isEmpty ? "" : "ISO \(exif.iso)"]
                .filter { !$0.isEmpty }
                .joined(separator: " · ")
            if !shot.isEmpty { lines.append("曝光参数：\(shot)") }
            if let lat = exif.gpsLat, let lon = exif.gpsLon {
                lines.append(String(format: "GPS：%.5f, %.5f", lat, lon))
            }
        }
        return lines.joined(separator: "\n")
    }

    /// Computes total reclaimable bytes across duplicate clusters (excluding each group's top-ranked keep).
    public static func computeDuplicateReclaimableBytes(clusters: [DuplicateCluster]) -> Int64 {
        var total: Int64 = 0
        for cluster in clusters {
            guard cluster.items.count > 1 else { continue }
            for idx in 1..<cluster.items.count {
                let sz = cluster.items[idx].sizeBytes
                if sz > 0 { total += sz }
            }
        }
        return total
    }

    private static func isIccProfilePayload(_ bytes: [UInt8], offset: Int, length: Int) -> Bool {
        let sig: [UInt8] = Array("ICC_PROFILE".utf8) + [0]
        guard length >= sig.count, offset + sig.count <= bytes.count else { return false }
        for i in 0..<sig.count {
            if bytes[offset + i] != sig[i] { return false }
        }
        return true
    }

    /// Detects whether JPEG bytes contain privacy-sensitive EXIF / XMP / IPTC / Comment metadata segments.
    public static func hasJpegExifOrMetadata(_ data: Data) -> Bool {
        let bytes = [UInt8](data)
        guard bytes.count >= 4, bytes[0] == 0xFF, bytes[1] == 0xD8 else { return false }
        var pos = 2
        while pos + 1 < bytes.count {
            if bytes[pos] != 0xFF { break }
            while pos < bytes.count && bytes[pos] == 0xFF { pos += 1 }
            guard pos < bytes.count else { break }
            let marker = bytes[pos]
            pos += 1
            if marker == 0xDA || marker == 0xD9 { break }
            if (0xD0...0xD8).contains(marker) || marker == 0x01 { continue }
            guard pos + 2 <= bytes.count else { break }
            let segLen = (Int(bytes[pos]) << 8) | Int(bytes[pos + 1])
            guard segLen >= 2, pos + segLen <= bytes.count else { break }
            let payloadOff = pos + 2
            let payloadLen = segLen - 2
            if marker == 0xE1 || marker == 0xED || marker == 0xFE { return true }
            if marker == 0xE2 && !isIccProfilePayload(bytes, offset: payloadOff, length: payloadLen) {
                return true
            }
            pos += segLen
        }
        return false
    }

    /// Lossless JPEG EXIF / GPS / XMP / IPTC / Comment marker filter.
    /// Copies SOI, APP0 JFIF, APP2 ICC_PROFILE, quantization/Huffman tables, and entropy-coded
    /// SOS..EOI image scan data verbatim with zero pixel recompression. Non-JPEG inputs pass through unchanged.
    public static func stripJpegExifLossless(_ data: Data) -> Data {
        let bytes = [UInt8](data)
        guard bytes.count >= 4, bytes[0] == 0xFF, bytes[1] == 0xD8 else { return data }

        var out = Data(capacity: bytes.count)
        out.append(0xFF)
        out.append(0xD8)

        var pos = 2
        while pos < bytes.count {
            if bytes[pos] != 0xFF {
                out.append(contentsOf: bytes[pos..<bytes.count])
                break
            }
            while pos < bytes.count && bytes[pos] == 0xFF { pos += 1 }
            guard pos < bytes.count else { break }
            let marker = bytes[pos]
            pos += 1

            if marker == 0xDA {
                out.append(0xFF)
                out.append(0xDA)
                if pos < bytes.count {
                    out.append(contentsOf: bytes[pos..<bytes.count])
                }
                break
            }
            if marker == 0xD9 {
                out.append(0xFF)
                out.append(0xD9)
                break
            }
            if (0xD0...0xD8).contains(marker) || marker == 0x01 {
                out.append(0xFF)
                out.append(marker)
                continue
            }
            guard pos + 2 <= bytes.count else {
                out.append(0xFF)
                out.append(marker)
                out.append(contentsOf: bytes[pos..<bytes.count])
                break
            }
            let segLen = (Int(bytes[pos]) << 8) | Int(bytes[pos + 1])
            guard segLen >= 2, pos + segLen <= bytes.count else {
                out.append(0xFF)
                out.append(marker)
                out.append(contentsOf: bytes[pos..<bytes.count])
                break
            }

            let payloadOff = pos + 2
            let payloadLen = segLen - 2
            let shouldStrip = marker == 0xE1
                || marker == 0xED
                || marker == 0xFE
                || (marker == 0xE2 && !isIccProfilePayload(bytes, offset: payloadOff, length: payloadLen))

            if !shouldStrip {
                out.append(0xFF)
                out.append(marker)
                out.append(contentsOf: bytes[pos..<(pos + segLen)])
            }
            pos += segLen
        }
        return out
    }
}
