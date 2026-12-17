import Foundation

public enum MediaSourceKind: String, Codable, CaseIterable, Sendable {
    case localFiles = "local_folder"
    case webDav = "web_dav"
    case smb = "smb"
    case emby = "emby"
    case jellyfin = "jellyfin"
    case cloudAlist = "cloud_alist"

    public var label: String {
        switch self {
        case .localFiles: return "iPhone/iPad 本机文件"
        case .webDav: return "WebDAV / 群晖 / 飞牛 / 极空间"
        case .smb: return "SMB2/SMB3 局域网 NAS"
        case .emby: return "Emby 媒体库"
        case .jellyfin: return "Jellyfin 媒体库"
        case .cloudAlist: return "主流网盘聚合（OpenList / AList）"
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
    public static func normalizeSmbURL(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "\\", with: "/")
        if trimmed.isEmpty || trimmed.contains("..") { return "" }
        let body: String
        if trimmed.lowercased().hasPrefix("smb://") {
            body = String(trimmed.dropFirst(6)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        } else {
            body = trimmed.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        }
        let segments = body.split(separator: "/").map(String.init).filter { !$0.isEmpty }
        guard segments.count >= 2 else { return "" }
        return "smb://\(segments.joined(separator: "/"))/"
    }

    public static func buildEmbyStreamURL(baseEndpoint: String, itemId: String, isAudio: Bool, apiKey: String) -> String {
        let base = baseEndpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let seg = isAudio ? "Audio" : "Videos"
        let encodedKey = apiKey.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? apiKey
        return "\(base)/\(seg)/\(itemId)/stream?static=true&api_key=\(encodedKey)"
    }

    public static func parseWebDavPropfindXML(_ xml: String, rootPath: String) -> [RemoteDirEntry] {
        let cleanRoot = "/" + rootPath.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard let respRe = try? NSRegularExpression(pattern: #"<(?:\w+:)?response\b[^>]*>(.*?)</(?:\w+:)?response>"#, options: [.caseInsensitive, .dotMatchesLineSeparators]),
              let hrefRe = try? NSRegularExpression(pattern: #"<(?:\w+:)?href[^>]*>(.*?)</(?:\w+:)?href>"#, options: [.caseInsensitive, .dotMatchesLineSeparators]) else {
            return []
        }
        let matches = respRe.matches(in: xml, range: NSRange(xml.startIndex..<xml.endIndex, in: xml))
        var out: [RemoteDirEntry] = []
        for m in matches {
            guard let br = Range(m.range(at: 1), in: xml) else { continue }
            let block = String(xml[br])
            guard let hm = hrefRe.firstMatch(in: block, range: NSRange(block.startIndex..<block.endIndex, in: block)),
                  let hr = Range(hm.range(at: 1), in: block) else { continue }
            let rawHref = String(block[hr]).trimmingCharacters(in: .whitespacesAndNewlines)
            let decoded = rawHref.removingPercentEncoding ?? rawHref
            let pathOnly = decoded.replacingOccurrences(of: #"^https?://[^/]+"#, with: "", options: [.regularExpression, .caseInsensitive])
            let normPath = "/" + pathOnly.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            if normPath.lowercased() == cleanRoot.lowercased() || normPath == "/" { continue }
            let isDir = block.range(of: #"<(?:\w+:)?collection\b"#, options: [.regularExpression, .caseInsensitive]) != nil || rawHref.hasSuffix("/")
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
}
