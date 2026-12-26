import ImageIO
import PinShotCore
import SwiftUI
import UIKit

// MARK: - Tab 1: Pins, Pin Groups & Smart Clipboard Manager

struct PinsAndClipboardView: View {
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var studio: StudioStore
    @Binding var selectedTab: Int
    @Binding var bannerMessage: String

    @State private var subTab = 0 // 0 = Pins, 1 = Clipboard
    @State private var activeGroupId = "all"
    @State private var showNewGroupAlert = false
    @State private var newGroupName = ""
    @State private var showNewTextPin = false
    @State private var newTextPinBody = ""

    @State private var clipSearch = ""
    @State private var showSnippetAlert = false
    @State private var snippetBody = ""
    @State private var transformEntry: ClipboardEntryItem?

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                Picker("模式", selection: $subTab) {
                    Text("贴图看板 (\(studio.pins.count))").tag(0)
                    Text("智能剪贴板 (\(studio.clipboardEntries.count))").tag(1)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 12)

                if subTab == 0 {
                    pinsBody
                } else {
                    clipboardBody
                }
            }
            .background(StudioTheme.canvas)
            .navigationTitle("贴图与智能剪贴板")
            .navigationBarTitleDisplayMode(.inline)
        }
        .alert("新建贴图分组", isPresented: $showNewGroupAlert) {
            TextField("分组名", text: $newGroupName)
            Button("取消", role: .cancel) {}
            Button("创建") {
                if !newGroupName.trimmingCharacters(in: .whitespaces).isEmpty {
                    studio.pinGroups.append(PinGroupItem(id: "grp_\(UUID().uuidString.prefix(6))", name: newGroupName))
                    studio.saveGroups(); newGroupName = ""
                }
            }
        }
        .alert("新建文字贴图", isPresented: $showNewTextPin) {
            TextField("备忘、代码或公式", text: $newTextPinBody)
            Button("取消", role: .cancel) {}
            Button("置顶") { createTextPin(title: "文字贴图", text: newTextPinBody); newTextPinBody = "" }
        }
        .alert("新增常用片段（支持 {{date}} {{time}} {{uuid}}）", isPresented: $showSnippetAlert) {
            TextField("片段内容", text: $snippetBody)
            Button("取消", role: .cancel) {}
            Button("保存") {
                if !snippetBody.isEmpty {
                    let expanded = ClipboardStudioEngine.expandSnippetVariables(snippetBody)
                    var entry = ClipboardStudioEngine.createTextEntry(expanded, autoBurnSec: studio.studioPrefs.clipboardAutoBurnSec)
                    entry.pinned = true
                    studio.clipboardEntries.insert(entry, at: 0)
                    studio.saveClipboard(); snippetBody = ""
                    bannerMessage = "已保存常用片段"
                }
            }
        }
        .confirmationDialog("选择 10 项文本清洗与转换", isPresented: Binding(get: { transformEntry != nil }, set: { if !$0 { transformEntry = nil } })) {
            if let target = transformEntry {
                ForEach(ClipboardTextTransform.allCases, id: \.self) { mode in
                    Button(mode.label) {
                        switch ClipboardStudioEngine.transformText(target.textContent, mode: mode) {
                        case .success(let out):
                            UIPasteboard.general.string = out
                            bannerMessage = "已完成「\(mode.label)」并复制到剪贴板"
                        case .failure(let e):
                            bannerMessage = e.localizedDescription
                        }
                        transformEntry = nil
                    }
                }
            }
        }
    }

    private var pinsBody: some View {
        VStack(spacing: 8) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    Button("剪贴板贴图") {
                        if let s = UIPasteboard.general.string, !s.isEmpty {
                            createTextPin(title: String(s.prefix(16)), text: s)
                        } else { bannerMessage = "剪贴板暂无文本" }
                    }.buttonStyle(.borderedProminent).controlSize(.small)
                    Button("+ 文字贴图") { showNewTextPin = true }.buttonStyle(.bordered).controlSize(.small)
                    Button("+ 分组") { showNewGroupAlert = true }.buttonStyle(.bordered).controlSize(.small)
                    if studio.floatingPin != nil {
                        Button("关闭浮窗") { studio.floatingPin = nil }.buttonStyle(.bordered).tint(.red).controlSize(.small)
                    }
                }.padding(.horizontal, 12)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    Button("全部") { activeGroupId = "all" }
                        .buttonStyle(.borderedProminent)
                        .tint(activeGroupId == "all" ? StudioTheme.brandPrimary : StudioTheme.elevated)
                        .controlSize(.mini)
                    ForEach(studio.pinGroups) { g in
                        Button(g.name) { activeGroupId = g.id }
                            .buttonStyle(.borderedProminent)
                            .tint(activeGroupId == g.id ? StudioTheme.brandPrimary : StudioTheme.elevated)
                            .controlSize(.mini)
                    }
                }.padding(.horizontal, 12)
            }
            List {
                let shown = studio.pins.filter { activeGroupId == "all" || $0.groupId == activeGroupId }
                if shown.isEmpty {
                    Text("暂无贴图。免费版支持 \(pinShotFreePinLimit) 张置顶贴图，升级 Pro 解锁无限贴图与高级分组。").font(.caption).foregroundStyle(.secondary)
                } else {
                    ForEach(shown) { pin in
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                Text(pin.title).font(.subheadline.bold())
                                Spacer()
                                Text("\(Int(pin.opacity * 100))%").font(.caption2).foregroundStyle(.secondary)
                            }
                            if pin.isTextCard || pin.imagePath.isEmpty {
                                Text(pin.cardText).font(.caption).padding(10).frame(maxWidth: .infinity, alignment: .leading).background(StudioTheme.elevated).clipShape(RoundedRectangle(cornerRadius: 8))
                            } else if let ui = UIImage(contentsOfFile: pin.imagePath) {
                                Image(uiImage: ui).resizable().scaledToFit().frame(maxHeight: 160).rotationEffect(.degrees(Double(pin.rotationDeg))).opacity(pin.opacity).clipShape(RoundedRectangle(cornerRadius: 8))
                            }
                            HStack(spacing: 6) {
                                Button("全局悬浮") { studio.floatingPin = pin; bannerMessage = "已弹出应用内可拖拽悬浮贴图" }.buttonStyle(.borderedProminent).controlSize(.mini)
                                Button("旋转") { updatePin(pin) { $0.rotationDeg = ($0.rotationDeg + 90) % 360 } }.buttonStyle(.bordered).controlSize(.mini)
                                Button("透度") { updatePin(pin) { $0.opacity = $0.opacity > 0.7 ? 0.55 : ($0.opacity > 0.4 ? 0.3 : 1.0) } }.buttonStyle(.bordered).controlSize(.mini)
                                Button("删除", role: .destructive) { studio.pins.removeAll { $0.id == pin.id }; studio.savePins() }.buttonStyle(.bordered).controlSize(.mini)
                            }
                        }
                    }
                }
            }
        }
    }

    private var clipboardBody: some View {
        VStack(spacing: 8) {
            HStack {
                TextField("搜索全文或拼音首字母", text: $clipSearch).textFieldStyle(.roundedBorder)
                Button("抓取") {
                    if let e = studio.captureSystemClipboard() {
                        bannerMessage = e.isSensitive ? "已记录敏感剪贴板（自动阅后即焚）" : "已抓取系统剪贴板"
                    } else { bannerMessage = "系统剪贴板为空" }
                }.buttonStyle(.borderedProminent).controlSize(.small)
                Button("+ 片段") { showSnippetAlert = true }.buttonStyle(.bordered).controlSize(.small)
            }.padding(.horizontal, 12)

            HStack {
                Text("粘贴队列 (\(studio.pasteQueue.count))").font(.caption.bold())
                Spacer()
                Button(studio.pasteQueueLifo ? "LIFO" : "FIFO") { studio.pasteQueueLifo.toggle() }.buttonStyle(.bordered).controlSize(.mini)
                Button("弹出下一条") {
                    guard !studio.pasteQueue.isEmpty else { return }
                    let item = studio.pasteQueueLifo ? studio.pasteQueue.removeLast() : studio.pasteQueue.removeFirst()
                    UIPasteboard.general.string = item.textContent
                    bannerMessage = "已写入队列下一条到剪贴板（剩余 \(studio.pasteQueue.count) 条）"
                }.buttonStyle(.borderedProminent).controlSize(.mini).disabled(studio.pasteQueue.isEmpty)
            }.padding(.horizontal, 12)

            List {
                let q = clipSearch.trimmingCharacters(in: .whitespaces).lowercased()
                let items = ClipboardStudioEngine.purgeExpiredSensitive(studio.clipboardEntries).filter { e in
                    q.isEmpty || e.textContent.lowercased().contains(q) || PinyinSearchEngine.extractPinyinInitials(e.textContent).contains(q)
                }
                if items.isEmpty {
                    Text("暂无剪贴板历史，点击「抓取」或「+ 片段」快速收录。").font(.caption).foregroundStyle(.secondary)
                } else {
                    ForEach(items) { entry in
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(entry.kind.label).font(.caption2.bold()).foregroundStyle(StudioTheme.brandText)
                                if entry.isSensitive { Text("阅后即焚 · \(entry.sensitiveLabel)").font(.caption2).foregroundStyle(StudioTheme.proText) }
                                Spacer()
                                if entry.pinned { Text("置顶").font(.caption2).foregroundStyle(StudioTheme.success) }
                            }
                            Text(entry.previewText).font(.caption).lineLimit(3)
                            HStack(spacing: 6) {
                                Button("复制") { UIPasteboard.general.string = entry.textContent; bannerMessage = "已复制" }.buttonStyle(.borderedProminent).controlSize(.mini)
                                Button("10 项转换") { transformEntry = entry }.buttonStyle(.bordered).controlSize(.mini)
                                Button("入队") { studio.pasteQueue.append(entry); bannerMessage = "已加入粘贴队列" }.buttonStyle(.bordered).controlSize(.mini)
                                Button("贴图") { createTextPin(title: "剪贴板贴图", text: entry.textContent) }.buttonStyle(.bordered).controlSize(.mini)
                            }
                        }
                    }
                    .onDelete { offsets in
                        studio.clipboardEntries.remove(atOffsets: offsets); studio.saveClipboard()
                    }
                }
            }
        }
    }

    private func createTextPin(title: String, text: String) {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        if !storeKit.isFeatureUnlocked(.unlimitedPin) && studio.pins.count >= pinShotFreePinLimit {
            bannerMessage = "免费版最多置顶 \(pinShotFreePinLimit) 张贴图，升级 Pro 解锁无限贴图"; selectedTab = 4; return
        }
        studio.pins.insert(PinCardItem(title: title, isTextCard: true, cardText: text), at: 0)
        studio.savePins(); bannerMessage = "已置顶新贴图"
    }

    private func updatePin(_ pin: PinCardItem, mutate: (inout PinCardItem) -> Void) {
        if let idx = studio.pins.firstIndex(where: { $0.id == pin.id }) {
            mutate(&studio.pins[idx]); studio.savePins()
        }
    }
}

