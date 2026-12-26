import Foundation

public let pinShotFreePinLimit: Int = 5
public let pinShotMaxHistoryItems: Int = 1000

public enum AnnotationToolId: String, Codable, CaseIterable, Sendable {
    case select, rect, ellipse, arrow, line, pen, highlight, stepNumber, text, mosaic, blur, spotlight, ruler, loupe, eraser

    public var label: String {
        switch self {
        case .select: return "选择"
        case .rect: return "矩形"
        case .ellipse: return "椭圆"
        case .arrow: return "箭头"
        case .line: return "直线"
        case .pen: return "画笔"
        case .highlight: return "荧光笔"
        case .stepNumber: return "步骤"
        case .text: return "文字"
        case .mosaic: return "马赛克"
        case .blur: return "模糊"
        case .spotlight: return "聚光灯"
        case .ruler: return "标尺"
        case .loupe: return "放大镜"
        case .eraser: return "智能擦除"
        }
    }

    public var isPro: Bool {
        switch self {
        case .highlight, .stepNumber, .spotlight, .loupe: return true
        default: return false
        }
    }
}

public struct Vec2D: Codable, Equatable, Sendable {
    public var x: Double
    public var y: Double
    public init(x: Double, y: Double) { self.x = x; self.y = y }
}

public struct RectAreaInt: Codable, Equatable, Sendable {
    public var x: Int
    public var y: Int
    public var width: Int
    public var height: Int
    public init(x: Int, y: Int, width: Int, height: Int) {
        self.x = x; self.y = y; self.width = width; self.height = height
    }
}

public struct AnnotationItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var tool: AnnotationToolId
    public var colorHex: String
    public var strokeWidth: Double
    public var startX: Double
    public var startY: Double
    public var endX: Double
    public var endY: Double
    public var points: [Vec2D]
    public var text: String
    public var stepNumber: Int
    public var fontSize: Double
    public var backgroundColorHex: String
    public var filled: Bool
    public var mosaicBlockSize: Int
    public var blurRadius: Int

    public init(
        id: String = UUID().uuidString,
        tool: AnnotationToolId,
        colorHex: String = "#EF4444",
        strokeWidth: Double = 5,
        startX: Double = 0,
        startY: Double = 0,
        endX: Double = 0,
        endY: Double = 0,
        points: [Vec2D] = [],
        text: String = "",
        stepNumber: Int = 1,
        fontSize: Double = 26,
        backgroundColorHex: String = "transparent",
        filled: Bool = false,
        mosaicBlockSize: Int = 14,
        blurRadius: Int = 12
    ) {
        self.id = id; self.tool = tool; self.colorHex = colorHex; self.strokeWidth = strokeWidth
        self.startX = startX; self.startY = startY; self.endX = endX; self.endY = endY
        self.points = points; self.text = text; self.stepNumber = stepNumber; self.fontSize = fontSize
        self.backgroundColorHex = backgroundColorHex; self.filled = filled
        self.mosaicBlockSize = mosaicBlockSize; self.blurRadius = blurRadius
    }
}

public struct BeautifyPreset: Identifiable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var gradientStart: String
    public var gradientEnd: String
    public var angleDeg: Double
    public init(id: String, name: String, gradientStart: String, gradientEnd: String, angleDeg: Double) {
        self.id = id; self.name = name; self.gradientStart = gradientStart; self.gradientEnd = gradientEnd; self.angleDeg = angleDeg
    }
}

