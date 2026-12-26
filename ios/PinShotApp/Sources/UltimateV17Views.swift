import Foundation
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

// ============================================================================
// App Group Shared Import Queue Reader (group.cn.fwpt.pinshot)
// ============================================================================

struct IosSharedImportItem: Identifiable, Codable, Equatable {
    var id: String { "\(relativePath)_\(createdAtMs)" }
    let fileName: String
    let relativePath: String
    let route: String
    let createdAtMs: Int64
}

enum IosSharedImportBridge {
    static let appGroupId = "group.cn.fwpt.pinshot"
    static let queueFileName = "SharedImportQueue.json"

    static func consumePendingImports(into destDir: URL) -> (items: [URL], preferredRoute: String) {
        let baseDir = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupId)
            ?? FileManager.default.temporaryDirectory
        let queueUrl = baseDir.appendingPathComponent(queueFileName)
        guard let data = try? Data(contentsOf: queueUrl),
              let records = try? JSONDecoder().decode([IosSharedImportItem].self, from: data),
              !records.isEmpty else {
            return ([], "")
        }
        var urls: [URL] = []
        let route = records.last?.route ?? ""
        for rec in records {
            let src = baseDir.appendingPathComponent(rec.relativePath)
            guard FileManager.default.fileExists(atPath: src.path) else { continue }
            let dst = destDir.appendingPathComponent("share_\(UUID().uuidString.prefix(6))_\(rec.fileName)")
            try? FileManager.default.removeItem(at: dst)
            if (try? FileManager.default.copyItem(at: src, to: dst)) != nil {
                urls.append(dst)
                try? FileManager.default.removeItem(at: src)
            }
        }
        try? FileManager.default.removeItem(at: queueUrl)
        return (urls, route)
    }
}

enum IosQuickRouteIntent: String, CaseIterable, Identifiable {
    case ocr = "识字提取"
    case convert = "转 Word·Excel·PDF"
    case viewer = "看图 / 压缩包解压"
    case vault = "存入个人云空间"
    case pin = "悬浮贴图"
    var id: String { rawValue }

    var subtitle: String {
        switch self {
        case .ocr: return "端侧离线文字识别、三线表与公式拓扑提取"
        case .convert: return "高保真排版还原与页眉页脚保留"
        case .viewer: return "极速看图、7Z / RAR / 加密 ZIP 免解压浏览"
        case .vault: return "4 MB 分片断点续传 + SHA-256 秒传"
        case .pin: return "画中画 / 边缘磁吸悬浮参考贴图"
        }
    }
}

// ============================================================================
// Incoming Shared File Quick-Route Sheet
// ============================================================================

struct IncomingSharedQuickRouteSheet: View {
    let urls: [URL]
    let onSelect: (IosQuickRouteIntent) -> Void
    let onDismiss: () -> Void

    var body: some View {
        NavigationStack {
            List {
                headerSection
                routeButtonsSection
            }
            .navigationTitle("快捷导入分流")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("稍后") { onDismiss() }
                }
            }
        }
    }

    @ViewBuilder
    private var headerSection: some View {
        Section {
            Text("收到 \(urls.count) 份系统分享或导入文件，请选择下一步处理流向：")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var routeButtonsSection: some View {
        Section("选择快捷操作") {
            ForEach(IosQuickRouteIntent.allCases) { intent in
                Button {
                    onSelect(intent)
                } label: {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(intent.rawValue).font(.subheadline.weight(.semibold))
                        Text(intent.subtitle).font(.caption2).foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 2)
                }
            }
        }
    }
}

// ============================================================================
// Photo Ultimate v1.17 Toolkit Sheet (.7z / .rar / Encrypted ZIP / APNG / PSD / CR3 / DWG)
// ============================================================================

struct PhotoUltimateV17SheetView: View {
    let onAction: (String) -> Void
    let onDismiss: () -> Void

    @State private var archivePassword: String = ""
    @State private var selectedBlend: PsdBlendModeV17 = .multiply
    @State private var timestampInput: String = "2026:06:15 10:30:00"
    @State private var statusLine: String = "支持多页 TIFF/ICO/HEIC 拆帧与多尺寸 ICO 打包、WebP/PNG/TIFF/HEIC/AVIF 无损旋转与擦隐私、32位浮点 HDR PSD/EXR 及 EPUB/TAR 扩展归档"