// MARK: - Tab 2: 1,000-Item History with Offline OCR/Pinyin Search & Staging Shelf

struct HistoryAndShelfView: View {
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var studio: StudioStore
    @Binding var selectedTab: Int
    @Binding var bannerMessage: String

    @State private var subTab = 0
    @State private var query = ""
    @State private var starredOnly = false
    @State private var selectedIds: Set<String> = []
    @State private var batchSheet: IosStudioSheet?
    @State private var batchImages: [UIImage] = []
    @State private var indexing = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 8) {
                Picker("视图", selection: $subTab) {
                    Text("历史图库 (\(studio.history.count))").tag(0)
                    Text("中转暂存篮 (\(studio.stagingShelf.count))").tag(1)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 12)

                if subTab == 0 {
                    HStack {
                        TextField("搜索标题、拼音首字母或图内 OCR 文字", text: $query).textFieldStyle(.roundedBorder)
                        Button(starredOnly ? "★" : "☆") { starredOnly.toggle() }.buttonStyle(.bordered).controlSize(.small)
                        Button(indexing ? "索引中…" : "离线建索引") { runBatchOcrIndex() }.buttonStyle(.bordered).controlSize(.small).disabled(indexing)
                    }.padding(.horizontal, 12)

                    if !selectedIds.isEmpty {
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                Button("取消 (\(selectedIds.count))") { selectedIds.removeAll() }.buttonStyle(.bordered).controlSize(.mini)
                                Button("拼长图") { openBatch(.multiStitch) }.buttonStyle(.borderedProminent).controlSize(.mini)
                                Button("导 PDF") { openBatch(.pdfExport) }.buttonStyle(.borderedProminent).controlSize(.mini)
                                Button("做 SOP") {
                                    if !storeKit.isFeatureUnlocked(.guideExport) { bannerMessage = "图文 SOP 手册导出为 Pro 专业版功能"; selectedTab = 4 }
                                    else { openBatch(.sopBuilder) }
                                }.buttonStyle(.bordered).controlSize(.mini)
                                Button("删除", role: .destructive) {
                                    studio.history.removeAll { selectedIds.contains($0.id) }
                                    studio.saveHistory(); selectedIds.removeAll()
                                }.buttonStyle(.bordered).controlSize(.mini)
                            }.padding(.horizontal, 12)
                        }
                    }

                    List {
                        let matched = studio.history.compactMap { item -> (HistoryRecordItem, String)? in
                            if starredOnly && !item.starred { return nil }
                            guard let hit = PinyinSearchEngine.matchHistoryItem(item, query: query, includeOcr: true) else { return nil }
                            return (item, hit.snippet)
                        }
                        if matched.isEmpty {
                            Text("暂无匹配的历史作品（最高支持本地归档 1,000 条）。").font(.caption).foregroundStyle(.secondary)
                        } else {
                            ForEach(matched, id: \.0.id) { item, snippet in
                                HStack(spacing: 10) {
                                    if let ui = UIImage(contentsOfFile: item.filePath) {
                                        Image(uiImage: ui).resizable().scaledToFill().frame(width: 54, height: 54).clipped().clipShape(RoundedRectangle(cornerRadius: 8))
                                    } else {
                                        RoundedRectangle(cornerRadius: 8).fill(StudioTheme.stage).frame(width: 54, height: 54)
                                    }
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text("\(item.starred ? "★ " : "")\(item.title)").font(.caption.bold()).lineLimit(1)
                                        Text("\(item.kind.label) · \(max(1, item.fileSizeBytes / 1024)) KB").font(.caption2).foregroundStyle(.secondary)
                                        if !snippet.isEmpty && snippet != item.title {
                                            Text(snippet).font(.caption2).foregroundStyle(StudioTheme.brandText).lineLimit(1)
                                        }
                                    }
                                    Spacer()
                                    Button(selectedIds.contains(item.id) ? "✓" : "选") {
                                        if selectedIds.contains(item.id) { selectedIds.remove(item.id) } else { selectedIds.insert(item.id) }
                                    }.buttonStyle(.bordered).controlSize(.mini)
                                }
                                .swipeActions(edge: .trailing) {
                                    Button("删除", role: .destructive) { studio.history.removeAll { $0.id == item.id }; studio.saveHistory() }
                                    Button("暂存篮") {
                                        studio.stagingShelf.insert(StagingShelfItem(title: item.title, previewText: item.kind.label, filePath: item.filePath, historyId: item.id), at: 0)
                                        studio.saveShelf(); bannerMessage = "已加入中转暂存篮"
                                    }.tint(.blue)
                                    Button(item.starred ? "取消收藏" : "收藏") {
                                        if let idx = studio.history.firstIndex(where: { $0.id == item.id }) {
                                            studio.history[idx].starred.toggle(); studio.saveHistory()
                                        }
                                    }.tint(.orange)
                                }
                            }
                        }
                    }
                } else {
                    HStack(spacing: 6) {
                        Button("拼长图") { openShelfBatch(.multiStitch) }.buttonStyle(.borderedProminent).controlSize(.small)
                        Button("导 PDF") { openShelfBatch(.pdfExport) }.buttonStyle(.bordered).controlSize(.small)
                        Button("出 SOP") {
                            if !storeKit.isFeatureUnlocked(.guideExport) { bannerMessage = "图文 SOP 为 Pro 专业版功能"; selectedTab = 4 }
                            else { openShelfBatch(.sopBuilder) }
                        }.buttonStyle(.bordered).controlSize(.small)
                        Button("清空") { studio.stagingShelf.removeAll(); studio.saveShelf() }.buttonStyle(.bordered).tint(.red).controlSize(.small)
                    }.padding(.horizontal, 12)

                    List {
                        if studio.stagingShelf.isEmpty {
                            Text("中转暂存篮为空，左滑历史作品可一键加入暂存篮统一拼接、出 PDF 或做 SOP 手册。").font(.caption).foregroundStyle(.secondary)
                        } else {
                            ForEach(studio.stagingShelf) { s in
                                HStack {
                                    Text(s.title).font(.caption.bold())
                                    Spacer()
                                    Text(s.previewText).font(.caption2).foregroundStyle(.secondary)
                                }
                            }
                            .onDelete { offsets in studio.stagingShelf.remove(atOffsets: offsets); studio.saveShelf() }
                        }
                    }
                }
            }
            .background(StudioTheme.canvas)
            .navigationTitle("历史图库与中转篮")
            .navigationBarTitleDisplayMode(.inline)
        }
        .fullScreenCover(item: $batchSheet) { sh in
            MultiToolStudioSheetView(sheet: sh, images: batchImages, videoURL: nil, onNotify: { bannerMessage = $0 })
        }
    }

    private func openBatch(_ sh: IosStudioSheet) {
        let imgs = studio.history.filter { selectedIds.contains($0.id) }.compactMap { UIImage(contentsOfFile: $0.filePath) }
        guard !imgs.isEmpty else { bannerMessage = "请选择有效图片"; return }
        batchImages = imgs; batchSheet = sh
    }

    private func openShelfBatch(_ sh: IosStudioSheet) {
        let imgs = studio.stagingShelf.compactMap { UIImage(contentsOfFile: $0.filePath) }
        guard !imgs.isEmpty else { bannerMessage = "暂存篮中没有图片素材"; return }
        batchImages = imgs; batchSheet = sh
    }

    private func runBatchOcrIndex() {
        guard storeKit.isFeatureUnlocked(.offlineOcr) else {
            bannerMessage = "端侧离线搜索索引为 Pro 专业版功能"; selectedTab = 4; return
        }
        indexing = true
        Task {
            var count = 0
            for idx in studio.history.indices where studio.history[idx].ocrText.isEmpty && count < 10 {
                if let ui = UIImage(contentsOfFile: studio.history[idx].filePath),
                   case .success(let res) = await StudioImageEngine.recognizeTextOffline(image: ui), !res.fullText.isEmpty {
                    studio.history[idx].ocrText = res.fullText
                    count += 1
                }
            }
            studio.saveHistory(); indexing = false
            bannerMessage = "离线搜索索引完成，新增 \(count) 条图内文字索引"
        }
    }
}