public let defaultBeautifyPresets: [BeautifyPreset] = [
    BeautifyPreset(id: "glacier_blue", name: "冰川蓝", gradientStart: "#38BDF8", gradientEnd: "#2563EB", angleDeg: 135),
    BeautifyPreset(id: "twilight_purple", name: "暮光紫", gradientStart: "#A855F7", gradientEnd: "#4F46E5", angleDeg: 135),
    BeautifyPreset(id: "mint_teal", name: "薄荷青", gradientStart: "#2DD4BF", gradientEnd: "#0D9488", angleDeg: 135),
    BeautifyPreset(id: "warm_sunset", name: "暖阳橙", gradientStart: "#FB923C", gradientEnd: "#F43F5E", angleDeg: 135),
    BeautifyPreset(id: "night_frost", name: "暗夜磨砂", gradientStart: "#1E293B", gradientEnd: "#0F172A", angleDeg: 145),
    BeautifyPreset(id: "minimal_white", name: "极简纯白", gradientStart: "#F8FAFC", gradientEnd: "#E2E8F0", angleDeg: 180)
]

public enum BeautifyAspectRatio: String, Codable, CaseIterable, Sendable {
    case auto = "auto"
    case r16x9 = "16:9"
    case r4x3 = "4:3"
    case r3x4 = "3:4"
    case r1x1 = "1:1"

    public var label: String {
        self == .auto ? "自适应" : rawValue
    }

    public var ratio: Double? {
        switch self {
        case .auto: return nil
        case .r16x9: return 16.0 / 9.0
        case .r4x3: return 4.0 / 3.0
        case .r3x4: return 3.0 / 4.0
        case .r1x1: return 1.0
        }
    }
}

public struct WatermarkConfig: Codable, Equatable, Sendable {
    public var enabled: Bool = false
    public var text: String = ""
    public var opacity: Double = 0.28
    public var position: String = "tile"
    public var fontSizePx: Double = 22
    public var includeTimestamp: Bool = false
    public init() {}
}

public struct BeautifyConfig: Codable, Equatable, Sendable {
    public var enabled: Bool = false
    public var presetId: String = "glacier_blue"
    public var paddingPx: Int = 48
    public var cornerRadiusPx: Int = 18
    public var shadowBlurPx: Int = 26
    public var showWindowChrome: Bool = false
    public var gradientStart: String = "#38BDF8"
    public var gradientEnd: String = "#2563EB"
    public var angleDeg: Double = 135
    public var aspectRatio: BeautifyAspectRatio = .auto
    public var autoEdgeGradient: Bool = false
    public var watermark: WatermarkConfig = WatermarkConfig()
    public init() {}
}

public enum CropAspectPreset: String, Codable, CaseIterable, Sendable {
    case free, original, r1x1, r4x3, r3x2, r16x9, r9x16, r3x4, r2x3

    public var label: String {
        switch self {
        case .free: return "自由裁剪"
        case .original: return "原图比例"
        case .r1x1: return "1:1 头像"
        case .r4x3: return "4:3 常规"
        case .r3x2: return "3:2 相机"
        case .r16x9: return "16:9 宽屏"
        case .r9x16: return "9:16 竖屏"
        case .r3x4: return "3:4 笔记"
        case .r2x3: return "2:3 证件"
        }
    }

    public var ratio: Double? {
        switch self {
        case .free, .original: return nil
        case .r1x1: return 1.0
        case .r4x3: return 4.0 / 3.0
        case .r3x2: return 3.0 / 2.0
        case .r16x9: return 16.0 / 9.0
        case .r9x16: return 9.0 / 16.0
        case .r3x4: return 3.0 / 4.0
        case .r2x3: return 2.0 / 3.0
        }
    }
}

public struct NormalizedCropRect: Codable, Equatable, Sendable {
    public var x: Double = 0
    public var y: Double = 0
    public var w: Double = 1
    public var h: Double = 1
    public init(x: Double = 0, y: Double = 0, w: Double = 1, h: Double = 1) {
        self.x = x; self.y = y; self.w = w; self.h = h
    }
}