    var body: some View {
        NavigationStack {
            Form {
                archiveUnlockSection
                proImageFormatsSection
                losslessMetaV18Section
                blendPreviewSection
            }
            .navigationTitle("专业影像与归档工具箱")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { onDismiss() }
                }
            }
        }
    }

    @ViewBuilder
    private var archiveUnlockSection: some View {
        Section("7Z / RAR / 加密 ZIP / EPUB / TAR 免解压看图") {
            SecureField("压缩包解锁密码（无密码可留空）", text: $archivePassword)
            Button("打开或解锁加密压缩包（支持 Deflate64/BZip2/LZMA/Zstd）") {
                onAction("archive_unlock:\(archivePassword)")
            }
            Button("直接浏览 .epub / .tar / .tar.gz 扩展图像归档") {
                onAction("extended_archive_probe")
            }
        }
    }

    @ViewBuilder
    private var proImageFormatsSection: some View {
        Section("多帧拆包 · 图标生成 · 专业 HDR 与图纸引擎") {
            Button("生成多尺寸 .ico 图标包 (16/32/48/64/128/256)") { onAction("pack_multi_ico") }
            Button("拆解多页 TIFF / 多尺寸 ICO·CUR / 动图 HEIC·AVIF 帧") { onAction("unpack_multiframe") }
            Button("合成 24 位 RGBA 透明通道 APNG 动图") { onAction("export_apng") }
            Button("解析 32 位浮点 HDR PSD/PSB 与 OpenEXR (PXR24/B44/DWAA)") { onAction("inspect_hdr_exr") }
            Button("解析 PSD（27 种混合模式 / CMYK / 嵌套图层组 / 文字层）") { onAction("inspect_psd") }
            Button("解析 Canon CR3 原片预览与 EXIF 元数据") { onAction("inspect_cr3") }
            Button("解析 CAD 图纸（图层管理 / 模型与布局页签 / 导出矢量 SVG·PDF）") { onAction("inspect_dwg") }
            Text(statusLine).font(.caption2).foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var losslessMetaV18Section: some View {
        Section("WebP / PNG / TIFF / HEIC / AVIF / JPEG 无损处理") {
            Button("无损顺时针旋转 90°（不重编码像素流）") { onAction("lossless_rotate_90") }
            Button("无损擦除 EXIF / GPS / XMP 隐私元数据") { onAction("lossless_strip_privacy") }
            TextField("EXIF 拍摄时间 (YYYY:MM:DD HH:MM:SS)", text: $timestampInput)
                .font(.caption.monospaced())
            Button("无损修改拍摄时间戳") { onAction("lossless_edit_time:\(timestampInput)") }
        }
    }

    @ViewBuilder
    private var blendPreviewSection: some View {
        Section("PSD 混合模式选择") {
            Picker("混合模式", selection: $selectedBlend) {
                ForEach(PsdBlendModeV17.allCases, id: \.self) { m in
                    Text(m.label).tag(m)
                }
            }
        }
    }
}

// ============================================================================
// Media Karaoke, Vocal Isolation, ±0.1s Offset, Tags, PGS & HDR10->SDR Sheet
// ============================================================================

struct MediaKaraokeAndHdrV17Sheet: View {
    @Binding var vocalMode: VocalIsolationModeV17
    @Binding var lyricsOffsetMs: Int64
    @Binding var hdrMode: HdrTransferModeV17
    @Binding var toneCurve: ToneMapCurvePresetV17
    var activeMediaURL: URL? = nil
    var exportsDir: URL = FileManager.default.temporaryDirectory
    var onPlayIsolatedTrack: ((URL, VocalIsolationModeV17) -> Void)? = nil
    var onNotify: ((String) -> Void)? = nil
    let onSaveMetadata: (String, String) -> Void
    let onDismiss: () -> Void

    @State private var tagTitle: String = ""
    @State private var tagLyrics: String = ""
    @State private var exportVocalMode: VocalIsolationModeV17 = .karaokeAccompaniment
    @State private var isolationStrength: Double = 0.92
    @State private var pickedAudioURL: URL? = nil
    @State private var exportedIsolatedURL: URL? = nil
    @State private var shareIsolatedURL: URL? = nil
    @State private var showAudioImporter: Bool = false
    @State private var isolatingBusy: Bool = false
    @State private var isolationStatus: String = ""

    private var effectiveSourceURL: URL? {
        pickedAudioURL ?? activeMediaURL
    }

    var body: some View {
        NavigationStack {
            Form {
                vocalAndLyricsSection
                offlineVocalIsolationExportSection
                hdrSection
                audioTagsSection
            }
            .navigationTitle("卡拉OK人声 · 音频标签 · HDR影院")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { onDismiss() }
                }
            }
            .fileImporter(
                isPresented: $showAudioImporter,
                allowedContentTypes: [.audio, .movie, .data, .item],
                allowsMultipleSelection: false
            ) { res in
                if case .success(let urls) = res, let u = urls.first {
                    pickedAudioURL = copyPickedAudioToSandbox(u)
                    exportedIsolatedURL = nil
                    isolationStatus = "已载入音频：\(u.lastPathComponent)"
                }
            }
            .sheet(isPresented: Binding(get: { shareIsolatedURL != nil }, set: { if !$0 { shareIsolatedURL = nil } })) {
                if let shareURL = shareIsolatedURL {
                    AudioTrackShareActivityView(url: shareURL)
                }
            }
        }
    }

    @ViewBuilder
    private var vocalAndLyricsSection: some View {
        Section("实时人声分离与逐字歌词偏移") {
            Picker("声场模式", selection: $vocalMode) {
                ForEach(VocalIsolationModeV17.allCases, id: \.self) { m in
                    Text(m.rawValue).tag(m)
                }
            }
            HStack {
                Text("歌词偏移：\(CloudVaultAndKaraokeV17Core.formatOffsetBadge(lyricsOffsetMs))")
                    .font(.subheadline)
                Spacer()
                Button("-0.1s") {
                    lyricsOffsetMs = CloudVaultAndKaraokeV17Core.adjustLyricsOffsetMs(lyricsOffsetMs, deltaStepsOf100Ms: -1)
                }
                .buttonStyle(.bordered)
                Button("归零") { lyricsOffsetMs = 0 }
                    .buttonStyle(.bordered)
                Button("+0.1s") {
                    lyricsOffsetMs = CloudVaultAndKaraokeV17Core.adjustLyricsOffsetMs(lyricsOffsetMs, deltaStepsOf100Ms: 1)
                }
                .buttonStyle(.bordered)
            }
        }
    }

    @ViewBuilder
    private var offlineVocalIsolationExportSection: some View {
        Section("离线人声 / 伴奏分轨提取与导出 (.wav)") {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("待处理音频源")
                        .font(.caption.bold())
                    Text(effectiveSourceURL?.lastPathComponent ?? "尚未选择本地音频文件")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer()
                Button("选择音频文件") {
                    showAudioImporter = true
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            Picker("分离目标音轨", selection: $exportVocalMode) {
                Text("卡拉OK伴奏（消除人声）").tag(VocalIsolationModeV17.karaokeAccompaniment)
                Text("纯净人声（提取清唱）").tag(VocalIsolationModeV17.pureVocalExtract)
            }

            VStack(alignment: .leading, spacing: 4) {
                Text("分离深度：\(Int((isolationStrength * 100).rounded()))%")
                    .font(.caption)
                Slider(value: $isolationStrength, in: 0.50...1.0, step: 0.02)
            }

            Button {
                runOfflineVocalIsolation()
            } label: {
                HStack {
                    if isolatingBusy {
                        ProgressView().padding(.trailing, 4)
                    }
                    Text(isolatingBusy ? "正在端侧离线分离音轨…" : "开始离线分离并生成独立音轨")
                        .bold()
                }
            }
            .disabled(isolatingBusy || effectiveSourceURL == nil)

            if !isolationStatus.isEmpty {
                Text(isolationStatus)
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }

            if let outURL = exportedIsolatedURL {
                HStack(spacing: 10) {
                    Button("立即试听分离音轨") {
                        vocalMode = exportVocalMode
                        onPlayIsolatedTrack?(outURL, exportVocalMode)
                        onDismiss()
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)

                    Button("导出 / 分享音轨") {
                        shareIsolatedURL = outURL
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
            }
        }
    }

    private func copyPickedAudioToSandbox(_ url: URL) -> URL {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let ext = url.pathExtension.isEmpty ? "wav" : url.pathExtension
        let dst = FileManager.default.temporaryDirectory
            .appendingPathComponent("vocal_in_\(UUID().uuidString.prefix(6))_\(url.deletingPathExtension().lastPathComponent).\(ext)")
        try? FileManager.default.removeItem(at: dst)
        if (try? FileManager.default.copyItem(at: url, to: dst)) != nil {
            return dst
        }
        return url
    }

    private func runOfflineVocalIsolation() {
        guard let srcURL = effectiveSourceURL else {
            isolationStatus = "请先选择本地音频文件（支持 WAV / MP3 / M4A / FLAC / AAC）"
            return
        }
        let targetMode = exportVocalMode
        let strengthVal = isolationStrength
        let outDir = exportsDir
        isolatingBusy = true
        isolationStatus = "正在执行端侧相位声场分离…"

        Task {
            let res = await Task.detached(priority: .userInitiated) {
                PhotoViewerNativeEngine.isolateVocalsFromAudioFileURL(
                    srcURL,
                    mode: targetMode,
                    strength: strengthVal
                )
            }.value
            isolatingBusy = false
            switch res {
            case .failure(let err):
                isolationStatus = err.localizedDescription
            case .success(let wavData):
                try? FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)
                let stem = srcURL.deletingPathExtension().lastPathComponent
                let suffix = targetMode == .pureVocalExtract ? "纯净人声" : "伴奏音轨"
                let outURL = outDir.appendingPathComponent("\(stem)_\(suffix)_\(Int(Date().timeIntervalSince1970)).wav")
                do {
                    try wavData.write(to: outURL, options: .atomic)
                    exportedIsolatedURL = outURL
                    let kb = max(1, wavData.count / 1024)
                    let msg = "已导出\(suffix)：\(outURL.lastPathComponent)（\(kb) KB）"
                    isolationStatus = msg
                    onNotify?(msg)
                } catch {
                    isolationStatus = "保存分离音轨失败：\(error.localizedDescription)"
                }
            }
        }
    }

    @ViewBuilder
    private var hdrSection: some View {
        Section("HDR10 / HLG → SDR 影院色调映射 & 蓝光 PGS 字幕") {
            Picker("HDR 传输标准", selection: $hdrMode) {
                ForEach(HdrTransferModeV17.allCases, id: \.self) { m in
                    Text(m.rawValue).tag(m)
                }
            }
            Picker("色调映射曲线", selection: $toneCurve) {
                ForEach(ToneMapCurvePresetV17.allCases, id: \.self) { c in
                    Text(c.rawValue).tag(c)
                }
            }
            Text("同步支持蓝光原盘 PGS (.sup) 图形字幕实时解析叠加")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var audioTagsSection: some View {
        Section("全格式离线标签与内嵌 LRC 歌词（MP3/FLAC/M4A/OGG/OPUS/WAV/APE/WV）") {
            TextField("曲目标题（留空保持不变）", text: $tagTitle)
            TextField("内嵌同步 LRC 歌词", text: $tagLyrics, axis: .vertical)
                .lineLimit(3...6)
            Text("人声/伴奏分离现已支持 8/16/24/32 位整数与 32 位浮点 WAV 及常见压缩音频自动转码提取")
                .font(.caption2)
                .foregroundStyle(.secondary)
            Button("保存内嵌标签与歌词") {
                onSaveMetadata(tagTitle, tagLyrics)
                onDismiss()
            }
            .bold()
        }
    }
}

// ============================================================================
// Cloud Vault Folder Collection Share Sheet (v1.18 #17 & #19)
// ============================================================================

struct VaultCollectionShareV18Sheet: View {
    let apiBase: String
    let accessToken: String
    let onNotify: (String) -> Void
    let onDismiss: () -> Void

    @State private var folderPath: String = "/PinShotDocs"
    @State private var title: String = "项目资料合集"
    @State private var sharePassword: String = ""
    @State private var expiresInHours: Int = 72
    @State private var createdShare: VaultCollectionShareResponseV18? = nil
    @State private var activeShares: [VaultCollectionShareResponseV18] = []

    @State private var inspectShareId: String = ""
    @State private var inspectPassword: String = ""
    @State private var unlockToken: String = ""
    @State private var inspectedDetail: VaultCollectionDetailV18? = nil
    @State private var busy: Bool = false
    @State private var statusText: String = ""

    var body: some View {
        NavigationStack {
            Form {
                createCollectionSection
                if let created = createdShare {
                    createdShareCard(created)
                }
                if !activeShares.isEmpty {
                    activeSharesSection
                }
                inspectAndDownloadSection
                if !statusText.isEmpty {
                    Section("状态") {
                        Text(statusText).font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
            .navigationTitle("云空间文件夹合集分享")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { onDismiss() }
                }
            }
        }
    }

    @ViewBuilder
    private var createCollectionSection: some View {
        Section("生成文件夹合集分享链接") {
            TextField("共享目录路径（如 /合同归档）", text: $folderPath)
                .autocorrectionDisabled()
                .textInputAutocapitalization(.never)
            TextField("合集标题", text: $title)
            SecureField("提取码（留空为公开免密链接）", text: $sharePassword)
            Picker("有效期", selection: $expiresInHours) {
                Text("24 小时").tag(24)
                Text("3 天").tag(72)
                Text("7 天").tag(168)
                Text("30 天").tag(720)
            }
            Button(busy ? "正在生成合集分享…" : "创建文件夹合集分享") {
                Task { await createCollectionShare() }
            }
            .disabled(busy)
            .bold()
            Button("刷新我的有效合集列表") {
                Task { await refreshMyShares() }
            }
            .disabled(busy)
            Text("云文档空间现已支持 60+ 专业格式（含压缩包、CAD/PSD/RAW、全系办公文档与音视频）免下载在线预览")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private func createdShareCard(_ s: VaultCollectionShareResponseV18) -> some View {
        Section("已生成合集分享") {
            Text(s.shareUrl).font(.caption.monospaced()).textSelection(.enabled)
            Text("包含 \(s.itemCount) 份文件 · \(s.hasPassword ? "需提取码解锁" : "公开免密访问")")
                .font(.caption2)
                .foregroundStyle(.secondary)
            Button("复制合集分享链接") {
                UIPasteboard.general.string = s.shareUrl
                onNotify("已复制合集分享链接")
            }
        }
    }

    @ViewBuilder
    private var activeSharesSection: some View {
        Section("我创建的合集 (\(activeShares.count))") {
            ForEach(activeShares) { item in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.title.isEmpty ? item.folderPath : item.title).font(.subheadline.bold())
                        Text("\(item.itemCount) 份文件 · \(item.shareId)").font(.caption2).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("撤销", role: .destructive) {
                        Task { await revokeShare(item.shareId) }
                    }
                    .font(.caption)
                }
            }
        }
    }

    @ViewBuilder
    private var inspectAndDownloadSection: some View {
        Section("访问 / 解锁他人分享合集并打包下载") {
            TextField("合集 Share ID", text: $inspectShareId)
                .autocorrectionDisabled()
                .textInputAutocapitalization(.never)
            SecureField("提取码（加密合集必填）", text: $inspectPassword)
            HStack {
                Button("验证解锁") {
                    Task { await unlockAndLoadDetail() }
                }
                .buttonStyle(.borderedProminent)
                .disabled(busy || inspectShareId.trimmingCharacters(in: .whitespaces).isEmpty)

                Button("查看文件列表") {
                    Task { await loadCollectionDetail() }
                }
                .buttonStyle(.bordered)
                .disabled(busy || inspectShareId.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if let det = inspectedDetail {
                Text("\(det.title) · 共 \(det.items.count) 份文件").font(.caption.bold())
                ForEach(det.items) { f in
                    HStack {
                        Text(f.fileName).font(.caption).lineLimit(1)
                        Spacer()
                        Text("\(max(1, f.sizeBytes / 1024)) KB").font(.caption2).foregroundStyle(.secondary)
                    }
                }
                if let zipURL = CloudVaultAndKaraokeV17Core.buildCollectionArchiveZipURL(
                    apiBase: apiBase,
                    shareId: det.shareId,
                    unlockToken: unlockToken
                ) {
                    Button("复制全部打包 ZIP 下载地址") {
                        UIPasteboard.general.string = zipURL.absoluteString
                        onNotify("已复制合集 ZIP 打包下载地址")
                    }
                }
            }
        }
    }

    private func createCollectionShare() async {
        guard !accessToken.trimmingCharacters(in: .whitespaces).isEmpty else {
            statusText = "请先登录账号获取访问令牌后再创建云空间合集分享"
            return
        }
        let spec = VaultCollectionShareSpecV18(
            folderPath: folderPath,
            itemIds: [],
            title: title,
            password: sharePassword,
            expiresInHours: expiresInHours
        )
        guard let req = CloudVaultAndKaraokeV17Core.buildCreateCollectionShareRequest(
            apiBase: apiBase,
            accessToken: accessToken,
            spec: spec
        ) else {
            statusText = "构建合集分享请求失败"
            return
        }
        busy = true
        defer { busy = false }
        do {
            let (data, _) = try await URLSession.shared.data(for: req)
            switch CloudVaultAndKaraokeV17Core.parseCollectionShareResponse(data) {
            case .success(let res):
                createdShare = res
                inspectShareId = res.shareId
                statusText = "已生成合集链接：\(res.shareUrl)"
                onNotify("已生成文件夹合集分享链接")
            case .failure(let err):
                statusText = err.localizedDescription
            }
        } catch {
            statusText = "网络请求失败：\(error.localizedDescription)"
        }
    }

    private func refreshMyShares() async {
        guard !accessToken.trimmingCharacters(in: .whitespaces).isEmpty,
              let req = CloudVaultAndKaraokeV17Core.buildListCollectionSharesRequest(apiBase: apiBase, accessToken: accessToken) else {
            statusText = "请先登录账号查看已创建合集"
            return
        }
        busy = true
        defer { busy = false }
        do {
            let (data, _) = try await URLSession.shared.data(for: req)
            if let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
               let arr = root["collections"] as? [[String: Any]] {
                activeShares = arr.compactMap { obj in
                    guard let d = try? JSONSerialization.data(withJSONObject: obj),
                          case .success(let item) = CloudVaultAndKaraokeV17Core.parseCollectionShareResponse(d) else { return nil }
                    return item
                }
                statusText = "已加载 \(activeShares.count) 个有效合集"
            }
        } catch {
            statusText = "刷新失败：\(error.localizedDescription)"
        }
    }

    private func revokeShare(_ shareId: String) async {
        guard let req = CloudVaultAndKaraokeV17Core.buildRevokeCollectionShareRequest(apiBase: apiBase, accessToken: accessToken, shareId: shareId) else { return }
        busy = true
        defer { busy = false }
        _ = try? await URLSession.shared.data(for: req)
        activeShares.removeAll { $0.shareId == shareId }
        statusText = "已撤销合集 \(shareId)"
    }

    private func unlockAndLoadDetail() async {
        let sid = inspectShareId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let req = CloudVaultAndKaraokeV17Core.buildUnlockCollectionShareRequest(apiBase: apiBase, shareId: sid, password: inspectPassword) else { return }
        busy = true
        defer { busy = false }
        do {
            let (data, _) = try await URLSession.shared.data(for: req)
            switch CloudVaultAndKaraokeV17Core.parseCollectionUnlockResponse(data) {
            case .success(let tok):
                unlockToken = tok.unlockToken
                statusText = "提取码验证通过，正在加载文件列表…"
                await loadCollectionDetail()
            case .failure(let err):
                statusText = err.localizedDescription
            }
        } catch {
            statusText = "解锁失败：\(error.localizedDescription)"
        }
    }

    private func loadCollectionDetail() async {
        let sid = inspectShareId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let req = CloudVaultAndKaraokeV17Core.buildFetchCollectionDetailRequest(apiBase: apiBase, shareId: sid, unlockToken: unlockToken) else { return }
        busy = true
        defer { busy = false }
        do {
            let (data, _) = try await URLSession.shared.data(for: req)
            switch CloudVaultAndKaraokeV17Core.parseCollectionDetailResponse(data) {
            case .success(let detail):
                inspectedDetail = detail
                statusText = detail.locked ? "该合集受提取码保护，请先输入提取码解锁" : "已加载 \(detail.items.count) 份合集文档"
            case .failure(let err):
                statusText = err.localizedDescription
            }
        } catch {
            statusText = "加载详情失败：\(error.localizedDescription)"
        }
    }
}

// ============================================================================
// Doc & Crypto Ultimate v1.18 Sheet (#11, #12, #13, #14)
// ============================================================================

struct DocUltimateV18SheetView: View {
    let onRunAction: (String) -> Void
    let onDismiss: () -> Void

    @State private var pdfPassword: String = ""
    @State private var selectedSignAlg: PdfSignAlgorithmV18 = .sm2Sm3
    @State private var signerName: String = "瞬贴可信签章"
    @State private var targetRichFmt: RichDocTargetFormatV18 = .epub

    var body: some View {
        NavigationStack {
            Form {
                modernPdfUnlockSection
                bidirectionalRichConvertSection
                sealAndP12Section
            }
            .navigationTitle("PDF 加密解锁 · 国密签章 · 全格式互转")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { onDismiss() }
                }
            }
        }
    }

    @ViewBuilder
    private var modernPdfUnlockSection: some View {
        Section("PDF 1.6/1.7/2.0 现代加密解锁 & XRef 流无损填表") {
            SecureField("PDF 解锁密码（支持 AES-128 / AES-256 R5·R6）", text: $pdfPassword)
            Button("选择加密 PDF 解锁导出明文版") {
                onRunAction("unlock_pdf:\(pdfPassword)")
            }
            .bold()
            Button("压缩 XRef 流 / 加密 PDF 无损增量 AcroForm 填表自检") {
                onRunAction("xref_acroform_probe:\(pdfPassword)")
            }
        }
    }

    @ViewBuilder
    private var bidirectionalRichConvertSection: some View {
        Section("传统办公 (.doc/.wps/.xls/.et/.ppt/.dps) · RTF · EPUB · HTML 双向互转") {
            Button("导入 .doc/.wps/.xls/.et/.ppt/.dps/.rtf/.epub/.html 转 PDF") {
                onRunAction("legacy_to_pdf")
            }
            Picker("PDF 导出富文本目标格式", selection: $targetRichFmt) {
                ForEach(RichDocTargetFormatV18.allCases, id: \.rawValue) { fmt in
                    Text(fmt.label).tag(fmt)
                }
            }
            Button("选择 PDF 导出为 \(targetRichFmt.label)") {
                onRunAction("pdf_to_rich:\(targetRichFmt.rawValue)")
            }
        }
    }

    @ViewBuilder
    private var sealAndP12Section: some View {
        Section("ECDSA P-256/P-384 · 国密 SM2+SM3 签章 & 传统 .p12 证书") {
            Picker("签章算法", selection: $selectedSignAlg) {
                ForEach(PdfSignAlgorithmV18.allCases, id: \.rawValue) { alg in
                    Text(alg.rawValue).tag(alg)
                }
            }
            TextField("签署人名称", text: $signerName)
            Button("生成自签电子章并验证 PDF 签章完整性") {
                onRunAction("seal_sign_verify:\(selectedSignAlg.rawValue)|\(signerName)")
            }
            Button("校验传统 .p12 PBES1 (3DES / 40位·128位 RC2) 解密能力") {
                onRunAction("p12_pbes1_probe")
            }
        }
    }
}

private struct AudioTrackShareActivityView: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }

    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}
