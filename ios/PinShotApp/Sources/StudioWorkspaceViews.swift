import PhotosUI
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

enum IosStudioSheet: String, Identifiable {
    case annotate, photoEditor, ocrTranslate, colorPicker, qrScanner
    case multiStitch, scrollStitch, pdfExport, sopBuilder, splitCompare, videoToGif, teleprompter
    var id: String { rawValue }
}

struct StudioLaunchpadView: View {
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var studio: StudioStore
    @StateObject private var recorder = IosScreenRecorderController()

    @Binding var selectedTab: Int
    @Binding var bannerMessage: String
    var onOpenStandaloneViewer: () -> Void = {}
    var onOpenDocScanner: (Int) -> Void = { _ in }

    @State private var activeSheet: IosStudioSheet?
    @State private var pendingSingleTool: IosStudioSheet = .annotate
    @State private var pendingMultiTool: IosStudioSheet = .multiStitch
    @State private var activeImage: UIImage?
    @State private var activeBasePath: String = ""
    @State private var activeAnnotations: [AnnotationItem] = []
    @State private var multiImages: [UIImage] = []
    @State private var selectedVideoURL: URL?

    @State private var showSinglePhotoPicker = false
    @State private var singlePickerItem: PhotosPickerItem?
    @State private var showMultiPhotoPicker = false
    @State private var multiPickerItems: [PhotosPickerItem] = []
    @State private var showVideoImporter = false
    @State private var recordWithMic = true

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(spacing: 12) {
                    heroCard
                    docScannerFeaturedCard
                    toolboxCard
                    screenRecordCard
                    quickCountersRow
                    if !studio.history.isEmpty { recentStrip }
                    if !studio.swatches.isEmpty { swatchStrip }
                }
                .padding(12)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("瞬贴 PinShot 工作台")
            .navigationBarTitleDisplayMode(.inline)
        }
        .photosPicker(isPresented: $showSinglePhotoPicker, selection: $singlePickerItem, matching: .images)
        .photosPicker(isPresented: $showMultiPhotoPicker, selection: $multiPickerItems, maxSelectionCount: 25, matching: .images)
        .onChange(of: singlePickerItem) { item in
            guard let item else { return }
            singlePickerItem = nil
            Task {
                if let data = try? await item.loadTransferable(type: Data.self), let img = UIImage(data: data) {
                    let saved = studio.writeImageFile(img, prefix: "import")
                    activeImage = img
                    activeBasePath = saved?.path ?? ""
                    activeAnnotations = []
                    activeSheet = pendingSingleTool
                } else {
                    bannerMessage = "读取相册图片失败"
                }
            }
        }
        .onChange(of: multiPickerItems) { items in
            guard !items.isEmpty else { return }
            let snapshot = items
            multiPickerItems = []
            Task {
                var loaded: [UIImage] = []
                for it in snapshot {
                    if let d = try? await it.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                        loaded.append(img)
                    }
                }
                guard !loaded.isEmpty else { return }
                multiImages = loaded
                activeSheet = pendingMultiTool
            }
        }
        .fileImporter(isPresented: $showVideoImporter, allowedContentTypes: [.movie, .mpeg4Movie, .quickTimeMovie]) { res in
            if case .success(let url) = res {
                let accessed = url.startAccessingSecurityScopedResource()
                defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                let localCopy = studio.exportsDir.appendingPathComponent("vid_\(UUID().uuidString.prefix(6)).\(url.pathExtension.isEmpty ? "mp4" : url.pathExtension)")
                try? FileManager.default.copyItem(at: url, to: localCopy)
                selectedVideoURL = localCopy
                activeSheet = .videoToGif
            }
        }
        .onAppear {
            consumePendingIncomingImage()
        }
        .onChange(of: studio.pendingIncomingImagePath) { _ in
            consumePendingIncomingImage()
        }
        .fullScreenCover(item: $activeSheet) { sheet in
            switch sheet {
            case .annotate:
                if let img = activeImage {
                    AnnotationStudioSheetView(
                        baseImage: img,
                        initialAnnotations: activeAnnotations,
                        baseImagePath: activeBasePath,
                        onRequirePro: { msg in bannerMessage = msg; activeSheet = nil; selectedTab = 4 },
                        onNotify: { bannerMessage = $0 },
                        onSwitchSheet: { nextImg, nextSheet in activeImage = nextImg; activeSheet = nextSheet }
                    )
                }
            case .photoEditor:
                if let img = activeImage {
                    PhotoEditorStudioSheetView(sourceImage: img, onNotify: { bannerMessage = $0 })
                }
            case .ocrTranslate:
                if let img = activeImage {
                    OcrAndTranslateStudioSheetView(
                        image: img,
                        onOpenRedactions: { redactions in
                            activeAnnotations = redactions
                            activeSheet = .annotate
                        },
                        onNotify: { bannerMessage = $0 }
                    )
                }
            case .colorPicker:
                if let img = activeImage {
                    ColorPickerStudioSheetView(image: img, onNotify: { bannerMessage = $0 })
                }
            case .qrScanner:
                if let img = activeImage {
                    QrScannerStudioSheetView(image: img, onNotify: { bannerMessage = $0 })
                }
            default:
                MultiToolStudioSheetView(
                    sheet: sheet,
                    images: multiImages,
                    videoURL: selectedVideoURL,
                    onNotify: { bannerMessage = $0 }
                )
            }
        }
    }

    private var heroCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("全端统一桌面级创作套件").font(.headline).foregroundStyle(StudioTheme.textPrimary)
                    Text("极速看图 · 15 项标注打码 · 抠图证件照 · 端侧识字 · 贴图剪贴").font(.caption).foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                Button { selectedTab = 4 } label: {
                    Text(storeKit.isProUnlocked ? "PRO 专业版" : "免费版 · 升 Pro")
                        .font(.caption2.bold())
                        .foregroundStyle(storeKit.isProUnlocked ? StudioTheme.proText : StudioTheme.brandText)
                        .padding(.horizontal, 8).padding(.vertical, 4)
                        .background(storeKit.isProUnlocked ? StudioTheme.proBg : StudioTheme.brandPrimary.opacity(0.2))
                        .clipShape(Capsule())
                }
            }
            HStack(spacing: 8) {
                Button {
                    onOpenStandaloneViewer()
                } label: {
                    Text("极速看图（独立）").frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                Button {
                    pendingSingleTool = .annotate; showSinglePhotoPicker = true
                } label: {
                    Text("标注打码").frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
                Button {
                    pendingSingleTool = .photoEditor; showSinglePhotoPicker = true
                } label: {
                    Text("精修调色").frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }
        }
        .padding(14)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var docScannerFeaturedCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Image(systemName: "doc.viewfinder")
                            .font(.subheadline.bold())
                            .foregroundStyle(StudioTheme.brandText)
                        Text("文档扫描与格式转换")
                            .font(.subheadline.bold())
                            .foregroundStyle(StudioTheme.textPrimary)
                    }
                    Text("连拍自动纠偏 · 8 种增强滤镜 · 高精度识字表格 · PDF/Word/Excel 互转 · 网盘同步")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                Button("进入") {
                    onOpenDocScanner(0)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            }

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                docShortcutTile("文档扫描", "书籍拆页·证件A4", "doc.viewfinder") { onOpenDocScanner(0) }
                docShortcutTile("识字与公式", "公式表格·双栏还原", "function") { onOpenDocScanner(1) }
                docShortcutTile("PDF 精编转换", "涂改盖章·互转加密", "arrow.triangle.2.circlepath") { onOpenDocScanner(2) }
                docShortcutTile("网盘双向同步", "自动续期·云端文档库", "icloud.and.arrow.up") { onOpenDocScanner(3) }
            }

            docShortcutTile("专项效率工具箱", "批量发票报销汇总 · 合同防篡改比对 · 拍照计数 · 名片转通讯录", "briefcase.fill") {
                onOpenDocScanner(4)
            }
        }
        .padding(14)
        .background(StudioTheme.card)
        .overlay(
            RoundedRectangle(cornerRadius: 14)
                .stroke(StudioTheme.brandPrimary.opacity(0.35), lineWidth: 1)
        )
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func docShortcutTile(_ title: String, _ sub: String, _ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: icon)
                    .font(.subheadline.bold())
                    .foregroundStyle(StudioTheme.brandText)
                    .frame(width: 24)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                        .lineLimit(1)
                    Text(sub)
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .padding(9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(StudioTheme.elevated)
            .clipShape(RoundedRectangle(cornerRadius: 10))
        }
    }

    private var toolboxCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("全能工具箱（含 7Z/RAR 解锁 · 无损 PDF 签章 · 4MB 云秒传 · 人声伴奏 · HDR 影院）")
                .font(.caption.bold()).foregroundStyle(StudioTheme.brandText)
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                toolTile("15 项标注·美化", "免费马赛克与模糊", false) { pendingSingleTool = .annotate; showSinglePhotoPicker = true }
                toolTile("12 滤镜照片精修", "11 项调色与裁剪", false) { pendingSingleTool = .photoEditor; showSinglePhotoPicker = true }
                toolTile("端侧离线识字", "智能脱敏·表格·翻译", !storeKit.isProUnlocked) {
                    if !storeKit.isFeatureUnlocked(.offlineOcr) { bannerMessage = "端侧离线识字与智能脱敏为 Pro 专业版功能"; selectedTab = 4 }
                    else { pendingSingleTool = .ocrTranslate; showSinglePhotoPicker = true }
                }
                toolTile("16× 像素取色", "WCAG · Tailwind · 色阶", false) { pendingSingleTool = .colorPicker; showSinglePhotoPicker = true }
                toolTile("离线二维码扫码", "Wi-Fi 与安全链接", false) { pendingSingleTool = .qrScanner; showSinglePhotoPicker = true }
                toolTile("多图拼接长图", "纵向/横向自由拼", false) { pendingMultiTool = .multiStitch; showMultiPhotoPicker = true }
                toolTile("滚动长图拼接", "自动去顶栏无缝拼", !storeKit.isProUnlocked) {
                    if !storeKit.isFeatureUnlocked(.longScreenshot) { bannerMessage = "滚动长图智能拼接为 Pro 专业版功能"; selectedTab = 4 }
                    else { pendingMultiTool = .scrollStitch; showMultiPhotoPicker = true }
                }
                toolTile("多图导出 PDF", "原图自适应 / A4", false) { pendingMultiTool = .pdfExport; showMultiPhotoPicker = true }
                toolTile("图文 SOP 手册", "HTML / MD 离线导出", !storeKit.isProUnlocked) {
                    if !storeKit.isFeatureUnlocked(.guideExport) { bannerMessage = "图文 SOP 手册导出为 Pro 专业版功能"; selectedTab = 4 }
                    else { pendingMultiTool = .sopBuilder; showMultiPhotoPicker = true }
                }
                toolTile("双图卷帘对比", "滑块对比像素差异", false) { pendingMultiTool = .splitCompare; showMultiPhotoPicker = true }
                toolTile("视频转循环 GIF", "256色流畅循环动图", !storeKit.isProUnlocked) {
                    if !storeKit.isFeatureUnlocked(.screenRecord) { bannerMessage = "视频转 GIF 为 Pro 专业版功能"; selectedTab = 4 }
                    else { showVideoImporter = true }
                }
                toolTile("全屏提词器", "平滑滚屏·镜像模式", false) { activeSheet = .teleprompter }
            }
        }
        .padding(14)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func toolTile(_ title: String, _ sub: String, _ pro: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 3) {
                HStack {
                    Text(title).font(.caption.bold()).foregroundStyle(StudioTheme.textPrimary).lineLimit(1)
                    Spacer()
                    if pro { Text("PRO").font(.system(size: 9, weight: .bold)).foregroundStyle(StudioTheme.proText) }
                }
                Text(sub).font(.caption2).foregroundStyle(StudioTheme.textMuted).lineLimit(1)
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(StudioTheme.elevated)
            .clipShape(RoundedRectangle(cornerRadius: 10))
        }
    }

    private var screenRecordCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("高清屏幕录制 (MP4)").font(.subheadline.bold()).foregroundStyle(StudioTheme.textPrimary)
                Spacer()
                if !storeKit.isProUnlocked { Text("PRO").font(.caption2.bold()).foregroundStyle(StudioTheme.proText) }
            }
            Toggle("同步录制麦克风语音", isOn: $recordWithMic).font(.caption)
            Button(recorder.isRecording ? "停止录屏并保存到历史" : "开始高清屏幕录制") {
                if !recorder.isRecording && !storeKit.isFeatureUnlocked(.screenRecord) {
                    bannerMessage = "高清录屏为 Pro 专业版功能"; selectedTab = 4; return
                }
                let fname = "\(FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "Record", seq: studio.studioPrefs.filenameSeq)).mp4"
                let outURL = studio.exportsDir.appendingPathComponent(fname)
                recorder.toggleRecording(withMicrophone: recordWithMic, outputURL: outURL) { res in
                    if case .success(let saved) = res {
                        let sz = (try? FileManager.default.attributesOfItem(atPath: saved.path)[.size] as? Int64) ?? 0
                        studio.addHistory(HistoryRecordItem(kind: .video, title: fname, filePath: saved.path, fileSizeBytes: sz))
                        bannerMessage = "录屏已保存到历史图库：\(fname)"
                    } else if case .failure(let err) = res {
                        bannerMessage = err.localizedDescription
                    }
                }
            }
            .buttonStyle(.borderedProminent)
            .tint(recorder.isRecording ? StudioTheme.danger : StudioTheme.brandPrimary)
            .frame(maxWidth: .infinity)
        }
        .padding(14)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var quickCountersRow: some View {
        HStack(spacing: 8) {
            statTile("极速看图", "全格式") { selectedTab = 1 }
            statTile("贴图/剪贴", "\(studio.pins.count)/\(studio.clipboardEntries.count)") { selectedTab = 2 }
            statTile("历史/暂存", "\(studio.history.count)/\(studio.stagingShelf.count)") { selectedTab = 2 }
            statTile("全能影音", "全格式") { selectedTab = 3 }
        }
    }

    private func statTile(_ title: String, _ val: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 2) {
                Text(title).font(.caption2).foregroundStyle(StudioTheme.textMuted)
                Text(val).font(.subheadline.bold()).foregroundStyle(StudioTheme.brandText)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 10)
            .background(StudioTheme.card)
            .clipShape(RoundedRectangle(cornerRadius: 10))
        }
    }

    private var recentStrip: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("最近作品 (\(studio.history.count))").font(.subheadline.bold())
                Spacer()
                Button("全部") { selectedTab = 2 }.font(.caption)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(studio.history.prefix(8)) { item in
                        Button {
                            let src = item.baseImagePath.isEmpty ? item.filePath : item.baseImagePath
                            if let img = UIImage(contentsOfFile: src) {
                                activeImage = img; activeBasePath = src
                                activeAnnotations = (try? JSONDecoder().decode([AnnotationItem].self, from: Data(item.annotationsJson.utf8))) ?? []
                                activeSheet = .annotate
                            }
                        } label: {
                            VStack(alignment: .leading, spacing: 4) {
                                if let ui = UIImage(contentsOfFile: item.filePath) {
                                    Image(uiImage: ui).resizable().scaledToFill().frame(width: 96, height: 68).clipped().clipShape(RoundedRectangle(cornerRadius: 8))
                                } else {
                                    RoundedRectangle(cornerRadius: 8).fill(StudioTheme.stage).frame(width: 96, height: 68)
                                }
                                Text(item.title).font(.caption2).lineLimit(1).frame(width: 96, alignment: .leading)
                            }
                            .padding(6).background(StudioTheme.elevated).clipShape(RoundedRectangle(cornerRadius: 10))
                        }
                    }
                }
            }
        }
        .padding(14).background(StudioTheme.card).clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var swatchStrip: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("最近取色板 (\(studio.swatches.count))").font(.subheadline.bold())
                Spacer()
                Button("复制 CSS") {
                    UIPasteboard.general.string = ColorToolkit.exportSwatchesCss(studio.swatches)
                    bannerMessage = "已复制 CSS 变量色板"
                }.font(.caption)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(studio.swatches.prefix(12)) { sw in
                        Button {
                            UIPasteboard.general.string = sw.hex
                            bannerMessage = "已复制色值 \(sw.hex)"
                        } label: {
                            HStack(spacing: 6) {
                                Circle().fill(Color(uiColor: UIColor(pinHex: sw.hex))).frame(width: 16, height: 16)
                                Text(sw.hex).font(.caption.monospaced())
                            }
                            .padding(.horizontal, 8).padding(.vertical, 5)
                            .background(StudioTheme.elevated).clipShape(RoundedRectangle(cornerRadius: 8))
                        }
                    }
                }
            }
        }
        .padding(14).background(StudioTheme.card).clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func consumePendingIncomingImage() {
        guard let path = studio.pendingIncomingImagePath, !path.isEmpty else { return }
        studio.pendingIncomingImagePath = nil
        if let img = UIImage(contentsOfFile: path) {
            activeImage = img
            activeBasePath = path
            activeAnnotations = []
            activeSheet = .annotate
        }
    }
}

