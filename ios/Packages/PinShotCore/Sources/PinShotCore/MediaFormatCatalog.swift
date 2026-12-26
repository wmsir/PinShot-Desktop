import Foundation

public enum MediaAssetKind: String, Codable, Sendable {
    case video, audio, subtitle, font, image, unknown
}

public enum ScrapedMediaType: String, Codable, Sendable {
    case movie, tvEpisode, course, music, video
}

public struct ParsedMediaFilename: Equatable, Sendable {
    public let cleanTitle: String
    public let year: Int?
    public let season: Int?
    public let episode: Int?
    public let resolution: String
    public let hdrTag: String
    public let audioTag: String
    public let mediaType: ScrapedMediaType
}

public struct ParsedNfoMetadata: Equatable, Sendable {
    public let title: String
    public let year: Int?
    public let rating: Double?
    public let plot: String
    public let genres: [String]
    public let tmdbId: String
}

public struct SidecarSubtitleMatch: Equatable, Sendable {
    public let path: String
    public let fileName: String
    public let format: String
    public let language: String
}

public struct SidecarAssetBundle: Equatable, Sendable {
    public let subtitles: [SidecarSubtitleMatch]
    public let fonts: [String]
    public let posterPath: String
    public let nfoPath: String
}

public enum MediaRepeatMode: String, Codable, CaseIterable, Sendable {
    case list = "list"
    case one = "one"
    case shuffle = "shuffle"
    case off = "off"

    public var label: String {
        switch self {
        case .list: return "列表循环"
        case .one: return "单曲循环"
        case .shuffle: return "随机播放"
        case .off: return "顺序播放"
        }
    }

    public func next() -> MediaRepeatMode {
        let all = Self.allCases
        return all[(all.firstIndex(of: self)! + 1) % all.count]
    }
}

public enum MediaQueueFilter: String, Codable, CaseIterable, Sendable {
    case all = "all"
    case audio = "audio"
    case video = "video"

    public var label: String {
        switch self {
        case .all: return "全部"
        case .audio: return "音频"
        case .video: return "视频"
        }
    }
}

public struct MediaFolderQueueItem: Identifiable, Codable, Equatable, Sendable {
    public let id: String
    public let fileURLString: String
    public let filePath: String
    public let relativePath: String
    public let fileName: String
    public let title: String
    public let folderName: String
    public let extensionName: String
    public let assetKind: MediaAssetKind
    public let sizeBytes: Int64

    public init(
        id: String,
        fileURLString: String,
        filePath: String,
        relativePath: String,
        fileName: String,
        title: String,
        folderName: String,
        extensionName: String,
        assetKind: MediaAssetKind,
        sizeBytes: Int64
    ) {
        self.id = id
        self.fileURLString = fileURLString
        self.filePath = filePath
        self.relativePath = relativePath
        self.fileName = fileName
        self.title = title
        self.folderName = folderName
        self.extensionName = extensionName
        self.assetKind = assetKind
        self.sizeBytes = sizeBytes
    }

    public var fileURL: URL {
        if !filePath.isEmpty {
            return URL(fileURLWithPath: filePath)
        }
        return URL(string: fileURLString) ?? URL(fileURLWithPath: fileName)
    }
}

public struct MediaShuffleStepResult: Equatable, Sendable {
    public let nextQueueIndex: Int?
    public let updatedOrder: [Int]
    public let updatedCursor: Int

    public init(nextQueueIndex: Int?, updatedOrder: [Int], updatedCursor: Int) {
        self.nextQueueIndex = nextQueueIndex
        self.updatedOrder = updatedOrder
        self.updatedCursor = updatedCursor
    }
}

public enum MediaFormatCatalog {
    public static let videoExtensions: Set<String> = [
        "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "asf", "flv", "f4v",
        "rm", "rmvb", "ts", "m2ts", "mts", "vob", "mpg", "mpeg", "mpe", "m2v",
        "ogv", "ogm", "3gp", "3g2", "divx", "xvid", "dv", "wtv", "trp", "tp",
        "mxf", "nut", "y4m", "h264", "h265", "hevc", "av1"
    ]