// MARK: - Studio Settings Sections (Dropped directly into PinShotRootView's Settings Form)

struct StudioSettingsSectionsView: View {
    @EnvironmentObject private var studio: StudioStore
    @Binding var bannerMessage: String

    @State private var testStatus = ""
    @State private var showImportAlert = false
    @State private var importJson = ""
    @State private var legalDocMode: String?

    var body: some View {
        Section("全端统一免费 / Pro 权益一览") {
            tierRow("15 项标注含手动马赛克/模糊、像素取色、离线扫码", free: true)
            tierRow("5 张贴图、智能剪贴板、多图 PDF、双图对比、提词器", free: true)
            tierRow("全格式本地视频与无损音乐影院播放", free: true)
            tierRow("无限贴图分组、高清录屏与视频转 GIF、滚动长图", free: false)
            tierRow("端侧离线识字脱敏、美化水印、SOP、图床、AI 字幕海报墙", free: false)
        }

        Section("导出格式与命名模板") {
            Picker("默认图片格式", selection: $studio.studioPrefs.exportFormat) {
                ForEach(ExportImageFormat.allCases, id: \.self) { f in Text(f.label).tag(f) }
            }
            TextField("文件名模板", text: $studio.studioPrefs.filenameTemplate)
                .autocorrectionDisabled().textInputAutocapitalization(.never)
            Text("预览：\(FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "Shot", seq: studio.studioPrefs.filenameSeq)).\(studio.studioPrefs.exportFormat.ext)")
                .font(.caption2.monospaced()).foregroundStyle(StudioTheme.brandText)
            Button("保存导出与剪贴板偏好") {
                studio.saveStudioPrefs()
                bannerMessage = "导出与命名偏好已保存"
            }
        }

        Section("个人图床与云同步 (WebDAV / S3 / HTTP)") {
            Toggle("启用个人图床上传", isOn: $studio.cloudConfig.enabled)
            Picker("协议类型", selection: $studio.cloudConfig.provider) {
                ForEach(ImageUploadProvider.allCases, id: \.self) { p in Text(p.label).tag(p) }
            }
            TextField("服务地址 Endpoint (https://...)", text: $studio.cloudConfig.endpoint)
                .autocorrectionDisabled().textInputAutocapitalization(.never)
            if studio.cloudConfig.provider == .s3Compatible {
                TextField("Bucket", text: $studio.cloudConfig.bucket).autocorrectionDisabled().textInputAutocapitalization(.never)
                TextField("Region (如 auto / cn-hangzhou)", text: $studio.cloudConfig.region).autocorrectionDisabled().textInputAutocapitalization(.never)
            }
            TextField("用户名 / Access Key", text: $studio.cloudConfig.accessKeyOrUser).autocorrectionDisabled().textInputAutocapitalization(.never)
            SecureField("密码 / Secret Key（系统钥匙串加密）", text: $studio.cloudConfig.secretKeyOrPass)
            TextField("公开访问域名（可选）", text: $studio.cloudConfig.publicBaseUrl).autocorrectionDisabled().textInputAutocapitalization(.never)
            Picker("复制链接格式", selection: $studio.cloudConfig.linkFormat) {
                ForEach(UploadLinkFormat.allCases, id: \.self) { lf in Text(lf.label).tag(lf) }
            }
            if !testStatus.isEmpty { Text(testStatus).font(.caption).foregroundStyle(StudioTheme.brandText) }
            HStack {
                Button("测试连接") {
                    Task {
                        let r = await CloudUploadAndTranslateService.testConnection(studio.cloudConfig)
                        switch r {
                        case .success(let m): testStatus = m
                        case .failure(let e): testStatus = "失败：\(e.localizedDescription)"
                        }
                    }
                }
                Spacer()
                Button("加密保存图床") {
                    studio.saveCloudConfig(studio.cloudConfig)
                    bannerMessage = "图床凭据已加密保存到系统钥匙串"
                }.bold()
            }
        }

        Section("AI 文本翻译与配置备份") {
            TextField("翻译接口 (Ollama / OpenAI 兼容)", text: $studio.translateEndpoint).autocorrectionDisabled().textInputAutocapitalization(.never)
            TextField("翻译模型名 (如 qwen2.5:7b)", text: $studio.translateModel).autocorrectionDisabled().textInputAutocapitalization(.never)
            SecureField("API Key（本地 Ollama 可留空）", text: $studio.translateApiKey)
            Button("保存翻译配置") {
                studio.saveTranslateConfig(endpoint: studio.translateEndpoint, apiKey: studio.translateApiKey, model: studio.translateModel)
                bannerMessage = "AI 翻译配置已加密保存"
            }
            Button("复制配置备份 JSON") {
                UIPasteboard.general.string = studio.exportBackupJson()
                bannerMessage = "已复制偏好设置、色板与贴图分组 JSON"
            }
            Button("从 JSON 恢复配置") { showImportAlert = true }
            Button("离线阅读隐私政策") { legalDocMode = "privacy" }
            Button("离线阅读用户协议") { legalDocMode = "terms" }
        }
        .alert("恢复 PinShot 备份 JSON", isPresented: $showImportAlert) {
            TextField("粘贴备份 JSON", text: $importJson)
            Button("取消", role: .cancel) {}
            Button("恢复") {
                switch studio.importBackupJson(importJson) {
                case .success(let m): bannerMessage = m
                case .failure(let e): bannerMessage = e.localizedDescription
                }
                importJson = ""
            }
        }
        .sheet(isPresented: Binding(get: { legalDocMode != nil }, set: { if !$0 { legalDocMode = nil } })) {
            NavigationStack {
                ScrollView {
                    Text(legalDocMode == "privacy" ? IosOfflineLegalDocs.privacyPolicy : IosOfflineLegalDocs.termsOfService)
                        .font(.footnote).padding(16)
                }
                .navigationTitle(legalDocMode == "privacy" ? "隐私政策（离线版）" : "用户协议（离线版）")
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("关闭") { legalDocMode = nil } } }
            }
        }
    }

    private func tierRow(_ title: String, free: Bool) -> some View {
        HStack {
            Text(title).font(.caption)
            Spacer()
            Text(free ? "永久免费" : "Pro 专业版")
                .font(.caption2.bold())
                .foregroundStyle(free ? StudioTheme.success : StudioTheme.proText)
        }
    }
}

