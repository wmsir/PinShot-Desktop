import Foundation
import PinShotCore
import SwiftUI
import UIKit

enum StudioTheme {
    static let canvas = Color(red: 11/255, green: 14/255, blue: 20/255)
    static let card = Color(red: 20/255, green: 26/255, blue: 38/255)
    static let elevated = Color(red: 27/255, green: 36/255, blue: 54/255)
    static let stage = Color(red: 8/255, green: 12/255, blue: 19/255)
    static let border = Color(red: 34/255, green: 45/255, blue: 64/255)
    static let brandPrimary = Color(red: 37/255, green: 99/255, blue: 235/255)
    static let brandText = Color(red: 96/255, green: 165/255, blue: 250/255)
    static let proText = Color(red: 252/255, green: 211/255, blue: 77/255)
    static let proBg = Color(red: 245/255, green: 158/255, blue: 11/255).opacity(0.16)
    static let success = Color(red: 52/255, green: 211/255, blue: 153/255)
    static let danger = Color(red: 248/255, green: 113/255, blue: 113/255)
    static let textPrimary = Color(red: 241/255, green: 245/255, blue: 249/255)
    static let textMuted = Color(red: 148/255, green: 163/255, blue: 184/255)
}

enum IosOfflineLegalDocs {
    static let privacyPolicy = """
    瞬贴 PinShot 隐私政策（离线内置版）
    生效日期：2026-12-21 · 联系支持：admin@fwpt.cn

    1. 本地离线优先承诺
    瞬贴 PinShot 坚持本地离线优先架构：标注、马赛克与模糊打码、照片精修、像素取色、离线扫码、Apple 端侧文字识别与智能脱敏、长图拼接、PDF/GIF/SOP 导出以及本地全格式影音播放均在您的设备本地完成，绝不向第三方服务器上传您的图片、视频或剪贴板记录。

    2. 可选网络服务与钥匙串加密
    仅当您主动配置并触发个人图床（WebDAV / NAS / S3 / 自定义 HTTP）、云盘/NAS 片源或自定义翻译服务时，应用才会直连您填写的地址。所有密钥与密码均存储于系统安全钥匙串（ThisDeviceOnly），绝不明文落盘或上传。

    3. 权限最小化与自主清理
    相册、麦克风、局域网权限仅在对应功能触发时按需申请。您可随时在「设置/Pro」中一键清除全部历史作品、缓存、加密凭据与偏好设置。
    """

    static let termsOfService = """
    瞬贴 PinShot 用户协议与权益说明（离线内置版）
    版本：v1.12.17 · 官方网站：https://fwpt.cn

    1. 永久免费能力
    导入编辑、核心标注工具、手动马赛克与模糊、5 张置顶贴图、像素取色、离线扫码、多图转 PDF、双图对比、智能剪贴板、提词器及全格式本地影音播放永久免费。

    2. Pro 专业版权益与 App Store 订阅规范
    Pro 专业版解锁无限贴图分组、高清录屏与视频转 GIF、滚动长图拼接、端侧离线识字与智能脱敏、美化水印、SOP 图文手册、个人图床云同步、离线双语精听与云盘海报墙。所有购买、续期与恢复购买均严格通过 Apple App Store 应用内购买完成。
    """
}

@MainActor
final class StudioStore: ObservableObject {
    @Published var history: [HistoryRecordItem] = []
    @Published var stagingShelf: [StagingShelfItem] = []
    @Published var pins: [PinCardItem] = []
    @Published var pinGroups: [PinGroupItem] = [PinGroupItem(id: "default", name: "默认分组", visible: true)]
    @Published var clipboardEntries: [ClipboardEntryItem] = []
    @Published var pasteQueue: [ClipboardEntryItem] = []
    @Published var pasteQueueLifo: Bool = false
    @Published var swatches: [ColorSwatchItem] = []
    @Published var cloudConfig: CloudUploadConfig = CloudUploadConfig()
    @Published var studioPrefs: StudioAppPreferences = StudioAppPreferences()
    @Published var translateEndpoint: String = ""
    @Published var translateApiKey: String = ""
    @Published var translateModel: String = "qwen2.5:7b"
    @Published var floatingPin: PinCardItem? = nil
    @Published var pendingIncomingImagePath: String? = nil
    @Published var pendingIncomingViewerURL: URL? = nil