    public static let audioExtensions: Set<String> = [
        "mp3", "flac", "wav", "aac", "m4a", "m4b", "m4p", "ogg", "oga", "opus",
        "wma", "ape", "alac", "aiff", "aif", "aifc", "dsf", "dff", "wv", "tta",
        "mpc", "ac3", "eac3", "dts", "dtshd", "truehd", "mka", "amr", "awb",
        "caf", "ra", "spx", "tak", "pcm"
    ]

    public static let subtitleExtensions: Set<String> = [
        "srt", "vtt", "ass", "ssa", "lrc", "sub", "smi", "sbv"
    ]

    public static let fontExtensions: Set<String> = [
        "ttf", "otf", "ttc", "woff", "woff2"
    ]

    public static let imageExtensions: Set<String> = [
        "jpg", "jpeg", "png", "webp", "bmp"
    ]

    /// Formats natively supported by Apple AVPlayer with hardware decoding + PiP.
    public static let avPlayerNativeExtensions: Set<String> = [
        "mp4", "m4v", "mov", "m3u8", "mp3", "aac", "m4a", "m4b", "wav", "aif", "aiff", "alac", "flac", "caf"
    ]

    private static let hdrDvRegex = try? NSRegularExpression(pattern: #"(^|[.\s_\-\[])(DV|DOVI|DOLBY[.\s_-]?VISION)($|[.\s_\-\]])"#)
    private static let sxeRegex = try? NSRegularExpression(pattern: #"\bS(\d{1,2})[.\s_-]?E(\d{1,3})\b"#, options: [.caseInsensitive])
    private static let cnEpRegex = try? NSRegularExpression(pattern: #"第\s*(\d{1,3})\s*[集话期课讲]"#)
    private static let yearRegex = try? NSRegularExpression(pattern: #"(?:^|[.\s_\-(\[])((19|20)\d{2})(?:$|[.\s_\-)\]])"#)
    private static let bracketsRegex = try? NSRegularExpression(pattern: #"\[[^\]]*\]|\([^)]*\)"#)
    private static let dotsUnderscoresRegex = try? NSRegularExpression(pattern: #"[._]+"#)
    private static let whitespaceRegex = try? NSRegularExpression(pattern: #"\s+"#)
    private static let courseRegex = try? NSRegularExpression(pattern: #"(course|lecture|lesson|mit|stanford|cs\d+|ielts|toefl|english|教程|网课|精听|公开课)"#, options: [.caseInsensitive])
    private static let genreRegex = try? NSRegularExpression(pattern: #"<genre(?:\s[^>]*)?>(.*?)</genre>"#, options: [.caseInsensitive, .dotMatchesLineSeparators])

    public static func extractFileName(_ pathOrURL: String) -> String {
        let noQuery = pathOrURL.split(separator: "?").first.map(String.init) ?? pathOrURL
        let stripped = noQuery.split(separator: "#").first.map(String.init) ?? noQuery
        let normalized = stripped.replacingOccurrences(of: "\\", with: "/").trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if let idx = normalized.lastIndex(of: "/") {
            return String(normalized[normalized.index(after: idx)...])
        }
        return normalized
    }

    public static func extractExtension(_ pathOrURL: String) -> String {
        let name = extractFileName(pathOrURL)
        guard let dot = name.lastIndex(of: "."), dot > name.startIndex else { return "" }
        let ext = name[name.index(after: dot)...]
        return ext.lowercased()
    }

    public static func classifyAssetKind(_ pathOrURL: String) -> MediaAssetKind {
        let ext = extractExtension(pathOrURL)
        if videoExtensions.contains(ext) { return .video }
        if audioExtensions.contains(ext) { return .audio }
        if subtitleExtensions.contains(ext) { return .subtitle }
        if fontExtensions.contains(ext) { return .font }
        if imageExtensions.contains(ext) { return .image }
        return .unknown
    }

    public static func isPlayableMedia(_ pathOrURL: String) -> Bool {
        let k = classifyAssetKind(pathOrURL)
        return k == .video || k == .audio
    }

    /// Returns true when MobileVLCKit universal decoder should be preferred over AVPlayer.
    public static func prefersVlcEngine(_ pathOrURL: String) -> Bool {
        let lower = pathOrURL.lowercased()
        if lower.hasPrefix("smb://") { return true }
        let ext = extractExtension(pathOrURL)
        return !ext.isEmpty && !avPlayerNativeExtensions.contains(ext)
    }

    public static func parseMediaFilename(_ rawName: String) -> ParsedMediaFilename {
        let fileName = extractFileName(rawName)
        let ext = extractExtension(fileName)
        let stem = ext.isEmpty ? fileName : String(fileName.dropLast(ext.count + 1))
        let upper = stem.uppercased()
        let kind = classifyAssetKind(fileName)

        let resolution: String = {
            if upper.contains("2160P") || upper.contains("4K") || upper.contains("UHD") { return "4K" }
            if upper.contains("1440P") || upper.contains("2K") { return "2K" }
            if upper.contains("1080P") || upper.contains("FHD") { return "1080p" }
            if upper.contains("720P") { return "720p" }
            return ""
        }()

        let hdrTag: String = {
            if let re = hdrDvRegex, re.firstMatch(in: upper, range: NSRange(upper.startIndex..<upper.endIndex, in: upper)) != nil {
                return "Dolby Vision"
            }
            if upper.contains("HDR10+") { return "HDR10+" }
            if upper.contains("HDR") { return "HDR" }
            return ""
        }()

        let audioTag: String = {
            if upper.contains("ATMOS") { return "Atmos" }
            if upper.contains("TRUEHD") { return "TrueHD" }
            if upper.contains("DTS") { return "DTS" }
            if upper.contains("FLAC") || upper.contains("LOSSLESS") || upper.contains("HI-RES") { return "Hi-Res" }
            return ""
        }()

        var season: Int?
        var episode: Int?
        var cutIndex = stem.endIndex

        if let m = firstMatch(sxeRegex, in: stem), m.groups.count >= 3 {
            season = Int(m.groups[1])
            episode = Int(m.groups[2])
            cutIndex = min(cutIndex, m.range.lowerBound)
        } else if let m = firstMatch(cnEpRegex, in: stem), m.groups.count >= 2 {
            season = 1
            episode = Int(m.groups[1])
            cutIndex = min(cutIndex, m.range.lowerBound)
        }

        var year: Int?
        if let m = firstMatch(yearRegex, in: stem), m.groups.count >= 2 {
            year = Int(m.groups[1])
            cutIndex = min(cutIndex, m.range.lowerBound)
        }

        var clean = cutIndex > stem.startIndex ? String(stem[..<cutIndex]) : stem
        clean = replaceAll(bracketsRegex, in: clean, with: " ")
        clean = replaceAll(dotsUnderscoresRegex, in: clean, with: " ")
        clean = replaceAll(whitespaceRegex, in: clean, with: " ")
            .trimmingCharacters(in: CharacterSet(charactersIn: " -_"))
        if clean.isEmpty {
            clean = replaceAll(dotsUnderscoresRegex, in: stem, with: " ").trimmingCharacters(in: .whitespaces)
        }

        let isCourse = courseRegex?.firstMatch(in: stem, range: NSRange(stem.startIndex..<stem.endIndex, in: stem)) != nil
        let mediaType: ScrapedMediaType = {
            if kind == .audio { return .music }
            if isCourse { return .course }
            if season != nil || episode != nil { return .tvEpisode }
            if year != nil { return .movie }
            return .video
        }()

        return ParsedMediaFilename(
            cleanTitle: clean,
            year: year,
            season: season,
            episode: episode,
            resolution: resolution,
            hdrTag: hdrTag,
            audioTag: audioTag,
            mediaType: mediaType
        )
    }

    public static func parseNfoXml(_ xml: String) -> ParsedNfoMetadata {
        func tag(_ name: String) -> String {
            let pattern = "<\(name)(?:\\s[^>]*)?>(.*?)</\(name)>"
            guard let re = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive, .dotMatchesLineSeparators]),
                  let m = firstMatch(re, in: xml), m.groups.count >= 2 else { return "" }
            return m.groups[1].trimmingCharacters(in: .whitespacesAndNewlines)
        }
        let genres = allMatches(genreRegex, in: xml)
            .compactMap { $0.groups.count >= 2 ? $0.groups[1].trimmingCharacters(in: .whitespacesAndNewlines) : nil }
            .filter { !$0.isEmpty }
        let tmdb = tag("tmdbid")
        let ratingVal = Double(tag("rating")).flatMap { $0.isFinite ? $0 : nil }
        return ParsedNfoMetadata(
            title: tag("title"),
            year: Int(tag("year")),
            rating: ratingVal,
            plot: tag("plot").isEmpty ? tag("outline") : tag("plot"),
            genres: genres,
            tmdbId: tmdb
        )
    }

    public static func matchSidecarAssets(videoFileName: String, siblingPaths: [String]) -> SidecarAssetBundle {
        let ext = extractExtension(videoFileName)
        let stem = (ext.isEmpty ? videoFileName : String(videoFileName.dropLast(ext.count + 1))).lowercased()
        var subs: [SidecarSubtitleMatch] = []
        var fonts: [String] = []
        var posterPath = ""
        var nfoPath = ""

        for p in siblingPaths {
            let fname = extractFileName(p)
            let lower = fname.lowercased()
            let fext = extractExtension(fname)
            if subtitleExtensions.contains(fext) {
                if lower.hasPrefix(stem) || siblingPaths.count <= 16 {
                    let lang: String
                    if lower.contains("chs&eng") || lower.contains("bilingual") || lower.contains("双语") {
                        lang = "bilingual"
                    } else if lower.contains("chs") || lower.contains("zh") || lower.contains("中文") {
                        lang = "zh"
                    } else if lower.contains("eng") || lower.contains(".en.") {
                        lang = "en"
                    } else {
                        lang = "auto"
                    }
                    subs.append(SidecarSubtitleMatch(path: p, fileName: fname, format: fext, language: lang))
                }
            } else if fontExtensions.contains(fext) {
                fonts.append(p)
            } else if imageExtensions.contains(fext) {
                if posterPath.isEmpty || lower.contains("poster") || lower.contains("cover") {
                    posterPath = p
                }
            } else if fext == "nfo" {
                if nfoPath.isEmpty || lower.hasPrefix(stem) {
                    nfoPath = p
                }
            }
        }
        return SidecarAssetBundle(subtitles: subs, fonts: fonts, posterPath: posterPath, nfoPath: nfoPath)
    }

    private struct RegexMatch {
        let range: Range<String.Index>
        let groups: [String]
    }

    private static func replaceAll(_ re: NSRegularExpression?, in text: String, with template: String) -> String {
        guard let re else { return text }
        let range = NSRange(text.startIndex..<text.endIndex, in: text)
        return re.stringByReplacingMatches(in: text, range: range, withTemplate: template)
    }

    private static func firstMatch(_ re: NSRegularExpression?, in text: String) -> RegexMatch? {
        allMatches(re, in: text).first
    }

    private static func allMatches(_ re: NSRegularExpression?, in text: String) -> [RegexMatch] {
        guard let re else { return [] }
        let nsRange = NSRange(text.startIndex..<text.endIndex, in: text)
        return re.matches(in: text, range: nsRange).compactMap { m in
            guard let fullRange = Range(m.range, in: text) else { return nil }
            var groups: [String] = []
            for i in 0..<m.numberOfRanges {
                if let r = Range(m.range(at: i), in: text) {
                    groups.append(String(text[r]))
                } else {
                    groups.append("")
                }
            }
            return RegexMatch(range: fullRange, groups: groups)
        }
    }

    // MARK: - Recursive Folder Media Scanner, Natural Alphanumeric Sort & Fisher-Yates Shuffle Deck

    public static func compareNaturalMediaNames(_ lhs: String, _ rhs: String) -> ComparisonResult {
        let a = Array(lhs.utf8)
        let b = Array(rhs.utf8)
        var i = 0
        var j = 0
        while i < a.count && j < b.count {
            let ca = a[i]
            let cb = b[j]
            let aDigit = ca >= 48 && ca <= 57
            let bDigit = cb >= 48 && cb <= 57
            if aDigit && bDigit {
                var ai = i
                while ai < a.count && a[ai] == 48 { ai += 1 }
                var aj = j
                while aj < b.count && b[aj] == 48 { aj += 1 }
                var ae = ai
                while ae < a.count && a[ae] >= 48 && a[ae] <= 57 { ae += 1 }
                var be = aj
                while be < b.count && b[be] >= 48 && b[be] <= 57 { be += 1 }
                let alen = ae - ai
                let blen = be - aj
                if alen != blen {
                    return alen < blen ? .orderedAscending : .orderedDescending
                }
                for k in 0..<alen {
                    if a[ai + k] != b[aj + k] {
                        return a[ai + k] < b[aj + k] ? .orderedAscending : .orderedDescending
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
                if la != lb {
                    return la < lb ? .orderedAscending : .orderedDescending
                }
                i += 1
                j += 1
            }
        }
        if a.count == b.count { return .orderedSame }
        return a.count < b.count ? .orderedAscending : .orderedDescending
    }

    private static let skippedFolderNames: Set<String> = [
        ".git", ".svn", ".hg", ".trash", "node_modules", "__macosx", "$recycle.bin", "system volume information"
    ]

    public static func scanMediaFolderRecursive(
        at folderURL: URL,
        recursive: Bool = true,
        maxDepth: Int = 12,
        maxItems: Int = 5000
    ) -> [MediaFolderQueueItem] {
        let fm = FileManager.default
        let safeMaxDepth = max(0, min(24, maxDepth))
        let safeMaxItems = max(1, min(20_000, maxItems))
        let rootResolved = folderURL.resolvingSymlinksInPath().standardizedFileURL
        let rootPath = rootResolved.path
        let rootFolderName = folderURL.lastPathComponent.isEmpty ? "本地文件夹" : folderURL.lastPathComponent

        var visitedCanonicalDirs = Set<String>([rootPath])
        var collected: [MediaFolderQueueItem] = []

        func walk(dirURL: URL, relPrefix: String, depth: Int) {
            guard collected.count < safeMaxItems else { return }
            let keys: [URLResourceKey] = [.isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]
            guard let children = try? fm.contentsOfDirectory(
                at: dirURL,
                includingPropertiesForKeys: keys,
                options: [.skipsHiddenFiles]
            ) else {
                return
            }

            for child in children {
                guard collected.count < safeMaxItems else { break }
                let name = child.lastPathComponent
                if name.isEmpty || name.hasPrefix(".") { continue }
                if skippedFolderNames.contains(name.lowercased()) { continue }

                let resolved = child.resolvingSymlinksInPath().standardizedFileURL
                var isDirObj: ObjCBool = false
                guard fm.fileExists(atPath: resolved.path, isDirectory: &isDirObj) else { continue }

                let relPath = relPrefix.isEmpty ? name : "\(relPrefix)/\(name)"
                if isDirObj.boolValue {
                    guard recursive, depth < safeMaxDepth else { continue }
                    if visitedCanonicalDirs.insert(resolved.path).inserted {
                        walk(dirURL: child, relPrefix: relPath, depth: depth + 1)
                    }
                } else {
                    let kind = classifyAssetKind(name)
                    guard kind == .audio || kind == .video else { continue }
                    let parsed = parseMediaFilename(name)
                    let ext = extractExtension(name)
                    let sizeVal: Int64 = {
                        if let v = try? child.resourceValues(forKeys: [.fileSizeKey]), let sz = v.fileSize {
                            return Int64(sz)
                        }
                        let attrs = try? fm.attributesOfItem(atPath: resolved.path)
                        return (attrs?[.size] as? NSNumber)?.int64Value ?? 0
                    }()
                    let parentFolder = relPrefix.isEmpty
                        ? rootFolderName
                        : (relPrefix as NSString).lastPathComponent
                    collected.append(MediaFolderQueueItem(
                        id: "fld_\(resolved.path.hashValue)_\(name)",
                        fileURLString: child.standardizedFileURL.absoluteString,
                        filePath: child.standardizedFileURL.path,
                        relativePath: relPath,
                        fileName: name,
                        title: parsed.cleanTitle.isEmpty ? name : parsed.cleanTitle,
                        folderName: parentFolder,
                        extensionName: ext,
                        assetKind: kind,
                        sizeBytes: sizeVal
                    ))
                }
            }
        }

        walk(dirURL: folderURL, relPrefix: "", depth: 0)

        collected.sort { lhs, rhs in
            let lhsDir = (lhs.relativePath as NSString).deletingLastPathComponent
            let rhsDir = (rhs.relativePath as NSString).deletingLastPathComponent
            if lhsDir != rhsDir {
                let dirCmp = compareNaturalMediaNames(lhsDir, rhsDir)
                if dirCmp != .orderedSame { return dirCmp == .orderedAscending }
            }
            let fileCmp = compareNaturalMediaNames(lhs.fileName, rhs.fileName)
            if fileCmp != .orderedSame { return fileCmp == .orderedAscending }
            return lhs.relativePath < rhs.relativePath
        }
        return collected
    }

    public static func filterMediaQueue(
        _ items: [MediaFolderQueueItem],
        filter: MediaQueueFilter = .all,
        query: String = ""
    ) -> [MediaFolderQueueItem] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return items.filter { item in
            let kindOk: Bool
            switch filter {
            case .all: kindOk = true
            case .audio: kindOk = item.assetKind == .audio
            case .video: kindOk = item.assetKind == .video
            }
            guard kindOk else { return false }
            if q.isEmpty { return true }
            return item.title.lowercased().contains(q)
                || item.fileName.lowercased().contains(q)
                || item.folderName.lowercased().contains(q)
                || item.extensionName.lowercased().contains(q)
        }
    }

    private struct SplitMix64Rng {
        var state: UInt64
        init(seed: UInt64) {
            self.state = seed == 0 ? 0x9E37_79B9_7F4A_7C15 : seed
        }
        mutating func nextInt(upperBound: Int) -> Int {
            guard upperBound > 1 else { return 0 }
            state &+= 0x9E37_79B9_7F4A_7C15
            var z = state
            z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
            z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
            z = z ^ (z >> 31)
            return Int(z % UInt64(upperBound))
        }
    }

    /// True Fisher-Yates shuffle deck builder. Places `anchorIndex` at slot 0 when valid so current track
    /// does not repeat prematurely and every track in `0..<count` plays once before reshuffling.
    public static func buildShuffledOrder(
        count: Int,
        anchorIndex: Int? = nil,
        seed: UInt64? = nil
    ) -> [Int] {
        guard count > 0 else { return [] }
        if count == 1 { return [0] }

        var rng: SplitMix64Rng? = seed.map(SplitMix64Rng.init)
        func pick(_ bound: Int) -> Int {
            if var r = rng {
                let v = r.nextInt(upperBound: bound)
                rng = r
                return v
            }
            return Int.random(in: 0..<bound)
        }

        if let anchor = anchorIndex, anchor >= 0, anchor < count {
            var rest = (0..<count).filter { $0 != anchor }
            if rest.count > 1 {
                for i in stride(from: rest.count - 1, through: 1, by: -1) {
                    let j = pick(i + 1)
                    if i != j { rest.swapAt(i, j) }
                }
            }
            return [anchor] + rest
        }

        var deck = Array(0..<count)
        for i in stride(from: deck.count - 1, through: 1, by: -1) {
            let j = pick(i + 1)
            if i != j { deck.swapAt(i, j) }
        }
        return deck
    }

    /// Steps queue index across all 4 playback modes (`list`, `one`, `shuffle`, `off`) with history back-step in shuffle mode.
    public static func stepQueueIndex(
        currentIndex: Int,
        count: Int,
        repeatMode: MediaRepeatMode,
        direction: Int,
        shuffleOrder: [Int] = [],
        shuffleCursor: Int = 0,
        autoEnded: Bool = false,
        seed: UInt64? = nil
    ) -> MediaShuffleStepResult {
        guard count > 0 else {
            return MediaShuffleStepResult(nextQueueIndex: nil, updatedOrder: [], updatedCursor: 0)
        }
        let clampedCurrent = max(0, min(count - 1, currentIndex))
        let stepDir = direction >= 0 ? 1 : -1

        switch repeatMode {
        case .one:
            if autoEnded {
                return MediaShuffleStepResult(
                    nextQueueIndex: clampedCurrent,
                    updatedOrder: shuffleOrder,
                    updatedCursor: shuffleCursor
                )
            }
            let next = ((clampedCurrent + stepDir) % count + count) % count
            return MediaShuffleStepResult(nextQueueIndex: next, updatedOrder: shuffleOrder, updatedCursor: shuffleCursor)

        case .list:
            let next = ((clampedCurrent + stepDir) % count + count) % count
            return MediaShuffleStepResult(nextQueueIndex: next, updatedOrder: shuffleOrder, updatedCursor: shuffleCursor)

        case .off:
            let cand = clampedCurrent + stepDir
            let valid = (cand >= 0 && cand < count) ? cand : nil
            return MediaShuffleStepResult(nextQueueIndex: valid, updatedOrder: shuffleOrder, updatedCursor: shuffleCursor)

        case .shuffle:
            let isValidDeck = shuffleOrder.count == count && Set(shuffleOrder).count == count
            var deck = isValidDeck ? shuffleOrder : buildShuffledOrder(count: count, anchorIndex: clampedCurrent, seed: seed)
            var cur = isValidDeck ? max(0, min(count - 1, shuffleCursor)) : 0
            if deck[cur] != clampedCurrent, let found = deck.firstIndex(of: clampedCurrent) {
                cur = found
            }

            if stepDir < 0 {
                if cur > 0 {
                    let prevCur = cur - 1
                    return MediaShuffleStepResult(nextQueueIndex: deck[prevCur], updatedOrder: deck, updatedCursor: prevCur)
                }
                return MediaShuffleStepResult(nextQueueIndex: deck[0], updatedOrder: deck, updatedCursor: 0)
            } else {
                if cur + 1 < count {
                    let nextCur = cur + 1
                    return MediaShuffleStepResult(nextQueueIndex: deck[nextCur], updatedOrder: deck, updatedCursor: nextCur)
                }
                // Completed full pass of all items -> reshuffle for next round without immediate repeat of last played track
                let nextSeed = seed.map { $0 &+ 0x9E37_79B9 }
                deck = buildShuffledOrder(count: count, anchorIndex: nil, seed: nextSeed)
                if count > 1 && deck.first == clampedCurrent {
                    deck.swapAt(0, count - 1)
                }
                return MediaShuffleStepResult(nextQueueIndex: deck[0], updatedOrder: deck, updatedCursor: 0)
            }
        }
    }
}