// MARK: - 15-Tool Interactive Annotation & Beautify Studio Sheet

struct AnnotationStudioSheetView: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var studio: StudioStore

    let baseImage: UIImage
    let initialAnnotations: [AnnotationItem]
    let baseImagePath: String
    let onRequirePro: (String) -> Void
    let onNotify: (String) -> Void
    let onSwitchSheet: (UIImage, IosStudioSheet) -> Void

    @State private var annotations: [AnnotationItem] = []
    @State private var redoStack: [AnnotationItem] = []
    @State private var activeTool: AnnotationToolId = .rect
    @State private var activeColorHex: String = "#EF4444"
    @State private var strokeWidth: Double = 6
    @State private var stepCounter: Int = 1
    @State private var beautify = BeautifyConfig()
    @State private var showBeautify = false
    @State private var previewImage: UIImage?
    @State private var draftItem: AnnotationItem?
    @State private var showTextPrompt = false
    @State private var pendingTextPoint = CGPoint.zero
    @State private var textInput = ""
    @State private var busyNote = ""

    private let palette = ["#EF4444", "#F59E0B", "#22C55E", "#3B82F6", "#A855F7", "#FFFFFF", "#0F172A"]

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if !busyNote.isEmpty {
                    Text(busyNote).font(.caption).foregroundStyle(StudioTheme.brandText).padding(6).frame(maxWidth: .infinity).background(StudioTheme.brandPrimary.opacity(0.18))
                }
                GeometryReader { geo in
                    let img = previewImage ?? baseImage
                    ZStack {
                        StudioTheme.stage
                        Image(uiImage: img)
                            .resizable()
                            .scaledToFit()
                            .frame(width: geo.size.width, height: geo.size.height)
                            .contentShape(Rectangle())
                            .gesture(
                                DragGesture(minimumDistance: 0)
                                    .onChanged { val in
                                        let pt = mapPoint(val.location, viewSize: geo.size, imageSize: baseImage.size)
                                        let start = mapPoint(val.startLocation, viewSize: geo.size, imageSize: baseImage.size)
                                        if activeTool == .stepNumber || activeTool == .text || activeTool == .select { return }
                                        if activeTool.isPro && !storeKit.isFeatureUnlocked(.advancedAnnotation) {
                                            onRequirePro("\(activeTool.label)为 Pro 专业版功能")
                                            return
                                        }
                                        if var cur = draftItem {
                                            cur.endX = pt.x; cur.endY = pt.y
                                            if cur.tool == .pen || cur.tool == .highlight { cur.points.append(Vec2D(x: pt.x, y: pt.y)) }
                                            draftItem = cur
                                        } else {
                                            draftItem = AnnotationItem(tool: activeTool, colorHex: activeColorHex, strokeWidth: strokeWidth, startX: start.x, startY: start.y, endX: pt.x, endY: pt.y, points: [Vec2D(x: start.x, y: start.y)])
                                        }
                                        refreshPreview()
                                    }
                                    .onEnded { val in
                                        let pt = mapPoint(val.location, viewSize: geo.size, imageSize: baseImage.size)
                                        if activeTool == .stepNumber {
                                            if !storeKit.isFeatureUnlocked(.advancedAnnotation) { onRequirePro("步骤序号为 Pro 专业版功能"); return }
                                            annotations.append(AnnotationItem(tool: .stepNumber, colorHex: activeColorHex, strokeWidth: strokeWidth, startX: pt.x, startY: pt.y, stepNumber: stepCounter))
                                            stepCounter += 1; redoStack.removeAll(); refreshPreview(); return
                                        }
                                        if activeTool == .text {
                                            pendingTextPoint = pt; textInput = ""; showTextPrompt = true; return
                                        }
                                        if let fin = draftItem {
                                            annotations.append(fin); redoStack.removeAll(); draftItem = nil; refreshPreview()
                                        }
                                    }
                            )
                    }
                }

                if showBeautify {
                    beautifyPanel
                }

                VStack(spacing: 8) {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(AnnotationToolId.allCases.filter { $0 != .select }, id: \.self) { t in
                                Button { activeTool = t } label: {
                                    Text(t.isPro && !storeKit.isProUnlocked ? "\(t.label) PRO" : t.label)
                                        .font(.caption.bold())
                                        .padding(.horizontal, 10).padding(.vertical, 6)
                                        .background(activeTool == t ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                        .foregroundStyle(.white)
                                        .clipShape(RoundedRectangle(cornerRadius: 8))
                                }
                            }
                        }
                    }

                    HStack(spacing: 8) {
                        ForEach(palette, id: \.self) { hex in
                            Circle()
                                .fill(Color(uiColor: UIColor(pinHex: hex)))
                                .frame(width: 22, height: 22)
                                .overlay(Circle().stroke(Color.white, lineWidth: activeColorHex == hex ? 2.5 : 0.8))
                                .onTapGesture { activeColorHex = hex }
                        }
                        Slider(value: $strokeWidth, in: 2...24)
                    }

                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            Button("一键智能脱敏") { runSmartRedaction() }.buttonStyle(.bordered).controlSize(.small)
                            Button("美化·水印") {
                                if !showBeautify && !storeKit.isFeatureUnlocked(.advancedAnnotation) {
                                    onRequirePro("截图美化与自定义水印为 Pro 专业版功能")
                                } else { showBeautify.toggle() }
                            }.buttonStyle(.bordered).controlSize(.small)
                            Button("离线识字") { onSwitchSheet(previewImage ?? baseImage, .ocrTranslate) }.buttonStyle(.bordered).controlSize(.small)
                            Button("照片精修") { onSwitchSheet(previewImage ?? baseImage, .photoEditor) }.buttonStyle(.bordered).controlSize(.small)
                            Button("置顶贴图") { pinRendered() }.buttonStyle(.bordered).controlSize(.small)
                            Button("存相册") { saveToPhotos() }.buttonStyle(.bordered).controlSize(.small)
                            Button("上传图床") { uploadRendered() }.buttonStyle(.bordered).controlSize(.small)
                        }
                    }
                }
                .padding(10)
                .background(StudioTheme.card)
            }
            .navigationTitle("标注与美化")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("关闭") { dismiss() } }
                ToolbarItemGroup(placement: .confirmationAction) {
                    Button("撤销") { if let last = annotations.popLast() { redoStack.append(last); refreshPreview() } }.disabled(annotations.isEmpty)
                    Button("重做") { if let it = redoStack.popLast() { annotations.append(it); refreshPreview() } }.disabled(redoStack.isEmpty)
                    Button("保存") { saveAndClose() }.bold()
                }
            }
        }
        .onAppear {
            annotations = initialAnnotations
            stepCounter = annotations.filter { $0.tool == .stepNumber }.count + 1
            refreshPreview()
        }
        .alert("添加文字标注", isPresented: $showTextPrompt) {
            TextField("输入标注文字", text: $textInput)
            Button("取消", role: .cancel) {}
            Button("添加") {
                if !textInput.trimmingCharacters(in: .whitespaces).isEmpty {
                    annotations.append(AnnotationItem(tool: .text, colorHex: activeColorHex, startX: pendingTextPoint.x, startY: pendingTextPoint.y, text: textInput, fontSize: max(22, strokeWidth * 4), backgroundColorHex: "#CC0F172A"))
                    redoStack.removeAll(); refreshPreview()
                }
            }
        }
    }

    private var beautifyPanel: some View {
        VStack(spacing: 6) {
            Toggle("启用渐变背景与圆角阴影", isOn: $beautify.enabled).font(.caption).onChange(of: beautify.enabled) { _ in refreshPreview() }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(defaultBeautifyPresets) { p in
                        Button(p.name) {
                            beautify.enabled = true; beautify.presetId = p.id; beautify.gradientStart = p.gradientStart; beautify.gradientEnd = p.gradientEnd; beautify.autoEdgeGradient = false
                            refreshPreview()
                        }.buttonStyle(.bordered).controlSize(.mini)
                    }
                    Button("窗口栏") { beautify.enabled = true; beautify.showWindowChrome.toggle(); refreshPreview() }.buttonStyle(.bordered).controlSize(.mini)
                    Button("边缘取色") { beautify.enabled = true; beautify.autoEdgeGradient.toggle(); refreshPreview() }.buttonStyle(.bordered).controlSize(.mini)
                }
            }
            TextField("平铺防盗图水印文字", text: $beautify.watermark.text)
                .textFieldStyle(.roundedBorder)
                .onChange(of: beautify.watermark.text) { v in
                    beautify.watermark.enabled = !v.trimmingCharacters(in: .whitespaces).isEmpty
                    refreshPreview()
                }
        }
        .padding(10).background(StudioTheme.elevated)
    }

    private func mapPoint(_ pt: CGPoint, viewSize: CGSize, imageSize: CGSize) -> CGPoint {
        let scale = min(viewSize.width / max(1, imageSize.width), viewSize.height / max(1, imageSize.height))
        let dw = imageSize.width * scale; let dh = imageSize.height * scale
        let ox = (viewSize.width - dw) / 2; let oy = (viewSize.height - dh) / 2
        return CGPoint(x: max(0, min(imageSize.width, (pt.x - ox) / max(0.001, scale))),
                       y: max(0, min(imageSize.height, (pt.y - oy) / max(0.001, scale))))
    }

    private func refreshPreview() {
        let list = draftItem.map { annotations + [$0] } ?? annotations
        let annImg = StudioImageEngine.renderAnnotations(base: baseImage, annotations: list)
        previewImage = (beautify.enabled || beautify.watermark.enabled) ? StudioImageEngine.renderBeautify(source: annImg, config: beautify) : annImg
    }

    private func runSmartRedaction() {
        guard storeKit.isFeatureUnlocked(.offlineOcr) else {
            onRequirePro("离线智能脱敏为 Pro 专业版功能（手动马赛克与模糊永久免费）"); return
        }
        busyNote = "正在端侧离线识别敏感信息…"
        Task {
            let res = await StudioImageEngine.recognizeTextOffline(image: baseImage)
            busyNote = ""
            if case .success(let ocr) = res {
                let hits = PiiRedactionEngine.detectPiiInOcrBlocks(ocr.blocks, imageWidth: ocr.sourceWidth, imageHeight: ocr.sourceHeight)
                if hits.isEmpty { onNotify("未检测到需脱敏的手机号/身份证/银行卡/邮箱/密钥") }
                else {
                    for h in hits {
                        annotations.append(AnnotationItem(tool: .mosaic, startX: Double(h.rect.x), startY: Double(h.rect.y), endX: Double(h.rect.x + h.rect.width), endY: Double(h.rect.y + h.rect.height), mosaicBlockSize: 14))
                    }
                    refreshPreview()
                    onNotify("离线智能脱敏已自动打码 \(hits.count) 处敏感信息")
                }
            }
        }
    }

    private func pinRendered() {
        if !storeKit.isFeatureUnlocked(.unlimitedPin) && studio.pins.count >= pinShotFreePinLimit {
            onRequirePro("免费版最多置顶 \(pinShotFreePinLimit) 张贴图，升级 Pro 解锁无限贴图"); return
        }
        let img = previewImage ?? baseImage
        if let url = studio.writeImageFile(img, prefix: "pin") {
            let p = PinCardItem(title: "标注贴图", imagePath: url.path)
            studio.pins.insert(p, at: 0); studio.savePins()
            studio.floatingPin = p
            onNotify("已置顶为悬浮贴图")
        }
    }

    private func saveToPhotos() {
        let img = previewImage ?? baseImage
        Task {
            let r = await StudioImageEngine.saveImageToPhotos(img)
            switch r {
            case .success: onNotify("已保存到系统相册")
            case .failure(let e): onNotify(e.localizedDescription)
            }
        }
    }

    private func uploadRendered() {
        guard storeKit.isFeatureUnlocked(.cloudUpload) else {
            onRequirePro("个人图床上传为 Pro 专业版功能"); return
        }
        let img = previewImage ?? baseImage
        guard let data = (studio.studioPrefs.exportFormat == .jpeg ? img.jpegData(compressionQuality: 0.9) : img.pngData()) else { return }
        let fname = "\(FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "Upload", seq: studio.studioPrefs.filenameSeq)).\(studio.studioPrefs.exportFormat.ext)"
        busyNote = "正在上传至个人图床…"
        Task {
            let res = await CloudUploadAndTranslateService.uploadImageData(data, fileName: fname, mimeType: studio.studioPrefs.exportFormat.mime, config: studio.cloudConfig)
            busyNote = ""
            switch res {
            case .success(let pair):
                UIPasteboard.general.string = pair.formatted
                onNotify("图床上传成功，已复制链接：\(pair.formatted)")
            case .failure(let e):
                onNotify("上传失败：\(e.localizedDescription)")
            }
        }
    }

    private func saveAndClose() {
        let img = previewImage ?? baseImage
        if let saved = studio.writeImageFile(img, prefix: "ann", format: studio.studioPrefs.exportFormat, quality: studio.studioPrefs.jpegQuality) {
            let title = FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "Annotate", seq: studio.studioPrefs.filenameSeq)
            studio.studioPrefs.filenameSeq += 1; studio.saveStudioPrefs()
            let json = (try? JSONEncoder().encode(annotations)).flatMap { String(data: $0, encoding: .utf8) } ?? "[]"
            let sz = (try? FileManager.default.attributesOfItem(atPath: saved.path)[.size] as? Int64) ?? 0
            studio.addHistory(HistoryRecordItem(kind: .annotated, title: title, filePath: saved.path, baseImagePath: baseImagePath.isEmpty ? saved.path : baseImagePath, annotationsJson: json, width: Int(img.size.width), height: Int(img.size.height), fileSizeBytes: sz))
            onNotify("已保存标注作品「\(title)」")
        }
        dismiss()
    }
}

