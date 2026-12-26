import Foundation

public enum MediaSourceKind: String, Codable, CaseIterable, Sendable {
    case localFiles = "local_folder"
    case webDav = "web_dav"
    case smb = "smb"
    case emby = "emby"
    case jellyfin = "jellyfin"
    case cloudAlist = "cloud_alist"
    case aliyunDrive = "aliyun_drive"
    case baiduNetdisk = "baidu_netdisk"
    case oneDrive = "one_drive"
    case quarkDrive = "quark_drive"
    case tianyiCloud = "tianyi_cloud"
    case drive115 = "drive_115"
    case googleDrive = "google_drive"
    case dropbox = "dropbox"

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        let raw = (try? container.decode(String.self))?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if let exact = MediaSourceKind(rawValue: raw) {
            self = exact
            return
        }
        switch raw.lowercased() {
        case "local", "local_files", "localfiles", "local_device":
            self = .localFiles
        case "webdav", "web_dav":
            self = .webDav
        case "smb", "smb2", "smb3":
            self = .smb
        case "emby":
            self = .emby
        case "jellyfin":
            self = .jellyfin
        case "alist", "openlist", "cloud_alist":
            self = .cloudAlist
        case "aliyun", "alipan", "aliyundrive", "aliyun_drive":
            self = .aliyunDrive
        case "baidu", "baidupan", "baidunetdisk", "baidu_netdisk":
            self = .baiduNetdisk
        case "onedrive", "one_drive", "msgraph", "microsoft_onedrive":
            self = .oneDrive
        case "quark", "quarkdrive", "quark_drive":
            self = .quarkDrive
        case "tianyi", "tianyicloud", "tianyi_cloud", "cloud189", "189":
            self = .tianyiCloud
        case "115", "drive115", "drive_115", "pan115", "115drive":
            self = .drive115
        case "google", "gdrive", "googledrive", "google_drive":
            self = .googleDrive
        case "dropbox", "dbx":
            self = .dropbox
        default:
            // Preserve forward/backward compatibility instead of failing entire source list decode
            self = .webDav
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(rawValue)
    }

    public var label: String {
        switch self {
        case .localFiles: return "本机文件目录"
        case .webDav: return "WebDAV / 群晖 / 飞牛 / 极空间"
        case .smb: return "SMB2/SMB3 局域网 NAS"
        case .emby: return "Emby 媒体库"
        case .jellyfin: return "Jellyfin 媒体库"
        case .cloudAlist: return "主流网盘聚合（OpenList / AList）"
        case .aliyunDrive: return "阿里云盘（官方直连）"
        case .baiduNetdisk: return "百度网盘（官方直连）"
        case .oneDrive: return "OneDrive（官方直连）"
        case .quarkDrive: return "夸克网盘（直连 / WebDAV）"
        case .tianyiCloud: return "天翼云盘（官方直连）"
        case .drive115: return "115 网盘（官方直连）"
        case .googleDrive: return "Google Drive（官方直连）"
        case .dropbox: return "Dropbox（官方直连）"
        }
    }

    public var shortLabel: String {
        switch self {
        case .localFiles: return "本机"
        case .webDav: return "WebDAV"
        case .smb: return "SMB"
        case .emby: return "Emby"
        case .jellyfin: return "Jellyfin"
        case .cloudAlist: return "网盘聚合"
        case .aliyunDrive: return "阿里云盘"
        case .baiduNetdisk: return "百度网盘"
        case .oneDrive: return "OneDrive"
        case .quarkDrive: return "夸克网盘"
        case .tianyiCloud: return "天翼云盘"
        case .drive115: return "115网盘"
        case .googleDrive: return "Google Drive"
        case .dropbox: return "Dropbox"
        }
    }

    public var supportsDocCloudBrowse: Bool {
        true
    }

    public var isWebDavCompatible: Bool {
        switch self {
        case .webDav, .cloudAlist, .quarkDrive:
            return true
        default:
            return false
        }
    }
}