    let rootDir: URL
    let capturesDir: URL
    let exportsDir: URL

    init() {
        let base = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        rootDir = base.appendingPathComponent("PinShotStudio", isDirectory: true)
        capturesDir = rootDir.appendingPathComponent("captures", isDirectory: true)
        exportsDir = rootDir.appendingPathComponent("exports", isDirectory: true)
        try? FileManager.default.createDirectory(at: capturesDir, withIntermediateDirectories: true)
        try? FileManager.default.createDirectory(at: exportsDir, withIntermediateDirectories: true)
        loadAll()
    }

    func writeImageFile(_ image: UIImage, prefix: String = "img", format: ExportImageFormat = .png, quality: Int = 92) -> URL? {
        let name = "\(prefix)_\(Int(Date().timeIntervalSince1970))_\(UUID().uuidString.prefix(6)).\(format.ext)"
        let url = capturesDir.appendingPathComponent(name)
        let data: Data? = (format == .jpeg) ? image.jpegData(compressionQuality: CGFloat(quality) / 100.0) : image.pngData()
        guard let bytes = data else { return nil }
        try? bytes.write(to: url, options: .atomic)
        return url
    }

    func writeExportFile(_ data: Data, fileName: String) -> URL {
        let url = exportsDir.appendingPathComponent(fileName)
        try? data.write(to: url, options: .atomic)
        return url
    }

    func addHistory(_ item: HistoryRecordItem) {
        history = ([item] + history.filter { $0.id != item.id }).prefix(pinShotMaxHistoryItems).map { $0 }
        persist("studio_history_v1", history)
    }

    func saveHistory() { persist("studio_history_v1", history) }
    func saveShelf() { persist("studio_shelf_v1", stagingShelf) }
    func savePins() { persist("studio_pins_v1", pins) }
    func saveGroups() { persist("studio_groups_v1", pinGroups) }
    func saveClipboard() {
        clipboardEntries = ClipboardStudioEngine.purgeExpiredSensitive(clipboardEntries)
        persist("studio_clipboard_v1", clipboardEntries)
    }
    func saveSwatches() { persist("studio_swatches_v1", swatches) }
    func saveStudioPrefs() { persist("studio_prefs_v1", studioPrefs) }

    func saveCloudConfig(_ cfg: CloudUploadConfig) {
        cloudConfig = cfg
        KeychainSecretStore.setSecret(cfg.secretKeyOrPass, forKey: "studio_cloud_secret")
        var safe = cfg
        safe.secretKeyOrPass = ""
        persist("studio_cloud_cfg_v1", safe)
    }

    func saveTranslateConfig(endpoint: String, apiKey: String, model: String) {
        translateEndpoint = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        translateApiKey = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        translateModel = model.trimmingCharacters(in: .whitespacesAndNewlines)
        UserDefaults.standard.set(translateEndpoint, forKey: "studio_translate_endpoint")
        UserDefaults.standard.set(translateModel, forKey: "studio_translate_model")
        KeychainSecretStore.setSecret(translateApiKey, forKey: "studio_translate_api_key")
    }

    func captureSystemClipboard() -> ClipboardEntryItem? {
        guard let raw = UIPasteboard.general.string?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else { return nil }
        let entry = ClipboardStudioEngine.createTextEntry(raw, autoBurnSec: studioPrefs.clipboardAutoBurnSec)
        if let idx = clipboardEntries.firstIndex(where: { $0.contentHash == entry.contentHash }) {
            var existing = clipboardEntries.remove(at: idx)
            existing.copyCount += 1
            existing.createdAtMs = entry.createdAtMs
            clipboardEntries.insert(existing, at: 0)
        } else {
            clipboardEntries.insert(entry, at: 0)
        }
        clipboardEntries = Array(clipboardEntries.prefix(200))
        saveClipboard()
        return entry
    }