// MARK: - 12-Filter Non-Destructive Photo Editor Sheet

struct PhotoEditorStudioSheetView: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore
    let sourceImage: UIImage
    let onNotify: (String) -> Void

    @State private var activeFilterId = "none"
    @State private var adj = PhotoAdjustments()
    @State private var rotateDeg = 0
    @State private var flipH = false
    @State private var flipV = false
    @State private var cropPreset: CropAspectPreset = .free
    @State private var cropRect = NormalizedCropRect()
    @State private var preview: UIImage?

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Image(uiImage: preview ?? sourceImage)
                    .resizable().scaledToFit().frame(height: 250).frame(maxWidth: .infinity).background(StudioTheme.stage)
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("12 款影调滤镜").font(.caption.bold()).foregroundStyle(StudioTheme.brandText)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(photoFilterPresets) { fp in
                                    Button(fp.name) { activeFilterId = fp.id; adj = fp.adjustments; updatePreview() }
                                        .buttonStyle(.borderedProminent)
                                        .tint(activeFilterId == fp.id ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                        .controlSize(.small)
                                }
                            }
                        }
                        Text("裁剪比例与旋转翻转").font(.caption.bold()).foregroundStyle(StudioTheme.brandText)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(CropAspectPreset.allCases, id: \.self) { cp in
                                    Button(cp.label) { applyCrop(cp) }.buttonStyle(.bordered).controlSize(.mini)
                                }
                            }
                        }
                        HStack {
                            Button("旋转 90°") { rotateDeg = (rotateDeg + 90) % 360; updatePreview() }.buttonStyle(.bordered).controlSize(.small)
                            Button("水平翻转") { flipH.toggle(); updatePreview() }.buttonStyle(.bordered).controlSize(.small)
                            Button("垂直翻转") { flipV.toggle(); updatePreview() }.buttonStyle(.bordered).controlSize(.small)
                            Button("重置") { adj = PhotoAdjustments(); rotateDeg = 0; flipH = false; flipV = false; cropRect = NormalizedCropRect(); updatePreview() }.buttonStyle(.bordered).controlSize(.small)
                        }
                        sliderRow("曝光", $adj.exposure, -100...100)
                        sliderRow("亮度", $adj.brightness, -100...100)
                        sliderRow("对比度", $adj.contrast, -100...100)
                        sliderRow("饱和度", $adj.saturation, -100...100)
                        sliderRow("色温", $adj.temperature, -100...100)
                        sliderRow("色调", $adj.tint, -100...100)
                        sliderRow("暗角", $adj.vignette, 0...100)
                        sliderRow("柔焦", $adj.blur, 0...20)
                    }
                    .padding(12)
                }
            }
            .background(StudioTheme.canvas)
            .navigationTitle("照片精修工作台")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("取消") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("导出保存") {
                        let geo = StudioImageEngine.cropRotateFlip(sourceImage, crop: cropRect, rotateDeg: rotateDeg, flipH: flipH, flipV: flipV)
                        let out = StudioImageEngine.applyPhotoAdjustments(geo, adj: adj)
                        if let saved = studio.writeImageFile(out, prefix: "photo", format: studio.studioPrefs.exportFormat, quality: studio.studioPrefs.jpegQuality) {
                            let title = FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "Photo", seq: studio.studioPrefs.filenameSeq)
                            let sz = (try? FileManager.default.attributesOfItem(atPath: saved.path)[.size] as? Int64) ?? 0
                            studio.addHistory(HistoryRecordItem(kind: .photoEdit, title: title, filePath: saved.path, width: Int(out.size.width), height: Int(out.size.height), fileSizeBytes: sz))
                            Task { _ = await StudioImageEngine.saveImageToPhotos(out) }
                            onNotify("照片精修已保存至历史与相册")
                        }
                        dismiss()
                    }.bold()
                }
            }
        }
        .onAppear { updatePreview() }
    }

    private func sliderRow(_ label: String, _ val: Binding<Double>, _ range: ClosedRange<Double>) -> some View {
        HStack {
            Text(label).font(.caption).frame(width: 50, alignment: .leading)
            Slider(value: val, in: range).onChange(of: val.wrappedValue) { _ in updatePreview() }
            Text("\(Int(val.wrappedValue))").font(.caption.monospacedDigit()).frame(width: 34)
        }
    }

    private func applyCrop(_ p: CropAspectPreset) {
        cropPreset = p
        guard let r = p.ratio else { cropRect = NormalizedCropRect(); updatePreview(); return }
        let ir = sourceImage.size.width / max(1, sourceImage.size.height)
        cropRect = ir > r
            ? NormalizedCropRect(x: (1 - r / ir) / 2, y: 0, w: r / ir, h: 1)
            : NormalizedCropRect(x: 0, y: (1 - ir / r) / 2, w: 1, h: ir / r)
        updatePreview()
    }

    private func updatePreview() {
        let small = StudioImageEngine.normalizeOrientation(sourceImage, maxDimension: 900)
        let geo = StudioImageEngine.cropRotateFlip(small, crop: cropRect, rotateDeg: rotateDeg, flipH: flipH, flipV: flipV)
        preview = StudioImageEngine.applyPhotoAdjustments(geo, adj: adj)
    }
}