public struct PhotoAdjustments: Codable, Equatable, Sendable {
    public var exposure: Double = 0
    public var brightness: Double = 0
    public var contrast: Double = 0
    public var saturation: Double = 0
    public var temperature: Double = 0
    public var tint: Double = 0
    public var highlights: Double = 0
    public var shadows: Double = 0
    public var sharpen: Double = 0
    public var vignette: Double = 0
    public var blur: Double = 0
    public var grayscale: Double = 0
    public var sepia: Double = 0

    public init(
        exposure: Double = 0, brightness: Double = 0, contrast: Double = 0, saturation: Double = 0,
        temperature: Double = 0, tint: Double = 0, highlights: Double = 0, shadows: Double = 0,
        sharpen: Double = 0, vignette: Double = 0, blur: Double = 0, grayscale: Double = 0, sepia: Double = 0
    ) {
        self.exposure = exposure; self.brightness = brightness; self.contrast = contrast
        self.saturation = saturation; self.temperature = temperature; self.tint = tint
        self.highlights = highlights; self.shadows = shadows; self.sharpen = sharpen
        self.vignette = vignette; self.blur = blur; self.grayscale = grayscale; self.sepia = sepia
    }
}

public struct PhotoFilterPreset: Identifiable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var adjustments: PhotoAdjustments
    public init(id: String, name: String, adjustments: PhotoAdjustments) {
        self.id = id; self.name = name; self.adjustments = adjustments
    }
}

public let photoFilterPresets: [PhotoFilterPreset] = [
    PhotoFilterPreset(id: "none", name: "原图", adjustments: PhotoAdjustments()),
    PhotoFilterPreset(id: "vivid", name: "通透增强", adjustments: PhotoAdjustments(exposure: 8, contrast: 14, saturation: 22, shadows: 10, sharpen: 18)),
    PhotoFilterPreset(id: "fresh", name: "日系清新", adjustments: PhotoAdjustments(exposure: 12, brightness: 6, contrast: -8, saturation: -10, temperature: -16, shadows: 18)),
    PhotoFilterPreset(id: "fuji", name: "胶片经典", adjustments: PhotoAdjustments(contrast: 12, saturation: 8, temperature: -8, tint: -12, shadows: 12, vignette: 18)),
    PhotoFilterPreset(id: "sunset", name: "温暖夕阳", adjustments: PhotoAdjustments(exposure: 6, contrast: 10, saturation: 18, temperature: 34, tint: 8, vignette: 20)),
    PhotoFilterPreset(id: "teal_orange", name: "青橙电影", adjustments: PhotoAdjustments(contrast: 20, saturation: 14, temperature: 14, tint: -14, shadows: -10, vignette: 26)),
    PhotoFilterPreset(id: "mono", name: "极简黑白", adjustments: PhotoAdjustments(contrast: 16, sharpen: 12, grayscale: 1)),
    PhotoFilterPreset(id: "noir", name: "高反差黑白", adjustments: PhotoAdjustments(exposure: -6, contrast: 42, shadows: -18, sharpen: 20, vignette: 35, grayscale: 1)),
    PhotoFilterPreset(id: "vintage", name: "复古怀旧", adjustments: PhotoAdjustments(contrast: -6, saturation: -18, temperature: 22, vignette: 30, sepia: 0.42)),
    PhotoFilterPreset(id: "cool_tech", name: "冷调科技", adjustments: PhotoAdjustments(contrast: 18, saturation: 6, temperature: -28, tint: 6, sharpen: 14)),
    PhotoFilterPreset(id: "soft_portrait", name: "柔和人像", adjustments: PhotoAdjustments(exposure: 10, contrast: -10, saturation: 4, temperature: 10, highlights: -12, shadows: 22)),
    PhotoFilterPreset(id: "night_lift", name: "夜景提亮", adjustments: PhotoAdjustments(exposure: 22, contrast: 12, highlights: -16, shadows: 42, sharpen: 16))
]

public struct OcrTextBlock: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var text: String
    public var bounds: RectAreaInt
    public var confidence: Double
    public init(id: String, text: String, bounds: RectAreaInt, confidence: Double = 0.95) {
        self.id = id; self.text = text; self.bounds = bounds; self.confidence = confidence
    }
}