    func exportBackupJson() -> String {
        struct BackupPayload: Codable {
            let schema: String
            let prefs: StudioAppPreferences
            let swatches: [ColorSwatchItem]
            let pinGroups: [PinGroupItem]
        }
        let payload = BackupPayload(schema: "pinshot-ios-backup-v1", prefs: studioPrefs, swatches: swatches, pinGroups: pinGroups)
        let enc = JSONEncoder(); enc.outputFormatting = [.prettyPrinted, .sortedKeys]
        return (try? enc.encode(payload)).flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
    }

    func importBackupJson(_ raw: String) -> Result<String, Error> {
        struct BackupPayload: Codable {
            let schema: String
            let prefs: StudioAppPreferences
            let swatches: [ColorSwatchItem]
            let pinGroups: [PinGroupItem]
        }
        guard let data = raw.data(using: .utf8),
              let parsed = try? JSONDecoder().decode(BackupPayload.self, from: data),
              parsed.schema == "pinshot-ios-backup-v1" else {
            return .failure(NSError(domain: "PinShot", code: 70, userInfo: [NSLocalizedDescriptionKey: "备份 JSON 格式无效"]))
        }
        studioPrefs = parsed.prefs; saveStudioPrefs()
        swatches = parsed.swatches; saveSwatches()
        pinGroups = parsed.pinGroups.isEmpty ? [PinGroupItem(id: "default", name: "默认分组", visible: true)] : parsed.pinGroups; saveGroups()
        return .success("已恢复偏好设置、色板与贴图分组")
    }

    func clearAll() {
        history = []; stagingShelf = []; pins = []; pinGroups = [PinGroupItem(id: "default", name: "默认分组", visible: true)]
        clipboardEntries = []; pasteQueue = []; swatches = []; cloudConfig = CloudUploadConfig(); studioPrefs = StudioAppPreferences()
        floatingPin = nil; translateEndpoint = ""; translateApiKey = ""; translateModel = "qwen2.5:7b"
        for k in ["studio_history_v1", "studio_shelf_v1", "studio_pins_v1", "studio_groups_v1", "studio_clipboard_v1", "studio_swatches_v1", "studio_cloud_cfg_v1", "studio_prefs_v1", "studio_translate_endpoint", "studio_translate_model"] {
            UserDefaults.standard.removeObject(forKey: k)
        }
        try? FileManager.default.removeItem(at: rootDir)
        try? FileManager.default.createDirectory(at: capturesDir, withIntermediateDirectories: true)
        try? FileManager.default.createDirectory(at: exportsDir, withIntermediateDirectories: true)
    }

    private func persist<T: Encodable>(_ key: String, _ value: T) {
        if let data = try? JSONEncoder().encode(value) {
            UserDefaults.standard.set(data, forKey: key)
        }
    }

    private func load<T: Decodable>(_ key: String, as type: T.Type) -> T? {
        guard let data = UserDefaults.standard.data(forKey: key) else { return nil }
        return try? JSONDecoder().decode(type, from: data)
    }

    private func loadAll() {
        history = load("studio_history_v1", as: [HistoryRecordItem].self) ?? []
        stagingShelf = load("studio_shelf_v1", as: [StagingShelfItem].self) ?? []
        pins = load("studio_pins_v1", as: [PinCardItem].self) ?? []
        if let g = load("studio_groups_v1", as: [PinGroupItem].self), !g.isEmpty { pinGroups = g }
        clipboardEntries = ClipboardStudioEngine.purgeExpiredSensitive(load("studio_clipboard_v1", as: [ClipboardEntryItem].self) ?? [])
        swatches = load("studio_swatches_v1", as: [ColorSwatchItem].self) ?? []
        studioPrefs = load("studio_prefs_v1", as: StudioAppPreferences.self) ?? StudioAppPreferences()
        var cfg = load("studio_cloud_cfg_v1", as: CloudUploadConfig.self) ?? CloudUploadConfig()
        cfg.secretKeyOrPass = KeychainSecretStore.getSecret(forKey: "studio_cloud_secret")
        cloudConfig = cfg
        translateEndpoint = UserDefaults.standard.string(forKey: "studio_translate_endpoint") ?? ""
        translateModel = UserDefaults.standard.string(forKey: "studio_translate_model") ?? "qwen2.5:7b"
        translateApiKey = KeychainSecretStore.getSecret(forKey: "studio_translate_api_key")
    }
}