// MARK: - Offline Vision OCR + Smart PII Redact + Table/Code + AI Translate Sheet

struct OcrAndTranslateStudioSheetView: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore
    let image: UIImage
    let onOpenRedactions: ([AnnotationItem]) -> Void
    let onNotify: (String) -> Void

    @State private var loading = true
    @State private var ocrResult: OcrResultData?
    @State private var textBody = ""
    @State private var translated = ""
    @State private var translating = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                if loading {
                    ProgressView("正在 Apple 端侧离线识别图中文字…").padding()
                } else if let res = ocrResult {
                    let hits = PiiRedactionEngine.detectPiiInOcrBlocks(res.blocks, imageWidth: res.sourceWidth, imageHeight: res.sourceHeight)
                    Text("\(res.engineName) · \(res.blocks.count) 行 · \(res.elapsedMs)ms · 敏感信息 \(hits.count) 处").font(.caption).foregroundStyle(StudioTheme.textMuted)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            Button("原文") { textBody = res.fullText }.buttonStyle(.bordered).controlSize(.mini)
                            Button("智能去换行") { textBody = OcrPostFormatter.smartRemoveNewlines(res.fullText) }.buttonStyle(.bordered).controlSize(.mini)
                            Button("代码缩进") { textBody = OcrPostFormatter.formatOcrAsCode(res.blocks) }.buttonStyle(.bordered).controlSize(.mini)
                            Button("Excel TSV") { textBody = OcrPostFormatter.formatOcrAsTable(res.blocks).tsv }.buttonStyle(.bordered).controlSize(.mini)
                            Button("Markdown 表") { textBody = OcrPostFormatter.formatOcrAsTable(res.blocks).markdown }.buttonStyle(.bordered).controlSize(.mini)
                        }
                    }
                    if !hits.isEmpty {
                        Button("一键对 \(hits.count) 处敏感信息自动打码") {
                            let anns = hits.map { h in AnnotationItem(tool: .mosaic, startX: Double(h.rect.x), startY: Double(h.rect.y), endX: Double(h.rect.x + h.rect.width), endY: Double(h.rect.y + h.rect.height), mosaicBlockSize: 14) }
                            onOpenRedactions(anns)
                        }.buttonStyle(.borderedProminent).tint(.orange)
                    }
                    TextEditor(text: $textBody).frame(maxHeight: .infinity).scrollContentBackground(.hidden).background(StudioTheme.card).clipShape(RoundedRectangle(cornerRadius: 10))
                    if !translated.isEmpty {
                        TextEditor(text: $translated).frame(height: 120).scrollContentBackground(.hidden).background(StudioTheme.elevated).clipShape(RoundedRectangle(cornerRadius: 10))
                    }
                    HStack {
                        Button("复制文本") {
                            UIPasteboard.general.string = textBody
                            _ = studio.captureSystemClipboard()
                            onNotify("已复制识别文本到剪贴板")
                        }.buttonStyle(.borderedProminent).frame(maxWidth: .infinity)
                        Button(translating ? "翻译中…" : "AI 翻译") {
                            translating = true
                            Task {
                                let r = await CloudUploadAndTranslateService.translateText(textBody, endpoint: studio.translateEndpoint, apiKey: studio.translateApiKey, model: studio.translateModel)
                                translating = false
                                switch r {
                                case .success(let t): translated = t
                                case .failure(let e): translated = "翻译提示：\(e.localizedDescription)"
                                }
                            }
                        }.buttonStyle(.bordered).disabled(translating).frame(maxWidth: .infinity)
                    }
                }
            }
            .padding(12).background(StudioTheme.canvas)
            .navigationTitle("离线识字与智能脱敏").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("关闭") { dismiss() } } }
        }
        .task {
            let r = await StudioImageEngine.recognizeTextOffline(image: image)
            loading = false
            if case .success(let res) = r { ocrResult = res; textBody = res.fullText }
        }
    }
}