public struct OcrResultData: Codable, Equatable, Sendable {
    public var sourceWidth: Int
    public var sourceHeight: Int
    public var fullText: String
    public var blocks: [OcrTextBlock]
    public var elapsedMs: Int64
    public var engineName: String
    public init(sourceWidth: Int, sourceHeight: Int, fullText: String, blocks: [OcrTextBlock], elapsedMs: Int64, engineName: String = "端侧离线识字引擎") {
        self.sourceWidth = sourceWidth; self.sourceHeight = sourceHeight; self.fullText = fullText
        self.blocks = blocks; self.elapsedMs = elapsedMs; self.engineName = engineName
    }
}

public enum PiiCategory: String, Codable, CaseIterable, Sendable {
    case phone, idCard, bankCard, email, ipv4, apiToken, amount
    public var label: String {
        switch self {
        case .phone: return "手机号"
        case .idCard: return "身份证号"
        case .bankCard: return "银行卡号"
        case .email: return "邮箱"
        case .ipv4: return "IP地址"
        case .apiToken: return "API密钥"
        case .amount: return "金额"
        }
    }
}

public struct PiiMatchItem: Identifiable, Equatable, Sendable {
    public var id: String
    public var category: PiiCategory
    public var maskedPreview: String
    public var rect: RectAreaInt
    public var confidence: Double
    public init(id: String = UUID().uuidString, category: PiiCategory, maskedPreview: String, rect: RectAreaInt, confidence: Double) {
        self.id = id; self.category = category; self.maskedPreview = maskedPreview; self.rect = rect; self.confidence = confidence
    }
}

public enum QrPayloadKind: String, Codable, Sendable {
    case url, wifi, email, phone, text
    public var label: String {
        switch self {
        case .url: return "网页链接"
        case .wifi: return "Wi-Fi 网络"
        case .email: return "电子邮箱"
        case .phone: return "电话号码"
        case .text: return "纯文本"
        }
    }
}

public struct QrDecodedItem: Identifiable, Equatable, Sendable {
    public var id: String
    public var rawValue: String
    public var kind: QrPayloadKind
    public var scanTypeLabel: String
    public var displayTitle: String
    public var wifiSsid: String
    public var wifiPassword: String
    public var safeHttpUrl: String
    public init(id: String = UUID().uuidString, rawValue: String, kind: QrPayloadKind, scanTypeLabel: String, displayTitle: String, wifiSsid: String = "", wifiPassword: String = "", safeHttpUrl: String = "") {
        self.id = id; self.rawValue = rawValue; self.kind = kind; self.scanTypeLabel = scanTypeLabel
        self.displayTitle = displayTitle; self.wifiSsid = wifiSsid; self.wifiPassword = wifiPassword; self.safeHttpUrl = safeHttpUrl
    }
}

public enum ColorCopyFormat: String, Codable, CaseIterable, Sendable {
    case hex, hexNoHash, rgb, hsl, tailwind
    public var label: String {
        switch self {
        case .hex: return "HEX"
        case .hexNoHash: return "无#"
        case .rgb: return "RGB"
        case .hsl: return "HSL"
        case .tailwind: return "Tailwind"
        }
    }
}

public struct ColorSwatchItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var hex: String
    public var rgb: String
    public var hsl: String
    public var tailwind: String
    public var createdAtMs: Int64
    public init(id: String, hex: String, rgb: String, hsl: String, tailwind: String, createdAtMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) {
        self.id = id; self.hex = hex; self.rgb = rgb; self.hsl = hsl; self.tailwind = tailwind; self.createdAtMs = createdAtMs
    }
}