// MARK: - In-App Draggable Floating Pin Overlay HUD with Edge-Peek, Animated GIF & PiP Toggle (iPhone & iPad)

struct FloatingPinOverlayHUD: View {
    let pin: PinCardItem
    let onClose: () -> Void
    @State private var offset = CGSize(width: 0, height: -120)
    @State private var dragDelta = CGSize.zero
    @State private var opacity: Double = 0.96
    @State private var isEdgeDocked: Bool = false
    @State private var dockedRight: Bool = true
    @State private var isPipCompact: Bool = false
    @State private var gifPlaying: Bool = true
    @State private var gifFrameIndex: Int = 0
    @State private var gifFrames: [UIImage] = []

    var body: some View {
        Group {
            if isEdgeDocked {
                edgePeekPill
            } else {
                expandedPinCard
            }
        }
        .offset(x: targetOffsetX, y: offset.height + dragDelta.height)
        .gesture(dragGesture)
        .task(id: pin.imagePath) {
            await loadAnimatedFramesIfGif()
        }
        .task(id: gifPlaying) {
            await runGifPlaybackLoop()
        }
    }

    private var targetOffsetX: CGFloat {
        if isEdgeDocked {
            let halfW = UIScreen.main.bounds.width * 0.5
            return dockedRight ? (halfW - 18) : -(halfW - 18)
        }
        return offset.width + dragDelta.width
    }