// MARK: - 16x Pixel Color Picker Sheet (100% Free)

struct ColorPickerStudioSheetView: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore
    let image: UIImage
    let onNotify: (String) -> Void

    @State private var nx: Double = 0.5
    @State private var ny: Double = 0.5

    var body: some View {
        let info = StudioImageEngine.samplePixelColor(in: image, normX: nx, normY: ny)
        NavigationStack {
            VStack(spacing: 12) {
                GeometryReader { geo in
                    ZStack {
                        Image(uiImage: image).resizable().frame(width: geo.size.width, height: geo.size.height)
                        Circle().stroke(Color.white, lineWidth: 3).frame(width: 28, height: 28)
                            .background(Circle().fill(Color(red: Double(info.r)/255, green: Double(info.g)/255, blue: Double(info.b)/255)).frame(width: 22, height: 22))
                            .position(x: nx * geo.size.width, y: ny * geo.size.height)
                    }
                    .gesture(DragGesture(minimumDistance: 0).onChanged { v in
                        nx = max(0, min(1, v.location.x / max(1, geo.size.width)))
                        ny = max(0, min(1, v.location.y / max(1, geo.size.height)))
                    })
                }.frame(height: 260).clipShape(RoundedRectangle(cornerRadius: 12))

                HStack(spacing: 12) {
                    RoundedRectangle(cornerRadius: 10).fill(Color(red: Double(info.r)/255, green: Double(info.g)/255, blue: Double(info.b)/255)).frame(width: 52, height: 52)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(info.hex).font(.headline.monospaced())
                        Text("\(info.rgb) · \(info.hsl)").font(.caption2).foregroundStyle(StudioTheme.textMuted)
                        Text("Tailwind: \(info.tailwind.className) · 白字 \(info.wcag.onWhite):1 (\(info.wcag.whiteLevel))").font(.caption2).foregroundStyle(StudioTheme.brandText)
                    }
                    Spacer()
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        let sw = ColorToolkit.makeSwatch(info.r, info.g, info.b)
                        ForEach(ColorCopyFormat.allCases, id: \.self) { fmt in
                            Button("复制 \(fmt.label)") {
                                let v = ColorToolkit.formatColorValue(sw, format: fmt)
                                UIPasteboard.general.string = v; onNotify("已复制 \(fmt.label)：\(v)")
                            }.buttonStyle(.bordered).controlSize(.small)
                        }
                        Button("加入色板") {
                            studio.swatches = ([sw] + studio.swatches.filter { $0.hex != sw.hex }).prefix(64).map { $0 }
                            studio.saveSwatches(); onNotify("已保存 \(sw.hex) 到色板")
                        }.buttonStyle(.borderedProminent).controlSize(.small)
                    }
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(info.scale) { st in
                            VStack {
                                RoundedRectangle(cornerRadius: 6).fill(Color(uiColor: UIColor(pinHex: st.hex))).frame(width: 34, height: 34)
                                Text(st.label).font(.caption2)
                            }.onTapGesture { UIPasteboard.general.string = st.hex; onNotify("已复制 \(st.hex)") }
                        }
                    }
                }
                Spacer()
            }
            .padding(12).background(StudioTheme.canvas)
            .navigationTitle("像素取色与 WCAG（免费）").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("完成") { dismiss() } } }
        }
    }
}