public enum ClipboardItemKind: String, Codable, CaseIterable, Sendable {
    case text, image, color, link, code
    public var label: String {
        switch self {
        case .text: return "文本"
        case .image: return "图片"
        case .color: return "色值"
        case .link: return "链接"
        case .code: return "代码"
        }
    }
}

public enum ClipboardTextTransform: String, Codable, CaseIterable, Sendable {
    case plainText, pdfMergeLines, jsonPretty, jsonMinify, removeEmptyLines, uppercase, lowercase, base64Decode, base64Encode, timestampConvert
    public var label: String {
        switch self {
        case .plainText: return "纯文本清理"
        case .pdfMergeLines: return "PDF合并断行"
        case .jsonPretty: return "JSON格式化"
        case .jsonMinify: return "JSON压缩"
        case .removeEmptyLines: return "去空行"
        case .uppercase: return "转大写"
        case .lowercase: return "转小写"
        case .base64Decode: return "Base64解码"
        case .base64Encode: return "Base64编码"
        case .timestampConvert: return "时间戳转换"
        }
    }
}

public struct ClipboardEntryItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var kind: ClipboardItemKind
    public var contentHash: String
    public var textContent: String
    public var previewText: String
    public var colorHex: String
    public var isSensitive: Bool
    public var sensitiveLabel: String
    public var expiresAtMs: Int64
    public var pinned: Bool
    public var note: String
    public var createdAtMs: Int64
    public var copyCount: Int

    public init(
        id: String, kind: ClipboardItemKind, contentHash: String, textContent: String, previewText: String,
        colorHex: String = "", isSensitive: Bool = false, sensitiveLabel: String = "", expiresAtMs: Int64 = 0,
        pinned: Bool = false, note: String = "", createdAtMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000), copyCount: Int = 1
    ) {
        self.id = id; self.kind = kind; self.contentHash = contentHash; self.textContent = textContent
        self.previewText = previewText; self.colorHex = colorHex; self.isSensitive = isSensitive
        self.sensitiveLabel = sensitiveLabel; self.expiresAtMs = expiresAtMs; self.pinned = pinned
        self.note = note; self.createdAtMs = createdAtMs; self.copyCount = copyCount
    }
}

public struct PinGroupItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var visible: Bool
    public var createdAtMs: Int64
    public init(id: String, name: String, visible: Bool = true, createdAtMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) {
        self.id = id; self.name = name; self.visible = visible; self.createdAtMs = createdAtMs
    }
}

public struct PinCardItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var title: String
    public var imagePath: String
    public var isTextCard: Bool
    public var cardText: String
    public var groupId: String
    public var opacity: Double
    public var rotationDeg: Int
    public var flipHorizontal: Bool
    public var flipVertical: Bool
    public var locked: Bool
    public var createdAtMs: Int64

    public init(
        id: String = UUID().uuidString, title: String, imagePath: String = "", isTextCard: Bool = false,
        cardText: String = "", groupId: String = "default", opacity: Double = 1.0, rotationDeg: Int = 0,
        flipHorizontal: Bool = false, flipVertical: Bool = false, locked: Bool = false,
        createdAtMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)
    ) {
        self.id = id; self.title = title; self.imagePath = imagePath; self.isTextCard = isTextCard
        self.cardText = cardText; self.groupId = groupId; self.opacity = opacity; self.rotationDeg = rotationDeg
        self.flipHorizontal = flipHorizontal; self.flipVertical = flipVertical; self.locked = locked
        self.createdAtMs = createdAtMs
    }
}

public enum HistoryItemKind: String, Codable, CaseIterable, Sendable {
    case screenshot, annotated, photoEdit, stitch, video, gif, pdf, sopGuide
    public var label: String {
        switch self {
        case .screenshot: return "截图"
        case .annotated: return "标注"
        case .photoEdit: return "精修"
        case .stitch: return "长图"
        case .video: return "录屏"
        case .gif: return "GIF"
        case .pdf: return "PDF"
        case .sopGuide: return "操作手册"
        }
    }
}