    @ViewBuilder
    private var edgePeekPill: some View {
        Button {
            withAnimation(.spring(response: 0.28, dampingFraction: 0.8)) {
                isEdgeDocked = false
            }
        } label: {
            Text(dockedRight ? "◀\n贴" : "▶\n贴")
                .font(.caption2.bold())
                .foregroundStyle(.white)
                .multilineTextAlignment(.center)
                .frame(width: 28, height: 64)
                .background(StudioTheme.brandPrimary.opacity(0.92))
                .clipShape(RoundedRectangle(cornerRadius: 14))
                .overlay(RoundedRectangle(cornerRadius: 14).stroke(StudioTheme.brandText, lineWidth: 1))
        }
    }

    @ViewBuilder
    private var expandedPinCard: some View {
        VStack(alignment: .leading, spacing: 6) {
            pinHeaderRow
            pinBodyContent
        }
        .padding(8)
        .frame(width: isPipCompact ? 156 : 232)
        .background(StudioTheme.card.opacity(0.95))
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(StudioTheme.brandText, lineWidth: 1.5))
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .opacity(opacity)
        .shadow(radius: 10)
    }

    @ViewBuilder
    private var pinHeaderRow: some View {
        HStack(spacing: 6) {
            Text(pin.title).font(.caption2.bold()).foregroundStyle(.white).lineLimit(1)
            Spacer()
            if gifFrames.count > 1 {
                Button(gifPlaying ? "⏸" : "▶") { gifPlaying.toggle() }
                    .font(.caption2).foregroundStyle(StudioTheme.brandText)
            }
            Button(isPipCompact ? "扩" : "画中画") { isPipCompact.toggle() }
                .font(.caption2).foregroundStyle(StudioTheme.brandText)
            Button("藏") {
                dockedRight = offset.width >= 0
                isEdgeDocked = true
            }
            .font(.caption2).foregroundStyle(StudioTheme.brandText)
            Button("透") { opacity = opacity > 0.7 ? 0.5 : 0.96 }
                .font(.caption2).foregroundStyle(StudioTheme.brandText)
            Button("✕") { onClose() }
                .font(.caption2.bold()).foregroundStyle(StudioTheme.danger)
        }
    }

    @ViewBuilder
    private var pinBodyContent: some View {
        if pin.isTextCard || pin.imagePath.isEmpty {
            Text(pin.cardText).font(.caption).foregroundStyle(.white).lineLimit(isPipCompact ? 3 : 6)
        } else if !gifFrames.isEmpty {
            let img = gifFrames[gifFrameIndex % gifFrames.count]
            Image(uiImage: img)
                .resizable()
                .scaledToFit()
                .frame(maxWidth: isPipCompact ? 140 : 216, maxHeight: isPipCompact ? 120 : 200)
                .clipShape(RoundedRectangle(cornerRadius: 8))
        } else if let ui = UIImage(contentsOfFile: pin.imagePath) {
            Image(uiImage: ui)
                .resizable()
                .scaledToFit()
                .frame(maxWidth: isPipCompact ? 140 : 216, maxHeight: isPipCompact ? 120 : 200)
                .clipShape(RoundedRectangle(cornerRadius: 8))
        }
    }

    private var dragGesture: some Gesture {
        DragGesture()
            .onChanged { dragDelta = $0.translation }
            .onEnded { v in
                offset.width += v.translation.width
                offset.height += v.translation.height
                dragDelta = .zero
                let snapEdge = UIScreen.main.bounds.width * 0.42
                if abs(offset.width) >= snapEdge {
                    dockedRight = offset.width >= 0
                    isEdgeDocked = true
                }
            }
    }

    private func loadAnimatedFramesIfGif() async {
        guard !pin.imagePath.isEmpty,
              let data = try? Data(contentsOf: URL(fileURLWithPath: pin.imagePath)),
              let src = CGImageSourceCreateWithData(data as CFData, nil) else {
            gifFrames = []
            return
        }
        let count = CGImageSourceGetCount(src)
        guard count > 1 else {
            gifFrames = []
            return
        }
        var imgs: [UIImage] = []
        for idx in 0..<min(count, 60) {
            if let cg = CGImageSourceCreateImageAtIndex(src, idx, nil) {
                imgs.append(UIImage(cgImage: cg))
            }
        }
        gifFrames = imgs
    }

    private func runGifPlaybackLoop() async {
        while gifPlaying && !Task.isCancelled {
            try? await Task.sleep(nanoseconds: 120_000_000)
            if gifFrames.count > 1 {
                gifFrameIndex = (gifFrameIndex + 1) % gifFrames.count
            }
        }
    }
}