// MARK: - Offline Vision QR Scanner Sheet (100% Free)

struct QrScannerStudioSheetView: View {
    @Environment(\.dismiss) private var dismiss
    let image: UIImage
    let onNotify: (String) -> Void
    @State private var results: [QrDecodedItem] = []
    @State private var scanned = false

    var body: some View {
        NavigationStack {
            List {
                if !scanned { ProgressView("正在离线解码二维码与条码…") }
                else if results.isEmpty { Text("未检测到二维码或条码，请确认画面清晰。").foregroundStyle(.secondary) }
                else {
                    ForEach(results) { item in
                        VStack(alignment: .leading, spacing: 6) {
                            Text("\(item.scanTypeLabel) · \(item.displayTitle)").font(.subheadline.bold()).foregroundStyle(StudioTheme.brandText)
                            if item.kind == .wifi {
                                Text("Wi-Fi：\(item.wifiSsid) / 密码：\(item.wifiPassword)")
                            } else {
                                Text(item.rawValue).font(.caption)
                            }
                            HStack {
                                Button("复制") {
                                    UIPasteboard.general.string = item.kind == .wifi && !item.wifiPassword.isEmpty ? item.wifiPassword : item.rawValue
                                    onNotify("已复制扫码结果")
                                }.buttonStyle(.borderedProminent).controlSize(.small)
                                if let u = URL(string: item.safeHttpUrl), !item.safeHttpUrl.isEmpty {
                                    Link("打开网页", destination: u).buttonStyle(.bordered).controlSize(.small)
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle("离线二维码识别（免费）").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("完成") { dismiss() } } }
        }
        .task {
            results = await StudioImageEngine.scanQrCodesOffline(image: image)
            scanned = true
        }
    }
}

// MARK: - Multi-Stitch / Scroll-Stitch / PDF 1.4 / SOP Guide / Split Compare / Video-to-GIF / Teleprompter

struct MultiToolStudioSheetView: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore
    let sheet: IosStudioSheet
    let images: [UIImage]
    let videoURL: URL?
    let onNotify: (String) -> Void

    @State private var stitchDir = "vertical"
    @State private var pdfMode: PdfPageSizeMode = .fitImage
    @State private var sopTitle = "瞬贴操作指南手册"
    @State private var sopSubtitle = "由瞬贴 PinShot 自动汇编"
    @State private var curtainRatio: Double = 0.5
    @State private var gifStartSec: Double = 0
    @State private var gifDurSec: Double = 4
    @State private var gifFps: Int = 8
    @State private var prompterText = "欢迎使用瞬贴 PinShot 提词器！\n\n支持平滑自动滚屏、字号调节与镜像显示，讲解录屏从容不迫。"
    @State private var prompterFont: Double = 26
    @State private var prompterMirror = false
    @State private var prompterRunning = false
    @State private var prompterOffset: CGFloat = 0
    @State private var exportedFileURL: URL?
    @State private var busy = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                switch sheet {
                case .multiStitch, .scrollStitch:
                    if sheet == .multiStitch {
                        Picker("方向", selection: $stitchDir) {
                            Text("纵向长图").tag("vertical")
                            Text("横向拼接").tag("horizontal")
                        }.pickerStyle(.segmented)
                    } else {
                        Text("自动匹配滚动重叠区域并剔除固定顶栏/底栏。").font(.caption).foregroundStyle(StudioTheme.textMuted)
                    }
                    Text("已载入 \(images.count) 张图片").font(.caption)
                    Button(busy ? "拼接处理中…" : "生成拼接长图并保存") {
                        busy = true
                        let out = sheet == .scrollStitch ? StudioImageEngine.stitchScrollImages(images) : StudioImageEngine.stitchImages(images, direction: stitchDir)
                        busy = false
                        if let out, let url = studio.writeImageFile(out, prefix: "stitch") {
                            let fname = FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "Stitch", seq: studio.studioPrefs.filenameSeq)
                            studio.addHistory(HistoryRecordItem(kind: .stitch, title: fname, filePath: url.path, width: Int(out.size.width), height: Int(out.size.height)))
                            Task { _ = await StudioImageEngine.saveImageToPhotos(out) }
                            exportedFileURL = url
                            onNotify("长图拼接完成并已保存相册")
                        }
                    }.buttonStyle(.borderedProminent).disabled(busy || images.isEmpty)

                case .pdfExport:
                    Picker("页面排版", selection: $pdfMode) {
                        ForEach(PdfPageSizeMode.allCases, id: \.self) { m in Text(m.label).tag(m) }
                    }.pickerStyle(.segmented)
                    Button(busy ? "正在生成 PDF 1.4…" : "生成 \(images.count) 页 PDF 文档") {
                        busy = true
                        let pages: [PdfPageInput] = images.compactMap { img in
                            let n = StudioImageEngine.normalizeOrientation(img, maxDimension: 1800)
                            guard let jpg = n.jpegData(compressionQuality: 0.86) else { return nil }
                            return PdfPageInput(widthPx: Int(n.size.width), heightPx: Int(n.size.height), jpegData: jpg)
                        }
                        if case .success(let pdfData) = Pdf14Exporter.buildPdfFromJpegs(pages, mode: pdfMode) {
                            let fname = "\(FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "Document", seq: studio.studioPrefs.filenameSeq)).pdf"
                            let url = studio.writeExportFile(pdfData, fileName: fname)
                            studio.addHistory(HistoryRecordItem(kind: .pdf, title: fname, filePath: url.path, fileSizeBytes: Int64(pdfData.count)))
                            exportedFileURL = url
                            onNotify("已生成 \(pages.count) 页 PDF：\(fname)")
                        }
                        busy = false
                    }.buttonStyle(.borderedProminent).disabled(busy || images.isEmpty)

                case .sopBuilder:
                    TextField("手册标题", text: $sopTitle).textFieldStyle(.roundedBorder)
                    TextField("副标题说明", text: $sopSubtitle).textFieldStyle(.roundedBorder)
                    HStack {
                        Button("导出离线 HTML") {
                            let steps: [SopGuideExporter.GuideStepInput] = images.enumerated().map { idx, img in
                                let n = StudioImageEngine.normalizeOrientation(img, maxDimension: 1200)
                                let b64 = n.jpegData(compressionQuality: 0.8)?.base64EncodedString() ?? ""
                                return SopGuideExporter.GuideStepInput(stepNumber: idx + 1, title: "步骤 \(idx + 1)", note: "", imageSrc: "data:image/jpeg;base64,\(b64)")
                            }
                            let html = SopGuideExporter.renderGuideHtml(docTitle: sopTitle, subtitle: sopSubtitle, dateStr: "2026-12-21", steps: steps)
                            let fname = "\(FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "SOP", seq: studio.studioPrefs.filenameSeq)).html"
                            let url = studio.writeExportFile(Data(html.utf8), fileName: fname)
                            studio.addHistory(HistoryRecordItem(kind: .sopGuide, title: fname, filePath: url.path, fileSizeBytes: Int64(html.utf8.count)))
                            exportedFileURL = url
                            onNotify("已导出离线 HTML 操作手册：\(fname)")
                        }.buttonStyle(.borderedProminent)
                        Button("复制 Markdown") {
                            let steps = images.enumerated().map { SopGuideExporter.GuideStepInput(stepNumber: $0.offset + 1, title: "步骤 \($0.offset + 1)", note: "", imageSrc: "./step_\($0.offset + 1).png") }
                            UIPasteboard.general.string = SopGuideExporter.renderGuideMarkdown(docTitle: sopTitle, subtitle: sopSubtitle, dateStr: "2026-12-21", steps: steps)
                            onNotify("已复制 SOP Markdown 到剪贴板")
                        }.buttonStyle(.bordered)
                    }

                case .splitCompare:
                    if images.count >= 2 {
                        GeometryReader { geo in
                            ZStack {
                                Image(uiImage: images[1]).resizable().scaledToFit().frame(width: geo.size.width, height: geo.size.height)
                                Image(uiImage: images[0]).resizable().scaledToFit().frame(width: geo.size.width, height: geo.size.height)
                                    .mask(HStack(spacing: 0) { Rectangle().frame(width: geo.size.width * curtainRatio); Spacer(minLength: 0) })
                                Rectangle().fill(StudioTheme.brandText).frame(width: 3, height: geo.size.height)
                                    .position(x: geo.size.width * curtainRatio, y: geo.size.height / 2)
                            }
                        }.frame(height: 360).background(StudioTheme.stage).clipShape(RoundedRectangle(cornerRadius: 12))
                        Slider(value: $curtainRatio, in: 0.05...0.95)
                    } else {
                        Text("请选择 2 张图片以对比。").foregroundStyle(.secondary)
                    }

                case .videoToGif:
                    if let url = videoURL {
                        HStack { Text("起始 \(Int(gifStartSec))s"); Slider(value: $gifStartSec, in: 0...120) }
                        HStack { Text("时长 \(Int(gifDurSec))s"); Slider(value: $gifDurSec, in: 1...10) }
                        Picker("帧率", selection: $gifFps) { Text("6 FPS").tag(6); Text("8 FPS").tag(8); Text("10 FPS").tag(10) }.pickerStyle(.segmented)
                        Button(busy ? "正在编码 GIF89a…" : "导出循环 GIF 动图") {
                            busy = true
                            Task {
                                let res = await StudioImageEngine.convertVideoToGif(url: url, startSec: gifStartSec, durationSec: gifDurSec, fps: gifFps)
                                busy = false
                                switch res {
                                case .success(let data):
                                    let fname = "\(FilenameTemplateEngine.formatExportFileName(studio.studioPrefs.filenameTemplate, typeTag: "GIF", seq: studio.studioPrefs.filenameSeq)).gif"
                                    let saved = studio.writeExportFile(data, fileName: fname)
                                    studio.addHistory(HistoryRecordItem(kind: .gif, title: fname, filePath: saved.path, fileSizeBytes: Int64(data.count)))
                                    exportedFileURL = saved
                                    onNotify("GIF 动图已生成：\(fname) (\(data.count / 1024) KB)")
                                case .failure(let e):
                                    onNotify(e.localizedDescription)
                                }
                            }
                        }.buttonStyle(.borderedProminent).disabled(busy)
                    }

                case .teleprompter:
                    if !prompterRunning {
                        TextEditor(text: $prompterText).frame(height: 110).scrollContentBackground(.hidden).background(StudioTheme.card).clipShape(RoundedRectangle(cornerRadius: 10))
                    }
                    ScrollView {
                        Text(prompterText)
                            .font(.system(size: prompterFont, weight: .medium))
                            .foregroundStyle(.white)
                            .padding(.top, max(0, 60 - prompterOffset))
                            .scaleEffect(x: prompterMirror ? -1 : 1, y: 1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .padding(14).background(Color.black).clipShape(RoundedRectangle(cornerRadius: 12))
                    HStack {
                        Button(prompterRunning ? "暂停" : "开始滚屏") { prompterRunning.toggle() }.buttonStyle(.borderedProminent)
                        Button("重置") { prompterRunning = false; prompterOffset = 0 }.buttonStyle(.bordered)
                        Toggle("镜像", isOn: $prompterMirror).labelsHidden()
                        Slider(value: $prompterFont, in: 16...48)
                    }
                    .task(id: prompterRunning) {
                        while prompterRunning && !Task.isCancelled {
                            try? await Task.sleep(nanoseconds: 40_000_000)
                            prompterOffset += 1.6
                        }
                    }

                default: EmptyView()
                }

                if let shareURL = exportedFileURL {
                    ShareLink(item: shareURL) {
                        Label("系统分享导出文件", systemImage: "square.and.arrow.up").frame(maxWidth: .infinity)
                    }.buttonStyle(.bordered)
                }
                Spacer()
            }
            .padding(12).background(StudioTheme.canvas)
            .navigationTitle("PinShot 创作工具").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("完成") { dismiss() } } }
        }
    }
}