public struct MediaSourceConfig: Identifiable, Codable, Equatable, Sendable {
    public let id: String
    public var name: String
    public var kind: MediaSourceKind
    public var endpoint: String
    public var rootPath: String
    public var username: String
    public var secret: String
    public var tmdbApiKey: String
    public var itemCount: Int

    public init(
        id: String,
        name: String,
        kind: MediaSourceKind,
        endpoint: String,
        rootPath: String = "/Movies",
        username: String = "",
        secret: String = "",
        tmdbApiKey: String = "",
        itemCount: Int = 0
    ) {
        self.id = id
        self.name = name
        self.kind = kind
        self.endpoint = endpoint
        self.rootPath = rootPath
        self.username = username
        self.secret = secret
        self.tmdbApiKey = tmdbApiKey
        self.itemCount = itemCount
    }
}

public struct MediaPosterItem: Identifiable, Codable, Equatable, Sendable {
    public let id: String
    public let sourceId: String
    public let sourceKind: MediaSourceKind
    public var title: String
    public var mediaType: ScrapedMediaType
    public var assetKind: MediaAssetKind
    public var year: Int?
    public var rating: Double
    public var overview: String
    public var playURL: String
    public var fileName: String
    public var extensionName: String
    public var resolution: String
    public var hdrTag: String
    public var posterURL: String
    public var subtitleURL: String
    public var authHeader: String

    public init(
        id: String,
        sourceId: String,
        sourceKind: MediaSourceKind,
        title: String,
        mediaType: ScrapedMediaType,
        assetKind: MediaAssetKind,
        year: Int? = nil,
        rating: Double = 0,
        overview: String = "",
        playURL: String,
        fileName: String,
        extensionName: String,
        resolution: String = "",
        hdrTag: String = "",
        posterURL: String = "",
        subtitleURL: String = "",
        authHeader: String = ""
    ) {
        self.id = id
        self.sourceId = sourceId
        self.sourceKind = sourceKind
        self.title = title
        self.mediaType = mediaType
        self.assetKind = assetKind
        self.year = year
        self.rating = rating
        self.overview = overview
        self.playURL = playURL
        self.fileName = fileName
        self.extensionName = extensionName
        self.resolution = resolution
        self.hdrTag = hdrTag
        self.posterURL = posterURL
        self.subtitleURL = subtitleURL
        self.authHeader = authHeader
    }
}

public struct RemoteDirEntry: Equatable, Sendable {
    public let name: String
    public let path: String
    public let isDirectory: Bool
    public let assetKind: MediaAssetKind
}

public enum MediaSourceScraper {
    public static var presets: [MediaSourcePreset] { defaultMediaSourcePresets }

    public static func preset(for kind: MediaSourceKind) -> MediaSourcePreset? {
        defaultMediaSourcePresets.first { $0.kind == kind }
    }