public struct HistoryRecordItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var kind: HistoryItemKind
    public var title: String
    public var filePath: String
    public var baseImagePath: String
    public var annotationsJson: String
    public var width: Int
    public var height: Int
    public var fileSizeBytes: Int64
    public var starred: Bool
    public var ocrText: String
    public var uploadedUrl: String
    public var createdAtMs: Int64

    public init(
        id: String = UUID().uuidString, kind: HistoryItemKind, title: String, filePath: String,
        baseImagePath: String = "", annotationsJson: String = "", width: Int = 0, height: Int = 0,
        fileSizeBytes: Int64 = 0, starred: Bool = false, ocrText: String = "", uploadedUrl: String = "",
        createdAtMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)
    ) {
        self.id = id; self.kind = kind; self.title = title; self.filePath = filePath
        self.baseImagePath = baseImagePath; self.annotationsJson = annotationsJson; self.width = width
        self.height = height; self.fileSizeBytes = fileSizeBytes; self.starred = starred
        self.ocrText = ocrText; self.uploadedUrl = uploadedUrl; self.createdAtMs = createdAtMs
    }
}

public struct StagingShelfItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var kind: String
    public var title: String
    public var previewText: String
    public var filePath: String
    public var historyId: String
    public init(id: String = UUID().uuidString, kind: String = "image", title: String, previewText: String = "", filePath: String = "", historyId: String = "") {
        self.id = id; self.kind = kind; self.title = title; self.previewText = previewText; self.filePath = filePath; self.historyId = historyId
    }
}

public enum ImageUploadProvider: String, Codable, CaseIterable, Sendable {
    case none, webdav, s3Compatible, customHttp
    public var label: String {
        switch self {
        case .none: return "未启用"
        case .webdav: return "WebDAV / NAS"
        case .s3Compatible: return "S3 兼容对象存储"
        case .customHttp: return "自定义 HTTP"
        }
    }
}

public enum UploadLinkFormat: String, Codable, CaseIterable, Sendable {
    case markdown, html, url
    public var label: String {
        switch self {
        case .markdown: return "Markdown"
        case .html: return "HTML"
        case .url: return "纯链接"
        }
    }
}

public struct CloudUploadConfig: Codable, Equatable, Sendable {
    public var enabled: Bool = false
    public var provider: ImageUploadProvider = .webdav
    public var presetId: String = "synology_nas"
    public var endpoint: String = ""
    public var bucket: String = ""
    public var region: String = "auto"
    public var pathPrefix: String = "PinShot"
    public var accessKeyOrUser: String = ""
    public var secretKeyOrPass: String = ""
    public var publicBaseUrl: String = ""
    public var customFormField: String = "file"
    public var customResponsePath: String = "data.url"
    public var customHeaderName: String = "Authorization"
    public var pathStyle: Bool = true
    public var linkFormat: UploadLinkFormat = .markdown
    public init() {}
}

public enum ExportImageFormat: String, Codable, CaseIterable, Sendable {
    case png, jpeg
    public var ext: String { self == .png ? "png" : "jpg" }
    public var mime: String { self == .png ? "image/png" : "image/jpeg" }
    public var label: String { self == .png ? "PNG 无损" : "JPEG 通用" }
}

public struct StudioAppPreferences: Codable, Equatable, Sendable {
    public var exportFormat: ExportImageFormat = .png
    public var jpegQuality: Int = 92
    public var filenameTemplate: String = "PinShot_{type}_{yyyyMMdd}_{HHmmss}"
    public var filenameSeq: Int = 1
    public var clipboardAutoBurnSec: Int = 300
    public var teleprompterSpeed: Double = 48
    public var teleprompterFontPt: Int = 26
    public var teleprompterMirror: Bool = false
    public init() {}
}