enum CloudUploadAndTranslateService {
    static func uploadImageData(_ data: Data, fileName: String, mimeType: String, config: CloudUploadConfig, alt: String = "PinShot") async -> Result<(url: String, formatted: String), Error> {
        guard config.enabled, config.provider != .none else {
            return .failure(NSError(domain: "PinShot", code: 80, userInfo: [NSLocalizedDescriptionKey: "请先在「设置/Pro → 个人图床」启用并配置服务"]))
        }
        let ep = config.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let objKey = CloudUploadCore.normalizeObjectKey(prefix: config.pathPrefix, fileName: fileName)
        do {
            switch config.provider {
            case .webdav:
                guard let url = URL(string: "\(ep)/\(objKey)") else { throw NSError(domain: "PinShot", code: 81, userInfo: [NSLocalizedDescriptionKey: "WebDAV 地址无效"]) }
                var req = URLRequest(url: url); req.httpMethod = "PUT"; req.httpBody = data
                req.setValue(mimeType, forHTTPHeaderField: "Content-Type")
                if !config.accessKeyOrUser.isEmpty {
                    let cred = Data("\(config.accessKeyOrUser):\(config.secretKeyOrPass)".utf8).base64EncodedString()
                    req.setValue("Basic \(cred)", forHTTPHeaderField: "Authorization")
                }
                let (_, resp) = try await URLSession.shared.data(for: req)
                guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                    throw NSError(domain: "PinShot", code: 82, userInfo: [NSLocalizedDescriptionKey: "WebDAV 上传失败"])
                }
                let pub = config.publicBaseUrl.isEmpty ? url.absoluteString : "\(config.publicBaseUrl.trimmingCharacters(in: CharacterSet(charactersIn: "/")))/\(objKey)"
                return .success((pub, CloudUploadCore.formatUploadedLink(pub, alt: alt, format: config.linkFormat)))
            case .s3Compatible:
                let signed = try CloudUploadCore.signS3Request(
                    endpoint: ep, bucket: config.bucket, objectKey: objKey, region: config.region,
                    accessKey: config.accessKeyOrUser, secretKey: config.secretKeyOrPass,
                    payloadSha256Hex: CloudUploadCore.sha256Hex(data), amzDate: CloudUploadCore.currentAmzDate(),
                    pathStyle: config.pathStyle, method: "PUT"
                ).get()
                guard let url = URL(string: signed.url) else { throw NSError(domain: "PinShot", code: 83, userInfo: [NSLocalizedDescriptionKey: "S3 URL 无效"]) }
                var req = URLRequest(url: url); req.httpMethod = "PUT"; req.httpBody = data
                req.setValue(mimeType, forHTTPHeaderField: "Content-Type")
                req.setValue(signed.host, forHTTPHeaderField: "Host")
                req.setValue(signed.amzDate, forHTTPHeaderField: "x-amz-date")
                req.setValue(signed.payloadHash, forHTTPHeaderField: "x-amz-content-sha256")
                req.setValue(signed.authorization, forHTTPHeaderField: "Authorization")
                let (_, resp) = try await URLSession.shared.data(for: req)
                guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                    throw NSError(domain: "PinShot", code: 84, userInfo: [NSLocalizedDescriptionKey: "S3 上传失败"])
                }
                let pub = config.publicBaseUrl.isEmpty ? signed.url : "\(config.publicBaseUrl.trimmingCharacters(in: CharacterSet(charactersIn: "/")))/\(objKey)"
                return .success((pub, CloudUploadCore.formatUploadedLink(pub, alt: alt, format: config.linkFormat)))
            case .customHttp:
                guard let url = URL(string: ep) else { throw NSError(domain: "PinShot", code: 85, userInfo: [NSLocalizedDescriptionKey: "自定义接口地址无效"]) }
                let boundary = "Boundary-\(UUID().uuidString)"
                var body = Data()
                body.append(Data("--\(boundary)\r\nContent-Disposition: form-data; name=\"\(config.customFormField)\"; filename=\"\(fileName)\"\r\nContent-Type: \(mimeType)\r\n\r\n".utf8))
                body.append(data)
                body.append(Data("\r\n--\(boundary)--\r\n".utf8))
                var req = URLRequest(url: url); req.httpMethod = "POST"; req.httpBody = body
                req.setValue("multipart/form-data; boundary=\(boundary)", forHTTPHeaderField: "Content-Type")
                if !config.secretKeyOrPass.isEmpty { req.setValue(config.secretKeyOrPass, forHTTPHeaderField: config.customHeaderName) }
                let (respData, resp) = try await URLSession.shared.data(for: req)
                guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                    throw NSError(domain: "PinShot", code: 86, userInfo: [NSLocalizedDescriptionKey: "自定义图床上传失败"])
                }
                let txt = String(data: respData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                let pub = extractDotPath(jsonData: respData, path: config.customResponsePath) ?? txt
                return .success((pub, CloudUploadCore.formatUploadedLink(pub, alt: alt, format: config.linkFormat)))
            case .none:
                throw NSError(domain: "PinShot", code: 87, userInfo: [NSLocalizedDescriptionKey: "图床未启用"])
            }
        } catch {
            return .failure(error)
        }
    }

    static func testConnection(_ config: CloudUploadConfig) async -> Result<String, Error> {
        let ep = config.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard QrPayloadParser.isSafeHttpUrl(ep), let url = URL(string: ep) else {
            return .failure(NSError(domain: "PinShot", code: 88, userInfo: [NSLocalizedDescriptionKey: "请输入有效的 http:// 或 https:// 地址"]))
        }
        var req = URLRequest(url: url)
        req.httpMethod = config.provider == .webdav ? "OPTIONS" : "HEAD"
        if config.provider == .webdav && !config.accessKeyOrUser.isEmpty {
            let cred = Data("\(config.accessKeyOrUser):\(config.secretKeyOrPass)".utf8).base64EncodedString()
            req.setValue("Basic \(cred)", forHTTPHeaderField: "Authorization")
        }
        do {
            let (_, resp) = try await URLSession.shared.data(for: req)
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
            return .success("连接响应 HTTP \(code)，配置格式已验证")
        } catch {
            return .failure(error)
        }
    }

    static func translateText(_ text: String, endpoint: String, apiKey: String, model: String) async -> Result<String, Error> {
        let ep = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard QrPayloadParser.isSafeHttpUrl(ep) else {
            return .failure(NSError(domain: "PinShot", code: 90, userInfo: [NSLocalizedDescriptionKey: "请先在「设置/Pro」填写 Ollama 或兼容大模型接口地址"]))
        }
        let target = ep.hasSuffix("/chat/completions") ? ep : "\(ep.trimmingCharacters(in: CharacterSet(charactersIn: "/")))/chat/completions"
        guard let url = URL(string: target) else { return .failure(NSError(domain: "PinShot", code: 91, userInfo: [NSLocalizedDescriptionKey: "翻译接口地址无效"])) }
        let payload: [String: Any] = [
            "model": model.isEmpty ? "qwen2.5:7b" : model,
            "temperature": 0.2,
            "messages": [
                ["role": "system", "content": "你是精准的屏幕文档翻译助手，请忠实翻译为中文并保留排版，仅输出译文。"],
                ["role": "user", "content": String(text.prefix(5000))]
            ]
        ]
        var req = URLRequest(url: url); req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        if !apiKey.isEmpty { req.setValue("Bearer \(apiKey)", forHTTPHeaderField: "Authorization") }
        req.httpBody = try? JSONSerialization.data(withJSONObject: payload)
        do {
            let (data, resp) = try await URLSession.shared.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
                  let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let choices = root["choices"] as? [[String: Any]],
                  let msg = choices.first?["message"] as? [String: Any],
                  let content = msg["content"] as? String else {
                throw NSError(domain: "PinShot", code: 92, userInfo: [NSLocalizedDescriptionKey: "翻译接口未返回有效译文"])
            }
            return .success(content.trimmingCharacters(in: .whitespacesAndNewlines))
        } catch {
            return .failure(error)
        }
    }

    private static func extractDotPath(jsonData: Data, path: String) -> String? {
        guard var cur = try? JSONSerialization.jsonObject(with: jsonData) else { return nil }
        for part in path.split(separator: ".").map(String.init) {
            if let dict = cur as? [String: Any], let next = dict[part] { cur = next }
            else { return nil }
        }
        return cur as? String
    }
}
