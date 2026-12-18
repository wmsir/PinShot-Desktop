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
}