public struct MediaSourcePreset: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var kind: MediaSourceKind
    public var category: String
    public var endpointDefault: String
    public var endpointPlaceholder: String
    public var rootPathDefault: String
    public var accountLabel: String
    public var secretLabel: String
    public var hint: String
    public var supportsDocHub: Bool

    public init(
        id: String,
        name: String,
        kind: MediaSourceKind,
        category: String,
        endpointDefault: String,
        endpointPlaceholder: String,
        rootPathDefault: String,
        accountLabel: String,
        secretLabel: String,
        hint: String,
        supportsDocHub: Bool = true
    ) {
        self.id = id
        self.name = name
        self.kind = kind
        self.category = category
        self.endpointDefault = endpointDefault
        self.endpointPlaceholder = endpointPlaceholder
        self.rootPathDefault = rootPathDefault
        self.accountLabel = accountLabel
        self.secretLabel = secretLabel
        self.hint = hint
        self.supportsDocHub = supportsDocHub
    }
}

public let defaultMediaSourcePresets: [MediaSourcePreset] = [
    MediaSourcePreset(
        id: "aliyun_drive",
        name: "阿里云盘（官方直连）",
        kind: .aliyunDrive,
        category: "主流网盘",
        endpointDefault: "https://openapi.alipan.com",
        endpointPlaceholder: "https://openapi.alipan.com",
        rootPathDefault: "/",
        accountLabel: "云盘空间 ID（留空自动识别）",
        secretLabel: "访问令牌 (Access Token)",
        hint: "填写阿里云盘访问令牌后，可直接浏览目录、下载文档转换为 Word/Excel/PPT 并一键上传扫描件；令牌由系统安全加密保存。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "baidu_netdisk",
        name: "百度网盘（官方直连）",
        kind: .baiduNetdisk,
        category: "主流网盘",
        endpointDefault: "https://pan.baidu.com",
        endpointPlaceholder: "https://pan.baidu.com",
        rootPathDefault: "/",
        accountLabel: "账号备注（可留空）",
        secretLabel: "访问令牌 (Access Token)",
        hint: "支持 OAuth 2.0 安全授权自动续期或填写访问令牌，直连浏览云端目录、下载文档互转并双向同步 /PinShot-DocVault/ 文档库。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "one_drive",
        name: "OneDrive（官方直连）",
        kind: .oneDrive,
        category: "主流网盘",
        endpointDefault: "https://graph.microsoft.com/v1.0",
        endpointPlaceholder: "https://graph.microsoft.com/v1.0",
        rootPathDefault: "/",
        accountLabel: "客户端应用 ID（选填，用于自动续期）",
        secretLabel: "访问令牌 (Access Token)",
        hint: "支持 OAuth 2.0 安全授权自动续期，直连浏览 OneDrive 云端目录、在线转换文档并一键双向同步 /PinShot-DocVault/ 文档库。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "quark_drive",
        name: "夸克网盘（直连 / WebDAV）",
        kind: .quarkDrive,
        category: "主流网盘",
        endpointDefault: "https://drive-pc.quark.cn",
        endpointPlaceholder: "https://drive-pc.quark.cn 或 WebDAV 桥接地址",
        rootPathDefault: "/",
        accountLabel: "客户端应用 ID / 用户名（选填）",
        secretLabel: "访问令牌 / Cookie 或桥接密码",
        hint: "支持夸克网盘 REST API 直连与 OAuth 授权，也兼容 OpenList / AList WebDAV 桥接浏览、下载转换与回传。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "tianyi_cloud",
        name: "天翼云盘（官方直连）",
        kind: .tianyiCloud,
        category: "主流网盘",
        endpointDefault: "https://api.cloud.189.cn",
        endpointPlaceholder: "https://api.cloud.189.cn",
        rootPathDefault: "/",
        accountLabel: "应用 AppKey / 账号备注（选填）",
        secretLabel: "访问令牌 (Access Token)",
        hint: "支持天翼云盘 OAuth 2.0 授权与 REST 目录浏览，一键下载云端文档进行格式互转并回传成品。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "drive_115",
        name: "115 网盘（官方直连）",
        kind: .drive115,
        category: "主流网盘",
        endpointDefault: "https://proapi.115.com",
        endpointPlaceholder: "https://proapi.115.com",
        rootPathDefault: "/",
        accountLabel: "应用 Client ID（选填）",
        secretLabel: "访问令牌 (Access Token)",
        hint: "支持 115 开放平台 OAuth 2.0 安全授权，直接浏览目录、拉取直链下载并同步转换文档。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "google_drive",
        name: "Google Drive（官方直连）",
        kind: .googleDrive,
        category: "国际网盘",
        endpointDefault: "https://www.googleapis.com/drive/v3",
        endpointPlaceholder: "https://www.googleapis.com/drive/v3",
        rootPathDefault: "/",
        accountLabel: "OAuth Client ID（选填，用于自动续期）",
        secretLabel: "访问令牌 (Access Token)",
        hint: "支持 Google OAuth 2.0 PKCE 授权与 Drive v3 API 直连，直接浏览文件、下载转换并回传云端。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "dropbox",
        name: "Dropbox（官方直连）",
        kind: .dropbox,
        category: "国际网盘",
        endpointDefault: "https://api.dropboxapi.com/2",
        endpointPlaceholder: "https://api.dropboxapi.com/2",
        rootPathDefault: "/",
        accountLabel: "App Key（选填，用于自动续期）",
        secretLabel: "访问令牌 (Access Token)",
        hint: "支持 Dropbox OAuth 2.0 PKCE 授权与 API v2 目录浏览、直链下载及文件回传。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "webdav_nas",
        name: "NAS WebDAV（群晖 / 飞牛 / 极空间 / 坚果云）",
        kind: .webDav,
        category: "NAS / 私有云",
        endpointDefault: "",
        endpointPlaceholder: "https://nas.example.com:5006 或 https://dav.jianguoyun.com/dav",
        rootPathDefault: "/",
        accountLabel: "WebDAV 用户名",
        secretLabel: "密码 / 应用专用密码",
        hint: "兼容群晖 DSM、飞牛 fnOS、威联通、极空间、坚果云与 Nextcloud，支持文档双向同步与在线转换。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "smb_lan",
        name: "SMB2/SMB3 局域网共享",
        kind: .smb,
        category: "NAS / 局域网",
        endpointDefault: "",
        endpointPlaceholder: "smb://192.168.1.10/Documents",
        rootPathDefault: "/",
        accountLabel: "SMB 用户名（可留空）",
        secretLabel: "SMB 密码",
        hint: "局域网共享支持影音直连；移动端文档可通过系统「文件」App 挂载 SMB 共享后直接导入转换，或在 NAS 开启 WebDAV 直连。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "cloud_alist",
        name: "多网盘聚合（OpenList / AList）",
        kind: .cloudAlist,
        category: "主流网盘",
        endpointDefault: "",
        endpointPlaceholder: "http://192.168.1.10:5244/dav",
        rootPathDefault: "/",
        accountLabel: "聚合服务用户名",
        secretLabel: "聚合服务密码",
        hint: "一站式接入 OpenList / AList 挂载的阿里云盘、百度网盘、夸克网盘、115 与天翼云盘目录。",
        supportsDocHub: true
    ),
    MediaSourcePreset(
        id: "local_files",
        name: "本机文档目录",
        kind: .localFiles,
        category: "本机存储",
        endpointDefault: "",
        endpointPlaceholder: "本机应用文档目录（无需填写地址）",
        rootPathDefault: "/",
        accountLabel: "",
        secretLabel: "",
        hint: "直接浏览和管理本机文档目录中的 PDF、Word、Excel 与扫描归档文件。",
        supportsDocHub: true
    )
]