    private static let safeIdRegex = try? NSRegularExpression(pattern: #"^[A-Za-z0-9_-]{1,128}$"#)
    private static let httpOriginRegex = try? NSRegularExpression(pattern: #"^https?://[^/]+"#, options: [.caseInsensitive])
    private static let maxXmlLength = 8 * 1024 * 1024

    public static func containsPathTraversal(_ raw: String) -> Bool {
        if raw.contains("\0") || raw.contains("\r") || raw.contains("\n") { return true }
        let lower = raw.lowercased()
        if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") { return true }
        let normalized = raw.replacingOccurrences(of: "\\", with: "/")
        return normalized.split(separator: "/").contains("..")
    }

    public static func isValidEmbyId(_ raw: String) -> Bool {
        guard !raw.isEmpty, let re = safeIdRegex else { return false }
        let range = NSRange(raw.startIndex..<raw.endIndex, in: raw)
        return re.firstMatch(in: raw, range: range) != nil
    }

    public static func normalizeSmbURL(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty || containsPathTraversal(trimmed) { return "" }
        let slashNorm = trimmed.replacingOccurrences(of: "\\", with: "/")
        let body: String
        if slashNorm.lowercased().hasPrefix("smb://") {
            body = String(slashNorm.dropFirst(6)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        } else {
            body = slashNorm.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        }
        let segments = body.split(separator: "/").map(String.init).filter { !$0.isEmpty }
        guard segments.count >= 2, !segments.contains(".."), !segments.contains(".") else { return "" }
        return "smb://\(segments.joined(separator: "/"))/"
    }

    public struct SmbTarget: Equatable, Sendable {
        public let url: String
        public let fileName: String
        public let isDirectMedia: Bool

        public init(url: String, fileName: String, isDirectMedia: Bool) {
            self.url = url
            self.fileName = fileName
            self.isDirectMedia = isDirectMedia
        }
    }

    public static func buildSmbTarget(endpoint: String, rootPath: String = "") -> SmbTarget? {
        let baseNorm = normalizeSmbURL(endpoint)
        guard !baseNorm.isEmpty else { return nil }
        let cleanRoot = rootPath.trimmingCharacters(in: .whitespacesAndNewlines)
        if !cleanRoot.isEmpty && containsPathTraversal(cleanRoot) { return nil }

        let baseBody = String(baseNorm.dropFirst(6)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        var segments = baseBody.split(separator: "/").map(String.init).filter { !$0.isEmpty }
        let extra = cleanRoot
            .replacingOccurrences(of: "\\", with: "/")
            .split(separator: "/")
            .map(String.init)
            .filter { !$0.isEmpty }
        if extra.contains("..") || extra.contains(".") { return nil }
        if !extra.isEmpty {
            let tailLower = segments.dropFirst().map { $0.lowercased() }
            let extraLower = extra.map { $0.lowercased() }
            if !(tailLower.count >= extraLower.count && Array(tailLower.suffix(extraLower.count)) == extraLower) {
                if let lastBase = segments.last?.lowercased(), let firstExtra = extra.first?.lowercased(), lastBase == firstExtra {
                    segments.append(contentsOf: extra.dropFirst())
                } else {
                    segments.append(contentsOf: extra)
                }
            }
        }
        guard segments.count >= 2, let lastSeg = segments.last else { return nil }
        if MediaFormatCatalog.isPlayableMedia(lastSeg) {
            return SmbTarget(
                url: "smb://\(segments.joined(separator: "/"))",
                fileName: lastSeg,
                isDirectMedia: true
            )
        }
        return SmbTarget(
            url: "smb://\(segments.joined(separator: "/"))/",
            fileName: "",
            isDirectMedia: false
        )
    }

    public static func buildWebDavURL(baseEndpoint: String, path: String, trailingSlash: Bool) -> URL? {
        let trimmed = baseEndpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !containsPathTraversal(path),
              var comps = URLComponents(string: trimmed),
              let scheme = comps.scheme?.lowercased(),
              scheme == "http" || scheme == "https",
              comps.host != nil else { return nil }
        let cleanSegments = path.replacingOccurrences(of: "\\", with: "/")
            .split(separator: "/")
            .map(String.init)
            .filter { !$0.isEmpty }
        guard !cleanSegments.contains(".."), !cleanSegments.contains(".") else { return nil }
        let joined = "/" + cleanSegments.joined(separator: "/")
        comps.path = trailingSlash ? (joined == "/" ? "/" : joined + "/") : joined
        comps.query = nil
        comps.fragment = nil
        return comps.url
    }

    public static func buildEmbyItemsURL(baseEndpoint: String, userId: String) -> String {
        guard isValidEmbyId(userId) else { return "" }
        let base = baseEndpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        return "\(base)/Users/\(userId)/Items?Recursive=true&IncludeItemTypes=Movie,Episode,Video,Audio&Fields=Overview,Path,ProductionYear,CommunityRating,MediaSources&Limit=300"
    }

    public static func buildEmbyStreamURL(baseEndpoint: String, itemId: String, isAudio: Bool, apiKey: String = "") -> String {
        guard isValidEmbyId(itemId) else { return "" }
        let base = baseEndpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let seg = isAudio ? "Audio" : "Videos"
        // Authenticate exclusively via X-Emby-Token request header (never leak api_key in URL/logs)
        return "\(base)/\(seg)/\(itemId)/stream?static=true"
    }

    public static func buildEmbyDownloadURL(baseEndpoint: String, itemId: String, apiKey: String = "") -> URL? {
        guard isValidEmbyId(itemId) else { return nil }
        let base = baseEndpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard var comps = URLComponents(string: "\(base)/Items/\(itemId)/Download"),
              let scheme = comps.scheme?.lowercased(),
              scheme == "http" || scheme == "https" else {
            return nil
        }
        let cleanKey = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        if !cleanKey.isEmpty {
            comps.queryItems = [URLQueryItem(name: "api_key", value: cleanKey)]
        }
        return comps.url
    }

    public static func buildEmbyDocBrowseURL(baseEndpoint: String, userId: String, parentId: String = "") -> URL? {
        guard isValidEmbyId(userId) else { return nil }
        let base = baseEndpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard var comps = URLComponents(string: "\(base)/Users/\(userId)/Items"),
              let scheme = comps.scheme?.lowercased(),
              scheme == "http" || scheme == "https" else {
            return nil
        }
        var items: [URLQueryItem] = [
            URLQueryItem(name: "Fields", value: "Path,MediaSources,DateCreated,Size"),
            URLQueryItem(name: "Limit", value: "200")
        ]
        if isValidEmbyId(parentId) {
            items.append(URLQueryItem(name: "ParentId", value: parentId))
        } else {
            items.append(URLQueryItem(name: "Recursive", value: "true"))
        }
        comps.queryItems = items
        return comps.url
    }

    public static func parseEmbyItemsJSON(_ data: Data, source: MediaSourceConfig) -> [MediaPosterItem] {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let items = root["Items"] as? [[String: Any]] else {
            return []
        }
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let cleanSecret = source.secret.trimmingCharacters(in: .whitespacesAndNewlines)
        let tokenHeader = cleanSecret.isEmpty ? "" : "X-Emby-Token:\(cleanSecret)"
        var out: [MediaPosterItem] = []
        for obj in items {
            guard let itemId = obj["Id"] as? String, isValidEmbyId(itemId) else { continue }
            let typeStr = (obj["Type"] as? String) ?? "Video"
            let isAudio = typeStr.caseInsensitiveCompare("Audio") == .orderedSame
            let rawPath = (obj["Path"] as? String) ?? (obj["Name"] as? String) ?? "media.mp4"
            let fname = MediaFormatCatalog.extractFileName(rawPath)
            let parsed = MediaFormatCatalog.parseMediaFilename(fname)
            let name = (obj["Name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            let title = name.isEmpty ? parsed.cleanTitle : name
            let streamUrl = buildEmbyStreamURL(baseEndpoint: base, itemId: itemId, isAudio: isAudio)
            if streamUrl.isEmpty { continue }
            let mediaType: ScrapedMediaType = {
                if isAudio { return .music }
                if typeStr.caseInsensitiveCompare("Movie") == .orderedSame { return .movie }
                if typeStr.caseInsensitiveCompare("Episode") == .orderedSame { return .tvEpisode }
                return parsed.mediaType
            }()
            let year = (obj["ProductionYear"] as? Int).flatMap { $0 > 1900 ? $0 : nil } ?? parsed.year
            let ratingRaw = (obj["CommunityRating"] as? Double) ?? 0.0
            let rating = ratingRaw.isFinite ? ratingRaw : 0.0
            let ext = MediaFormatCatalog.extractExtension(fname)
            out.append(MediaPosterItem(
                id: "\(source.id)_\(itemId)",
                sourceId: source.id,
                sourceKind: source.kind,
                title: title,
                mediaType: mediaType,
                assetKind: isAudio ? .audio : .video,
                year: year,
                rating: rating,
                overview: (obj["Overview"] as? String) ?? "",
                playURL: streamUrl,
                fileName: fname,
                extensionName: ext.isEmpty ? (isAudio ? "flac" : "mp4") : ext,
                resolution: parsed.resolution,
                hdrTag: parsed.hdrTag,
                posterURL: "\(base)/Items/\(itemId)/Images/Primary?maxWidth=500",
                authHeader: tokenHeader
            ))
        }
        return out
    }

    public static func parseWebDavPropfindXML(_ xml: String, rootPath: String) -> [RemoteDirEntry] {
        if xml.isEmpty || xml.utf8.count > maxXmlLength { return [] }
        let upperProbe = xml.prefix(4096).uppercased()
        if upperProbe.contains("<!DOCTYPE") || upperProbe.contains("<!ENTITY") {
            return []
        }
        guard let data = xml.data(using: .utf8) else { return [] }
        let cleanRoot = "/" + rootPath.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let delegate = WebDavXMLParserDelegate()
        let parser = XMLParser(data: data)
        parser.shouldProcessNamespaces = true
        parser.shouldResolveExternalEntities = false
        parser.delegate = delegate
        guard parser.parse() else { return [] }

        var out: [RemoteDirEntry] = []
        for raw in delegate.responses {
            let rawHref = raw.href.trimmingCharacters(in: .whitespacesAndNewlines)
            if rawHref.isEmpty { continue }
            let decoded = rawHref.removingPercentEncoding ?? rawHref
            if containsPathTraversal(decoded) { continue }
            let pathOnly: String
            if let re = httpOriginRegex {
                let nsRange = NSRange(decoded.startIndex..<decoded.endIndex, in: decoded)
                pathOnly = re.stringByReplacingMatches(in: decoded, range: nsRange, withTemplate: "")
            } else {
                pathOnly = decoded
            }
            let normPath = "/" + pathOnly.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            if normPath.lowercased() == cleanRoot.lowercased() || normPath == "/" { continue }
            let isDir = raw.isCollection || rawHref.hasSuffix("/")
            let name = MediaFormatCatalog.extractFileName(normPath)
            if name.isEmpty { continue }
            out.append(RemoteDirEntry(
                name: name,
                path: normPath,
                isDirectory: isDir,
                assetKind: isDir ? .unknown : MediaFormatCatalog.classifyAssetKind(name)
            ))
        }
        return out
    }

    private final class WebDavXMLParserDelegate: NSObject, XMLParserDelegate {
        struct RawResponse {
            var href: String = ""
            var isCollection: Bool = false
        }

        var responses: [RawResponse] = []
        private var current: RawResponse?
        private var capturingHref = false
        private var hrefBuffer = ""

        private func localName(_ elementName: String) -> String {
            if let idx = elementName.lastIndex(of: ":") {
                return String(elementName[elementName.index(after: idx)...]).lowercased()
            }
            return elementName.lowercased()
        }

        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            let name = localName(elementName)
            if name == "response" {
                current = RawResponse()
            } else if current != nil {
                if name == "href" {
                    capturingHref = true
                    hrefBuffer = ""
                } else if name == "collection" {
                    current?.isCollection = true
                }
            }
        }

        func parser(_ parser: XMLParser, foundCharacters string: String) {
            if capturingHref {
                hrefBuffer.append(string)
            }
        }

        func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName qName: String?) {
            let name = localName(elementName)
            if name == "href" && capturingHref {
                capturingHref = false
                if current?.href.isEmpty == true {
                    current?.href = hrefBuffer
                }
            } else if name == "response", let finished = current {
                responses.append(finished)
                current = nil
                capturingHref = false
                hrefBuffer = ""
            }
        }
    }
}
