import PhotosUI
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers
#if canImport(VisionKit)
import VisionKit
#endif

// MARK: - Helper Models & File Utilities

private struct DocShareTarget: Identifiable {
    let id = UUID()
    let url: URL
}

private struct CloudUploadDraft: Identifiable {
    let id = UUID()
    let data: Data
    let fileName: String
    let mimeType: String
}

private struct ActiveScanPage: Identifiable {
    let id: String
    var originalImage: UIImage
    var processedImage: UIImage
    var quad: ScanQuad
    var filter: ScanEnhanceFilter
    var rotationDeg: Int
    var signatureStrokes: [[NormPoint]]
}

private struct VisualPdfEditSessionTarget: Identifiable {
    let id = UUID()
    let url: URL
    let stem: String
}

private enum PdfConverterSingleAction: String {
    case toImages
    case toDocx
    case toXlsx
    case toPptx
    case toTextMd
    case split
    case compressWatermark
    case encryptPdf
    case unlockPdf
    case visualPageEditor
    case straddleSealAndForm
    case fullDocumentTranslation
    case highFidelityDocx
    case highFidelityXlsx
    case highFidelityPptx
}

private enum MultiImageTargetFormat: String {
    case pdf
    case docx
    case pptx
}

private func docHubTimestampTag() -> String {
    let df = DateFormatter()
    df.locale = Locale(identifier: "en_US_POSIX")
    df.dateFormat = "yyyyMMdd_HHmmss"
    return df.string(from: Date())
}

private func docHubSafeFileStem(_ raw: String, fallback: String) -> String {
    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    let base = trimmed.isEmpty ? fallback : trimmed
    let invalid = CharacterSet(charactersIn: "\\/:*?\"<>|\r\n")
    let cleaned = base.components(separatedBy: invalid).joined(separator: "_")
    return cleaned.isEmpty ? fallback : cleaned
}

private func docHubFormatBytes(_ bytes: Int64) -> String {
    if bytes <= 0 { return "0 B" }
    let kb = Double(bytes) / 1024.0
    if kb < 1024.0 { return String(format: "%.1f KB", kb) }
    let mb = kb / 1024.0
    if mb < 1024.0 { return String(format: "%.2f MB", mb) }
    return String(format: "%.2f GB", mb / 1024.0)
}

private func docHubMimeType(forExt ext: String) -> String {
    switch ext.lowercased() {
    case "pdf": return "application/pdf"
    case "docx": return "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    case "xlsx": return "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    case "pptx": return "application/vnd.openxmlformats-officedocument.presentationml.presentation"
    case "csv": return "text/csv; charset=utf-8"
    case "md": return "text/markdown; charset=utf-8"
    case "txt": return "text/plain; charset=utf-8"
    case "jpg", "jpeg": return "image/jpeg"
    case "png": return "image/png"
    default: return "application/octet-stream"
    }
}

private func copySecurityScopedFileToTemp(_ url: URL) -> URL? {
    let accessed = url.startAccessingSecurityScopedResource()
    defer {
        if accessed {
            url.stopAccessingSecurityScopedResource()
        }
    }
    let ext = url.pathExtension.isEmpty ? "dat" : url.pathExtension
    let dst = FileManager.default.temporaryDirectory
        .appendingPathComponent("pinshot_doc_\(UUID().uuidString.prefix(8)).\(ext)")
    do {
        if FileManager.default.fileExists(atPath: dst.path) {
            try FileManager.default.removeItem(at: dst)
        }
        try FileManager.default.copyItem(at: url, to: dst)
        return dst
    } catch {
        return nil
    }
}

// MARK: - Main Hub Container

struct DocScannerHubView: View {
    @EnvironmentObject private var studio: StudioStore

    let initialSubTab: Int
    let sources: [MediaSourceConfig]
    @Binding var bannerMessage: String
    let onClose: () -> Void
    let onOpenCloudConfig: () -> Void

    @State private var subTab: Int
    @State private var localToast: String = ""
    @State private var toastDismissTask: Task<Void, Never>?

    @State private var scannedDocs: [ScannedDocumentRecord] = []
    @State private var convertedFiles: [ConvertedFileRecord] = []
    @State private var docCloudSources: [MediaSourceConfig] = []

    @State private var shareTarget: DocShareTarget?
    @State private var cloudUploadDraft: CloudUploadDraft?

    @State private var handoffOcrImages: [UIImage] = []
    @State private var handoffOcrToken: Int = 0

    private var effectiveSources: [MediaSourceConfig] {
        DocScannerNativeEngine.mergedCloudSources(external: sources, docLocal: docCloudSources)
    }

    init(
        initialSubTab: Int = 0,
        sources: [MediaSourceConfig],
        bannerMessage: Binding<String>,
        onClose: @escaping () -> Void,
        onOpenCloudConfig: @escaping () -> Void
    ) {
        self.initialSubTab = initialSubTab
        self.sources = sources
        self._bannerMessage = bannerMessage
        self.onClose = onClose
        self.onOpenCloudConfig = onOpenCloudConfig
        self._subTab = State(initialValue: max(0, min(4, initialSubTab)))
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if !localToast.isEmpty {
                    toastBanner
                }

                Picker("功能切换", selection: $subTab) {
                    Text("扫描").tag(0)
                    Text("识字公式").tag(1)
                    Text("PDF转换").tag(2)
                    Text("网盘").tag(3)
                    Text("专项工具").tag(4)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(StudioTheme.canvas)

                Divider().overlay(StudioTheme.border)

                Group {
                    if subTab == 0 {
                        DocScanTabView(
                            scannedDocs: $scannedDocs,
                            convertedFiles: $convertedFiles,
                            onNotify: { showToast($0) },
                            onShareURL: { shareTarget = DocShareTarget(url: $0) },
                            onRequestCloudUpload: { draft in cloudUploadDraft = draft },
                            onSendToOcr: { imgs in
                                handoffOcrImages = imgs
                                handoffOcrToken += 1
                                subTab = 1
                            }
                        )
                    } else if subTab == 1 {
                        OcrTableTabView(
                            convertedFiles: $convertedFiles,
                            incomingImages: handoffOcrImages,
                            incomingToken: handoffOcrToken,
                            onNotify: { showToast($0) },
                            onShareURL: { shareTarget = DocShareTarget(url: $0) },
                            onRequestCloudUpload: { draft in cloudUploadDraft = draft }
                        )
                    } else if subTab == 2 {
                        PdfConverterTabView(
                            convertedFiles: $convertedFiles,
                            onNotify: { showToast($0) },
                            onShareURL: { shareTarget = DocShareTarget(url: $0) },
                            onRequestCloudUpload: { draft in cloudUploadDraft = draft }
                        )
                    } else if subTab == 3 {
                        CloudDocsTabView(
                            sources: effectiveSources,
                            docLocalSources: $docCloudSources,
                            scannedDocs: $scannedDocs,
                            convertedFiles: $convertedFiles,
                            onNotify: { showToast($0) },
                            onShareURL: { shareTarget = DocShareTarget(url: $0) },
                            onRequestCloudUpload: { draft in cloudUploadDraft = draft },
                            onOpenCloudConfig: onOpenCloudConfig,
                            onSendImageToOcr: { img in
                                handoffOcrImages = [img]
                                handoffOcrToken += 1
                                subTab = 1
                            }
                        )
                    } else {
                        DocVerticalProToolsTabView(
                            convertedFiles: $convertedFiles,
                            onNotify: { showToast($0) },
                            onShareURL: { shareTarget = DocShareTarget(url: $0) }
                        )
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(StudioTheme.canvas)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("文档扫描与转换")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭", action: onClose)
                }
            }
        }
        .preferredColorScheme(.dark)
        .onAppear {
            reloadVault()
        }
        .onChange(of: initialSubTab) { newVal in
            subTab = max(0, min(4, newVal))
        }
        .sheet(item: $shareTarget) { target in
            DocHubShareSheet(url: target.url)
        }
        .sheet(item: $cloudUploadDraft) { draft in
            CloudUploadTargetSheet(
                sources: effectiveSources,
                draft: draft,
                onSaveQuickSource: { newSrc in
                    docCloudSources.removeAll { $0.id == newSrc.id }
                    docCloudSources.insert(newSrc, at: 0)
                    DocScannerNativeEngine.saveDocCloudSources(docCloudSources)
                },
                onOpenCloudConfig: {
                    cloudUploadDraft = nil
                    onOpenCloudConfig()
                },
                onClose: { cloudUploadDraft = nil },
                onNotify: { showToast($0) }
            )
        }
    }

    private var toastBanner: some View {
        HStack(spacing: 8) {
            Text(localToast)
                .font(.caption)
                .foregroundStyle(StudioTheme.brandText)
                .lineLimit(2)
            Spacer()
            Button {
                toastDismissTask?.cancel()
                localToast = ""
            } label: {
                Image(systemName: "xmark")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(StudioTheme.brandText)
                    .frame(width: 24, height: 24)
            }
            .accessibilityLabel("关闭提示")
        }
        .padding(.leading, 12)
        .padding(.trailing, 6)
        .padding(.vertical, 6)
        .background(StudioTheme.brandPrimary.opacity(0.16))
        .overlay(
            RoundedRectangle(cornerRadius: 10)
                .stroke(StudioTheme.brandText.opacity(0.35), lineWidth: 1)
        )
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .padding(.horizontal, 12)
        .padding(.top, 6)
    }

    private func reloadVault() {
        scannedDocs = DocScannerNativeEngine.loadScannedDocs()
        convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
        docCloudSources = DocScannerNativeEngine.loadDocCloudSources()
    }

    private func showToast(_ msg: String) {
        localToast = msg
        bannerMessage = msg
        toastDismissTask?.cancel()
        toastDismissTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 3_500_000_000)
            guard !Task.isCancelled else { return }
            if localToast == msg {
                localToast = ""
            }
        }
    }
}

// MARK: - Tab 0: Document Scanner & Multi-Page Enhancement

private struct DocScanTabView: View {
    @EnvironmentObject private var studio: StudioStore

    @Binding var scannedDocs: [ScannedDocumentRecord]
    @Binding var convertedFiles: [ConvertedFileRecord]
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void
    let onRequestCloudUpload: (CloudUploadDraft) -> Void
    let onSendToOcr: ([UIImage]) -> Void

    @State private var pages: [ActiveScanPage] = []
    @State private var selectedIndex: Int = 0
    @State private var isEditingQuad: Bool = false
    @State private var liveAutoShutterEnabled: Bool = true
    @State private var bookScanModeEnabled: Bool = false
    @State private var bookEraseFingersEnabled: Bool = true
    @State private var edgeTracker = LiveEdgeStabilityTracker(requiredSteadyFrames: 3)
    @State private var edgeStabilityState: LiveEdgeStabilityState?
    @State private var docTitle: String = "扫描文档_\(docHubTimestampTag())"
    @State private var watermarkText: String = ""
    @State private var pdfMode: PdfPageSizeMode = .a4Portrait
    @State private var pptxLayoutMode: PptxLayoutMode = .editableOverlay
    @State private var docxIncludeImages: Bool = true
    @State private var busyMessage: String = ""

    @State private var showCameraScanner: Bool = false
    @State private var showAlbumPicker: Bool = false
    @State private var albumPickerItems: [PhotosPickerItem] = []
    @State private var showIdCardSheet: Bool = false
    @State private var showSignatureSheet: Bool = false
    @State private var showHandsFreeAutoShutter: Bool = false
    @State private var showAntiGlareMoireSheet: Bool = false
    @State private var showMistakeBankSheet: Bool = false

    private var currentPage: ActiveScanPage? {
        guard !pages.isEmpty, selectedIndex >= 0, selectedIndex < pages.count else { return nil }
        return pages[selectedIndex]
    }

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                captureToolbarCard

                if !busyMessage.isEmpty {
                    busyStatusBar(busyMessage)
                }

                if let page = currentPage {
                    previewStageCard(page: page)
                    filterStripCard(page: page)
                    multiPageStripCard
                    documentOptionsCard
                    exportActionsCard
                } else {
                    emptyScannerCard
                }
            }
            .padding(12)
        }
        .photosPicker(
            isPresented: $showAlbumPicker,
            selection: $albumPickerItems,
            maxSelectionCount: 20,
            matching: .images
        )
        .onChange(of: albumPickerItems) { items in
            guard !items.isEmpty else { return }
            let snapshot = items
            albumPickerItems = []
            importAlbumItems(snapshot)
        }
        .fullScreenCover(isPresented: $showCameraScanner) {
            DocumentCameraScannerSheet(
                onScanPages: { captured in
                    showCameraScanner = false
                    appendScannedImages(captured, autoDetectBorders: false)
                },
                onCancel: {
                    showCameraScanner = false
                },
                onError: { err in
                    showCameraScanner = false
                    onNotify("相机扫描异常：\(err)")
                }
            )
        }
        .sheet(isPresented: $showIdCardSheet) {
            IdCardComposerSheet(
                onAddPage: { composed in
                    showIdCardSheet = false
                    let item = ActiveScanPage(
                        id: UUID().uuidString,
                        originalImage: composed,
                        processedImage: composed,
                        quad: .full,
                        filter: .original,
                        rotationDeg: 0,
                        signatureStrokes: []
                    )
                    pages.append(item)
                    selectedIndex = pages.count - 1
                    isEditingQuad = false
                    onNotify("证件双面 A4 已加入当前文档")
                },
                onShareURL: onShareURL,
                onNotify: onNotify,
                onRecordCreated: { rec in
                    convertedFiles.insert(rec, at: 0)
                }
            )
        }
        .sheet(isPresented: $showSignatureSheet) {
            SignaturePadSheet(
                initialStrokes: currentPage?.signatureStrokes ?? [],
                onApply: { strokes in
                    showSignatureSheet = false
                    applySignatureStrokes(strokes)
                },
                onCancel: { showSignatureSheet = false }
            )
        }
        .fullScreenCover(isPresented: $showHandsFreeAutoShutter) {
            HandsFreePageTurnCameraSheet { capturedPages in
                showHandsFreeAutoShutter = false
                appendScannedImages(capturedPages, autoDetectBorders: true)
            }
        }
        .sheet(isPresented: $showAntiGlareMoireSheet) {
            AntiGlareAndMoireStudioSheet(
                initialImage: currentPage?.processedImage
            ) { resultImg, modeLabel in
                let item = ActiveScanPage(
                    id: UUID().uuidString,
                    originalImage: resultImg,
                    processedImage: resultImg,
                    quad: .full,
                    filter: .original,
                    rotationDeg: 0,
                    signatureStrokes: []
                )
                pages.append(item)
                selectedIndex = pages.count - 1
                isEditingQuad = false
                onNotify("已完成\(modeLabel)并加入当前扫描文档")
            }
        }
        .sheet(isPresented: $showMistakeBankSheet) {
            ExamMistakeBankStudioSheet(
                convertedFiles: $convertedFiles,
                onShareURL: onShareURL,
                onNotify: onNotify
            )
        }
    }

    private var captureToolbarCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("高清文档扫描工作台")
                        .font(.subheadline.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                    Text("自动寻边纠偏 · 8 种专业滤镜 · 证件双面 A4 · 电子签名防盗水印")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                if !pages.isEmpty {
                    Text("\(pages.count) 页")
                        .font(.caption2.bold())
                        .foregroundStyle(StudioTheme.brandText)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(StudioTheme.brandPrimary.opacity(0.18))
                        .clipShape(Capsule())
                }
            }

            HStack(spacing: 8) {
                Button {
                    if DocumentCameraScannerSheet.isSupported {
                        showCameraScanner = true
                    } else {
                        onNotify("当前设备不支持文档连拍相机，已为您切换相册批量导入")
                        showAlbumPicker = true
                    }
                } label: {
                    Label("相机连拍扫描", systemImage: "doc.viewfinder")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(StudioTheme.brandPrimary)

                Button {
                    showAlbumPicker = true
                } label: {
                    Label("相册批量导入", systemImage: "photo.stack")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                Button {
                    showIdCardSheet = true
                } label: {
                    Label("证件双面 A4", systemImage: "person.text.rectangle")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }

            HStack(spacing: 8) {
                Button {
                    showHandsFreeAutoShutter = true
                } label: {
                    Label("翻页自动快门", systemImage: "book.pages.fill")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                Button {
                    showAntiGlareMoireSheet = true
                } label: {
                    Label("去摩尔纹/反光", systemImage: "sparkles.rectangle.stack")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                Button {
                    showMistakeBankSheet = true
                } label: {
                    Label("试卷错题本", systemImage: "scissors.badge.ellipsis")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }

            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(autoShutterStatusTitle)
                        .font(.caption.bold())
                        .foregroundStyle(edgeStabilityState?.shouldAutoCapture == true ? StudioTheme.success : StudioTheme.textPrimary)
                    Text("开启后持续评估纸张四角稳态，连续 3 帧稳定即自动锁定切边")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                Toggle("", isOn: $liveAutoShutterEnabled)
                    .labelsHidden()
                    .onChange(of: liveAutoShutterEnabled) { enabled in
                        edgeTracker.reset()
                        edgeStabilityState = nil
                        onNotify(enabled ? "已开启自动寻边稳拍：连续 3 帧稳定自动锁边" : "已关闭自动寻边稳拍")
                    }
            }
            .padding(8)
            .background(StudioTheme.elevated)
            .clipShape(RoundedRectangle(cornerRadius: 10))

            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(bookScanModeEnabled ? "书籍扫描模式 · 已启用双页拆解与曲面展平" : "书籍扫描模式（双页拆缝 · 书脊曲面展平 · 去手指）")
                            .font(.caption.bold())
                            .foregroundStyle(bookScanModeEnabled ? StudioTheme.brandText : StudioTheme.textPrimary)
                        Text("自动识别中缝阴影拆分为左右单页，拉直弯曲字行并擦除边缘按书手指")
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.textMuted)
                    }
                    Spacer()
                    Toggle("", isOn: $bookScanModeEnabled)
                        .labelsHidden()
                        .onChange(of: bookScanModeEnabled) { enabled in
                            onNotify(enabled ? "已开启书籍扫描模式：导入书页将自动拆双页、展平书脊并擦除边缘手指" : "已切换回普通单页文档扫描模式")
                        }
                }
                if bookScanModeEnabled {
                    Toggle("自动擦除边缘按书手指并补齐纸张底纹", isOn: $bookEraseFingersEnabled)
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
            }
            .padding(8)
            .background(StudioTheme.elevated)
            .clipShape(RoundedRectangle(cornerRadius: 10))
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var autoShutterStatusTitle: String {
        guard liveAutoShutterEnabled else { return "自动寻边稳拍（已关闭）" }
        if let st = edgeStabilityState {
            if st.shouldAutoCapture {
                return "自动寻边稳拍 · 已锁定 (\(st.steadyFrameCount)/\(st.requiredSteadyFrames))"
            } else if st.isDocumentDetected {
                return "自动寻边稳拍 · 稳定跟踪 (\(st.steadyFrameCount)/\(st.requiredSteadyFrames))"
            }
        }
        return "自动寻边稳拍 · 连续 3 帧稳定自动锁边"
    }

    private var emptyScannerCard: some View {
        VStack(spacing: 12) {
            Image(systemName: "doc.viewfinder")
                .font(.system(size: 40))
                .foregroundStyle(StudioTheme.brandText)
            Text("开始扫描合同、票据、讲义或证件")
                .font(.subheadline.bold())
                .foregroundStyle(StudioTheme.textPrimary)
            Text("支持多页连拍、相册批量导入，自动识别边缘透视矫正，一键去阴影增白、擦除试卷手写笔迹或保留红章。")
                .font(.caption)
                .foregroundStyle(StudioTheme.textMuted)
                .multilineTextAlignment(.center)
            HStack(spacing: 10) {
                Button("立即相册导入") {
                    showAlbumPicker = true
                }
                .buttonStyle(.borderedProminent)
                Button("制作证件 A4") {
                    showIdCardSheet = true
                }
                .buttonStyle(.bordered)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(24)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func previewStageCard(page: ActiveScanPage) -> some View {
        VStack(spacing: 10) {
            HStack {
                Text("第 \(selectedIndex + 1) / \(pages.count) 页 · \(page.filter.label)")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                Spacer()
                Button(isEditingQuad ? "完成调边" : "四角透视调边") {
                    if isEditingQuad {
                        isEditingQuad = false
                        reprocessPage(at: selectedIndex)
                    } else {
                        isEditingQuad = true
                    }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            if isEditingQuad {
                QuadCornerOverlayView(
                    image: page.originalImage,
                    quad: Binding(
                        get: {
                            guard selectedIndex >= 0, selectedIndex < pages.count else { return .full }
                            return pages[selectedIndex].quad
                        },
                        set: { newQuad in
                            guard selectedIndex >= 0, selectedIndex < pages.count else { return }
                            pages[selectedIndex].quad = newQuad
                        }
                    )
                )
                .frame(height: 310)
                .background(StudioTheme.stage)
                .clipShape(RoundedRectangle(cornerRadius: 12))

                HStack(spacing: 8) {
                    Button("自动找边") {
                        autoDetectCurrentQuad()
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button("恢复全图") {
                        guard selectedIndex < pages.count else { return }
                        pages[selectedIndex].quad = .full
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Spacer()

                    Button("应用透视裁切") {
                        isEditingQuad = false
                        reprocessPage(at: selectedIndex)
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                }
            } else {
                ZStack(alignment: .bottomTrailing) {
                    Image(uiImage: page.processedImage)
                        .resizable()
                        .scaledToFit()
                        .frame(maxWidth: .infinity, maxHeight: 320)
                        .background(StudioTheme.stage)
                        .clipShape(RoundedRectangle(cornerRadius: 12))

                    if !page.signatureStrokes.isEmpty {
                        Text("已签批")
                            .font(.caption2.bold())
                            .foregroundStyle(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(StudioTheme.brandPrimary.opacity(0.85))
                            .clipShape(Capsule())
                            .padding(8)
                    }
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func filterStripCard(page: ActiveScanPage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("扫描增强与试卷去手写滤镜（\(ScanEnhanceFilter.allCases.count) 种）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Spacer()
                Button("应用全部页") {
                    applyFilterToAllPages(page.filter)
                }
                .font(.caption2.bold())
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(ScanEnhanceFilter.allCases, id: \.rawValue) { f in
                        let active = page.filter == f
                        Button {
                            guard selectedIndex < pages.count else { return }
                            pages[selectedIndex].filter = f
                            reprocessPage(at: selectedIndex)
                        } label: {
                            Text(f.label)
                                .font(.caption.weight(active ? .bold : .medium))
                                .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                                .padding(.horizontal, 12)
                                .padding(.vertical, 7)
                                .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                .clipShape(Capsule())
                        }
                    }
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var multiPageStripCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("页面管理（共 \(pages.count) 页）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                Spacer()
                Button("清空全部", role: .destructive) {
                    pages = []
                    selectedIndex = 0
                    isEditingQuad = false
                }
                .font(.caption2)
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(Array(pages.enumerated()), id: \.element.id) { idx, item in
                        let isSel = idx == selectedIndex
                        Button {
                            selectedIndex = idx
                        } label: {
                            VStack(spacing: 4) {
                                Image(uiImage: item.processedImage)
                                    .resizable()
                                    .scaledToFill()
                                    .frame(width: 62, height: 82)
                                    .clipped()
                                    .clipShape(RoundedRectangle(cornerRadius: 8))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 8)
                                            .stroke(isSel ? StudioTheme.brandPrimary : StudioTheme.border, lineWidth: isSel ? 2.5 : 1)
                                    )
                                Text("P\(idx + 1)")
                                    .font(.caption2.bold())
                                    .foregroundStyle(isSel ? StudioTheme.brandText : StudioTheme.textMuted)
                            }
                        }
                    }
                }
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    Button {
                        moveCurrentPage(delta: -1)
                    } label: {
                        Label("左移", systemImage: "arrow.left")
                    }
                    .disabled(selectedIndex <= 0)
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button {
                        moveCurrentPage(delta: 1)
                    } label: {
                        Label("右移", systemImage: "arrow.right")
                    }
                    .disabled(selectedIndex >= pages.count - 1)
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button {
                        rotateCurrentPage()
                    } label: {
                        Label("旋转 90°", systemImage: "rotate.right")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button {
                        showSignatureSheet = true
                    } label: {
                        Label("电子签名", systemImage: "pencil.tip")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button {
                        splitCurrentBookSpreadPage()
                    } label: {
                        Label("双页拆左右", systemImage: "book.pages")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button {
                        decurveCurrentBookPage()
                    } label: {
                        Label("曲面展平/去手指", systemImage: "wand.and.rays")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button {
                        segmentCurrentPageToMistakeBank()
                    } label: {
                        Label("当前页拆错题", systemImage: "scissors.badge.ellipsis")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button(role: .destructive) {
                        deleteCurrentPage()
                    } label: {
                        Label("删除页", systemImage: "trash")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var documentOptionsCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("文档命名与防盗水印")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.textPrimary)

            TextField("文档标题（用于 PDF/Word 导出文件名）", text: $docTitle)
                .textFieldStyle(.roundedBorder)
                .font(.caption)

            HStack(spacing: 8) {
                TextField("防盗水印文字（留空不加，如：仅限本人办理业务使用）", text: $watermarkText)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                Button("应用水印") {
                    reprocessAllPages()
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            Picker("PDF 版面规格", selection: $pdfMode) {
                ForEach(PdfPageSizeMode.allCases, id: \.rawValue) { m in
                    Text(m.label).tag(m)
                }
            }
            .pickerStyle(.segmented)

            Divider().overlay(StudioTheme.border)

            VStack(alignment: .leading, spacing: 6) {
                Text("PPT 导出模式（支持原生可编辑文本框）")
                    .font(.caption2.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Picker("PPT 导出模式", selection: $pptxLayoutMode) {
                    ForEach(PptxLayoutMode.allCases, id: \.rawValue) { m in
                        Text(m.label).tag(m)
                    }
                }
                .pickerStyle(.segmented)
                Text(pptxLayoutMode.subtitle)
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            }

            Toggle("导出 Word 时附带高清原页扫描图", isOn: $docxIncludeImages)
                .font(.caption)
                .foregroundStyle(StudioTheme.textMuted)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var exportActionsCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("导出与分发")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                Button {
                    exportMultiPagePdf(shareAfter: false, uploadAfter: false)
                } label: {
                    Label("导出多页 PDF", systemImage: "doc.richtext")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)

                Button {
                    exportScannedDocx()
                } label: {
                    Label("导出 Word (.docx)", systemImage: "doc.text")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(StudioTheme.elevated)

                Button {
                    exportScannedPptx()
                } label: {
                    Label("导出 PPT (.pptx)", systemImage: "rectangle.stack")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(StudioTheme.elevated)

                Button {
                    saveAllPagesToPhotos()
                } label: {
                    Label("存系统相册", systemImage: "photo.badge.arrow.down")
                        .font(.caption)
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                Button {
                    saveToLocalScanVault()
                } label: {
                    Label("保存到本地扫描库", systemImage: "folder.badge.plus")
                        .font(.caption)
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                Button {
                    exportMultiPagePdf(shareAfter: false, uploadAfter: true)
                } label: {
                    Label("一键上传网盘", systemImage: "icloud.and.arrow.up")
                        .font(.caption)
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                Button {
                    exportMultiPagePdf(shareAfter: true, uploadAfter: false)
                } label: {
                    Label("系统分享 PDF", systemImage: "square.and.arrow.up")
                        .font(.caption)
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }

            Button {
                let imgs: [UIImage] = pages.map { p -> UIImage in p.processedImage }
                onSendToOcr(imgs)
            } label: {
                Label("送入「识字表格」提取文字与表格", systemImage: "text.viewfinder")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    // MARK: - Scanner Logic

    private func importAlbumItems(_ items: [PhotosPickerItem]) {
        busyMessage = "正在导入并自动识别文档边界…"
        Task {
            var loaded: [UIImage] = []
            for it in items {
                if let data = try? await it.loadTransferable(type: Data.self),
                   let img = UIImage(data: data) {
                    loaded.append(img)
                }
            }
            if loaded.isEmpty {
                busyMessage = ""
                onNotify("未能读取所选相册图片")
                return
            }
            appendScannedImages(loaded, autoDetectBorders: true)
        }
    }

    private func appendScannedImages(_ images: [UIImage], autoDetectBorders: Bool) {
        guard !images.isEmpty else { return }
        let wm = watermarkText
        let isBookMode = bookScanModeEnabled
        let eraseFingers = bookEraseFingersEnabled
        busyMessage = isBookMode
            ? "正在拆解双页书缝、展平曲面并擦除边缘手指…"
            : "正在优化扫描画质（共 \(images.count) 页）…"
        Task {
            let processed: [ActiveScanPage] = await Task.detached(priority: .userInitiated) {
                var results: [ActiveScanPage] = []
                for raw in images {
                    let norm = StudioImageEngine.normalizeOrientation(raw, maxDimension: 2200)
                    if isBookMode {
                        let pair = DocScannerNativeEngine.splitBookSpread(
                            image: norm,
                            applyDecurve: true,
                            eraseFingers: eraseFingers,
                            filter: .bookCurveClean
                        )
                        for sideImg in [pair.left, pair.right] {
                            let finalImg = wm.isEmpty ? sideImg : DocScannerNativeEngine.warpAndEnhancePage(
                                source: sideImg,
                                quad: .full,
                                filter: .original,
                                rotationDeg: 0,
                                watermarkText: wm,
                                signatureStrokes: [],
                                maxEdge: 1800
                            )
                            results.append(
                                ActiveScanPage(
                                    id: UUID().uuidString,
                                    originalImage: sideImg,
                                    processedImage: finalImg,
                                    quad: .full,
                                    filter: .bookCurveClean,
                                    rotationDeg: 0,
                                    signatureStrokes: []
                                )
                            )
                        }
                    } else {
                        let quad = autoDetectBorders ? DocScannerNativeEngine.autoDetectQuad(in: norm) : .full
                        let filter: ScanEnhanceFilter = .documentWhiten
                        let enhanced = DocScannerNativeEngine.warpAndEnhancePage(
                            source: norm,
                            quad: quad,
                            filter: filter,
                            rotationDeg: 0,
                            watermarkText: wm,
                            signatureStrokes: [],
                            maxEdge: 1800
                        )
                        results.append(
                            ActiveScanPage(
                                id: UUID().uuidString,
                                originalImage: norm,
                                processedImage: enhanced,
                                quad: quad,
                                filter: filter,
                                rotationDeg: 0,
                                signatureStrokes: []
                            )
                        )
                    }
                }
                return results
            }.value
            busyMessage = ""
            let firstNew = pages.count
            pages.append(contentsOf: processed)
            selectedIndex = min(firstNew, max(0, pages.count - 1))
            isEditingQuad = false
            onNotify(isBookMode ? "书籍扫描完成：已自动拆解并展平为 \(processed.count) 页单页" : "已添加 \(processed.count) 页扫描件，可继续调边或切换滤镜")
        }
    }

    private func splitCurrentBookSpreadPage() {
        guard selectedIndex >= 0, selectedIndex < pages.count else { return }
        let idx = selectedIndex
        let src = pages[idx].processedImage
        let eraseFingers = bookEraseFingersEnabled
        busyMessage = "正在识别书缝阴影并拆分为左右单页…"
        Task {
            let pair = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.splitBookSpread(
                    image: src,
                    applyDecurve: true,
                    eraseFingers: eraseFingers,
                    filter: .bookCurveClean
                )
            }.value
            busyMessage = ""
            guard idx < pages.count else { return }
            let leftPage = ActiveScanPage(
                id: UUID().uuidString,
                originalImage: pair.left,
                processedImage: pair.left,
                quad: .full,
                filter: .bookCurveClean,
                rotationDeg: 0,
                signatureStrokes: []
            )
            let rightPage = ActiveScanPage(
                id: UUID().uuidString,
                originalImage: pair.right,
                processedImage: pair.right,
                quad: .full,
                filter: .bookCurveClean,
                rotationDeg: 0,
                signatureStrokes: []
            )
            pages.remove(at: idx)
            pages.insert(rightPage, at: idx)
            pages.insert(leftPage, at: idx)
            selectedIndex = idx
            onNotify("已将跨页书稿拆分为左右 2 页并完成书脊展平")
        }
    }

    private func decurveCurrentBookPage() {
        guard selectedIndex >= 0, selectedIndex < pages.count else { return }
        let idx = selectedIndex
        let src = pages[idx].processedImage
        let isRight = (idx % 2 == 1)
        busyMessage = "正在执行 3D 书籍曲面网格展平与边缘手指智能擦除…"
        Task {
            let (cleaned, fingerPx) = await Task.detached(priority: .userInitiated) { () -> (UIImage, Int) in
                let dewarped = DocScannerNativeEngine.dewarpBookCurveImage(src).image
                let fingerRes = DocScannerNativeEngine.removeEdgeFingersFromImage(dewarped)
                let polished = DocScannerNativeEngine.decurveAndCleanBookPage(
                    image: fingerRes.image,
                    isRightPage: isRight,
                    eraseFingers: true,
                    filter: .bookCurveClean
                )
                return (polished, fingerRes.removedPixels)
            }.value
            busyMessage = ""
            if idx < pages.count {
                pages[idx].originalImage = cleaned
                pages[idx].processedImage = cleaned
                pages[idx].quad = .full
                let fingerHint = fingerPx > 0 ? "（已自动修复 \(fingerPx) 像素边缘手指遮挡）" : ""
                onNotify("已完成 3D 书页曲面展平与去阴影\(fingerHint)")
            }
        }
    }

    private func segmentCurrentPageToMistakeBank() {
        guard selectedIndex >= 0, selectedIndex < pages.count else { return }
        let src = pages[selectedIndex].processedImage
        let title = docHubSafeFileStem(docTitle, fallback: "试卷P\(selectedIndex + 1)")
        busyMessage = "正在按题号自动切分试卷并擦除手写笔迹…"
        Task {
            let res = await DocUltimateNativeEngine.segmentAndSaveExamQuestions(
                pageImage: src,
                paperTitle: title,
                eraseHandwriting: true
            )
            busyMessage = ""
            switch res {
            case .success(let pair):
                onNotify("已自动切分 \(pair.1.count) 道题目并存入错题本")
                showMistakeBankSheet = true
            case .failure(let err):
                onNotify("拆题失败：\(err.localizedDescription)")
            }
        }
    }

    private func autoDetectCurrentQuad() {
        guard selectedIndex < pages.count else { return }
        let src = pages[selectedIndex].originalImage
        let idx = selectedIndex
        busyMessage = "正在智能检测文档四角边界…"
        Task {
            let detected = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.autoDetectQuad(in: src)
            }.value
            busyMessage = ""
            if idx < pages.count {
                pages[idx].quad = detected
                if liveAutoShutterEnabled {
                    edgeStabilityState = edgeTracker.update(quad: detected, isValidDocument: detected != .full)
                }
                onNotify("已自动定位文档四边角点")
            }
        }
    }

    private func reprocessPage(at index: Int) {
        guard index >= 0, index < pages.count else { return }
        let snapshot = pages[index]
        let wm = watermarkText
        busyMessage = "正在应用扫描增强…"
        Task {
            let outImg = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.warpAndEnhancePage(
                    source: snapshot.originalImage,
                    quad: snapshot.quad,
                    filter: snapshot.filter,
                    rotationDeg: snapshot.rotationDeg,
                    watermarkText: wm,
                    signatureStrokes: snapshot.signatureStrokes,
                    maxEdge: 1800
                )
            }.value
            busyMessage = ""
            if index < pages.count, pages[index].id == snapshot.id {
                pages[index].processedImage = outImg
            }
        }
    }

    private func reprocessAllPages() {
        guard !pages.isEmpty else { return }
        let snapshot = pages
        let wm = watermarkText
        busyMessage = "正在批量刷新全部 \(snapshot.count) 页…"
        Task {
            let updated: [UIImage] = await Task.detached(priority: .userInitiated) {
                snapshot.map { page -> UIImage in
                    DocScannerNativeEngine.warpAndEnhancePage(
                        source: page.originalImage,
                        quad: page.quad,
                        filter: page.filter,
                        rotationDeg: page.rotationDeg,
                        watermarkText: wm,
                        signatureStrokes: page.signatureStrokes,
                        maxEdge: 1800
                    )
                }
            }.value
            busyMessage = ""
            for i in 0..<min(pages.count, updated.count) {
                pages[i].processedImage = updated[i]
            }
            onNotify("已更新全部 \(updated.count) 页增强效果与水印")
        }
    }

    private func applyFilterToAllPages(_ filter: ScanEnhanceFilter) {
        for i in pages.indices {
            pages[i].filter = filter
        }
        reprocessAllPages()
    }

    private func moveCurrentPage(delta: Int) {
        let target = selectedIndex + delta
        guard selectedIndex >= 0, selectedIndex < pages.count, target >= 0, target < pages.count else { return }
        pages.swapAt(selectedIndex, target)
        selectedIndex = target
    }

    private func rotateCurrentPage() {
        guard selectedIndex >= 0, selectedIndex < pages.count else { return }
        pages[selectedIndex].rotationDeg = (pages[selectedIndex].rotationDeg + 90) % 360
        reprocessPage(at: selectedIndex)
    }

    private func deleteCurrentPage() {
        guard selectedIndex >= 0, selectedIndex < pages.count else { return }
        pages.remove(at: selectedIndex)
        if selectedIndex >= pages.count {
            selectedIndex = max(0, pages.count - 1)
        }
        if pages.isEmpty { isEditingQuad = false }
    }

    private func applySignatureStrokes(_ strokes: [[NormPoint]]) {
        guard selectedIndex >= 0, selectedIndex < pages.count else { return }
        pages[selectedIndex].signatureStrokes = strokes
        reprocessPage(at: selectedIndex)
        onNotify(strokes.isEmpty ? "已清除本页电子签名" : "电子签名已叠加至当前页")
    }

    private func exportMultiPagePdf(shareAfter: Bool, uploadAfter: Bool) {
        guard !pages.isEmpty else { return }
        let imgs: [UIImage] = pages.map { p -> UIImage in p.processedImage }
        let mode = pdfMode
        let wm = watermarkText
        let stem = docHubSafeFileStem(docTitle, fallback: "PinShot_Scan_\(docHubTimestampTag())")
        let fname = "\(stem).pdf"
        busyMessage = "正在生成高清多页 PDF…"
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.exportPagesToPdf(pages: imgs, mode: mode, quality: 86, watermarkText: wm)
            }.value
            busyMessage = ""
            switch res {
            case .success(let data):
                let record = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: data,
                    fileName: fname,
                    format: "pdf",
                    sourceTag: "文档扫描"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                if uploadAfter {
                    onRequestCloudUpload(CloudUploadDraft(data: data, fileName: fname, mimeType: "application/pdf"))
                } else if shareAfter {
                    onShareURL(URL(fileURLWithPath: record.filePath))
                } else {
                    onNotify("多页 PDF 已保存：\(fname)（\(docHubFormatBytes(record.sizeBytes))）")
                }
            case .failure(let err):
                onNotify("导出 PDF 失败：\(err.localizedDescription)")
            }
        }
    }

    private func exportScannedDocx() {
        guard !pages.isEmpty else { return }
        let imgs: [UIImage] = pages.map { p -> UIImage in p.processedImage }
        let stem = docHubSafeFileStem(docTitle, fallback: "PinShot_Scan_\(docHubTimestampTag())")
        let fname = "\(stem).docx"
        let includeImgs = docxIncludeImages
        busyMessage = includeImgs ? "正在识别文字表格并封装图文 Word (.docx)…" : "正在提取标题、正文与原生表格封装纯编辑 Word…"
        Task {
            let res = await DocScannerNativeEngine.exportPagesToDocx(
                title: stem,
                pages: imgs,
                includeImages: includeImgs
            )
            busyMessage = ""
            switch res {
            case .success(let triple):
                let record = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: triple.0,
                    fileName: fname,
                    format: "docx",
                    sourceTag: "扫描转 Word"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                let tblNote = triple.2 > 0 ? "，还原 \(triple.2) 张原生表格" : ""
                onNotify("Word 文档已导出：\(fname)（识别 \(triple.1.charCount) 字\(tblNote)）")
                onShareURL(URL(fileURLWithPath: record.filePath))
            case .failure(let err):
                onNotify("导出 Word 失败：\(err.localizedDescription)")
            }
        }
    }

    private func exportScannedPptx() {
        guard !pages.isEmpty else { return }
        let imgs: [UIImage] = pages.map { p -> UIImage in p.processedImage }
        let stem = docHubSafeFileStem(docTitle, fallback: "PinShot_Slides_\(docHubTimestampTag())")
        let fname = "\(stem).pptx"
        let mode = pptxLayoutMode
        busyMessage = mode == .imageOnly
            ? "正在将 \(imgs.count) 页扫描件封装为高清 PPT…"
            : "正在离线识字并生成 \(imgs.count) 页可编辑 PPT（\(mode.label)）…"
        Task {
            let res = await DocScannerNativeEngine.exportPagesToEditablePptx(
                title: stem,
                pages: imgs,
                layoutMode: mode,
                quality: 86
            )
            busyMessage = ""
            switch res {
            case .success(let pair):
                let record = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: pair.0,
                    fileName: fname,
                    format: "pptx",
                    sourceTag: "扫描转 PPT"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                let boxNote = pair.1 > 0 ? "，含 \(pair.1) 个可编辑文本框" : ""
                onNotify("PPT 已导出（\(mode.label)）：\(fname)\(boxNote)")
                onShareURL(URL(fileURLWithPath: record.filePath))
            case .failure(let err):
                onNotify("导出 PPT 失败：\(err.localizedDescription)")
            }
        }
    }

    private func saveAllPagesToPhotos() {
        guard !pages.isEmpty else { return }
        let imgs: [UIImage] = pages.map { p -> UIImage in p.processedImage }
        busyMessage = "正在保存到系统相册…"
        Task {
            var okCount = 0
            for img in imgs {
                if case .success = await StudioImageEngine.saveImageToPhotos(img) {
                    okCount += 1
                }
            }
            busyMessage = ""
            onNotify(okCount > 0 ? "已保存 \(okCount) / \(imgs.count) 页到系统相册" : "未能保存到相册，请检查相册权限")
        }
    }

    private func saveToLocalScanVault() {
        guard !pages.isEmpty else { return }
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        var savedItems: [ScannedPageItem] = []
        for p in pages {
            let origPath = studio.writeImageFile(p.originalImage, prefix: "scan_orig", format: .jpeg, quality: 88)?.path ?? ""
            let procPath = studio.writeImageFile(p.processedImage, prefix: "scan_proc", format: .jpeg, quality: 90)?.path ?? origPath
            savedItems.append(
                ScannedPageItem(
                    id: p.id,
                    originalPath: origPath,
                    processedPath: procPath,
                    quad: p.quad,
                    filter: p.filter,
                    rotationDeg: p.rotationDeg,
                    ocrText: ""
                )
            )
        }
        let rec = ScannedDocumentRecord(
            id: "doc_\(nowMs)_\(UUID().uuidString.prefix(5))",
            title: docHubSafeFileStem(docTitle, fallback: "扫描文档"),
            folderName: "默认文档",
            pages: savedItems,
            createdAtMs: nowMs,
            updatedAtMs: nowMs,
            watermarkText: watermarkText
        )
        var all = DocScannerNativeEngine.loadScannedDocs()
        all.insert(rec, at: 0)
        DocScannerNativeEngine.saveScannedDocs(all)
        scannedDocs = all
        onNotify("已保存到本地扫描库（共 \(savedItems.count) 页），可在「网盘文档」标签页查看")
    }
}

// MARK: - Tab 1: High-Precision OCR, Proofreading, Editable Table & Structured Fields

private struct OcrTableTabView: View {
    @EnvironmentObject private var studio: StudioStore

    @Binding var convertedFiles: [ConvertedFileRecord]
    let incomingImages: [UIImage]
    let incomingToken: Int
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void
    let onRequestCloudUpload: (CloudUploadDraft) -> Void

    @State private var sourceImages: [UIImage] = []
    @State private var pageBreak: Bool = true
    @State private var editableText: String = ""
    @State private var translatedText: String = ""
    @State private var editableRows: [[String]] = []
    @State private var tableMergedSpans: [TableMergedSpan] = []
    @State private var recognizedFormulas: [RecognizedFormula] = []
    @State private var detectedTwoColumn: Bool = false
    @State private var extractedFields: [StructuredDocField] = []
    @State private var syncLinesV18: [ProofreadSyncLineV18] = []
    @State private var selectedSyncLineId: String? = nil
    @State private var multiTablesBucketV18: [NamedTableInputV18] = []
    @State private var xlsxMergeModeV18: XlsxTableMergeModeV18 = .multiSheet
    @State private var busyMessage: String = ""

    @State private var showSinglePicker: Bool = false
    @State private var singlePickerItem: PhotosPickerItem?
    @State private var showBatchPicker: Bool = false
    @State private var batchPickerItems: [PhotosPickerItem] = []
    @State private var showMistakeBankSheet: Bool = false

    private var currentTable: RecognizedTable? {
        guard !editableRows.isEmpty else { return nil }
        let colCount = editableRows.map { row -> Int in row.count }.max() ?? 0
        guard colCount > 0 else { return nil }
        let normalized: [[String]] = editableRows.map { row -> [String] in
            if row.count == colCount { return row }
            return row + Array(repeating: "", count: colCount - row.count)
        }
        return RecognizedTable(rows: normalized, columnCount: colCount, mergedSpans: tableMergedSpans)
    }

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                ocrInputCard

                if !busyMessage.isEmpty {
                    busyStatusBar(busyMessage)
                }

                if let firstImg = sourceImages.first, !syncLinesV18.isEmpty {
                    ImageTextSyncProofreadCardV18(
                        sourceImage: firstImg,
                        lines: $syncLinesV18,
                        selectedId: $selectedSyncLineId,
                        onTextEdited: {
                            editableText = syncLinesV18.map(\.text).joined(separator: "\n")
                        }
                    )
                }

                proofreadEditorCard

                FormulaRecognitionCardView(
                    formulas: $recognizedFormulas,
                    isTwoColumnLayout: detectedTwoColumn,
                    onNotify: onNotify
                )

                if !translatedText.isEmpty {
                    translationResultCard
                }

                editableTableCard

                if !extractedFields.isEmpty {
                    structuredFieldsCard
                }
            }
            .padding(12)
        }
        .photosPicker(isPresented: $showSinglePicker, selection: $singlePickerItem, matching: .images)
        .photosPicker(isPresented: $showBatchPicker, selection: $batchPickerItems, maxSelectionCount: 20, matching: .images)
        .sheet(isPresented: $showMistakeBankSheet) {
            ExamMistakeBankStudioSheet(
                convertedFiles: $convertedFiles,
                onShareURL: onShareURL,
                onNotify: onNotify
            )
        }
        .onChange(of: singlePickerItem) { item in
            guard let item else { return }
            singlePickerItem = nil
            Task {
                if let d = try? await item.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                    sourceImages = [img]
                    await runOcr(on: [img])
                } else {
                    onNotify("读取图片失败")
                }
            }
        }
        .onChange(of: batchPickerItems) { items in
            guard !items.isEmpty else { return }
            let snapshot = items
            batchPickerItems = []
            Task {
                var loaded: [UIImage] = []
                for it in snapshot {
                    if let d = try? await it.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                        loaded.append(img)
                    }
                }
                guard !loaded.isEmpty else {
                    onNotify("未能读取所选图片")
                    return
                }
                sourceImages = loaded
                await runOcr(on: loaded)
            }
        }
        .onChange(of: incomingToken) { _ in
            guard !incomingImages.isEmpty else { return }
            sourceImages = incomingImages
            Task {
                await runOcr(on: incomingImages)
            }
        }
        .onAppear {
            if !incomingImages.isEmpty && sourceImages.isEmpty && editableText.isEmpty {
                sourceImages = incomingImages
                Task {
                    await runOcr(on: incomingImages)
                }
            }
        }
    }

    private var ocrInputCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("高精度离线识字与表格还原")
                        .font(.subheadline.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                    Text("自动还原段落、二维表格与票据字段，支持批量最多 20 页")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                if !sourceImages.isEmpty {
                    Text("已选 \(sourceImages.count) 页")
                        .font(.caption2.bold())
                        .foregroundStyle(StudioTheme.brandText)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(StudioTheme.brandPrimary.opacity(0.18))
                        .clipShape(Capsule())
                }
            }

            HStack(spacing: 8) {
                Button {
                    showSinglePicker = true
                } label: {
                    Label("单图识字提表", systemImage: "text.viewfinder")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)

                Button {
                    showBatchPicker = true
                } label: {
                    Label("批量多图 (≤20)", systemImage: "photo.stack")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)

                Button {
                    showMistakeBankSheet = true
                } label: {
                    Label("错题本组卷", systemImage: "scissors.badge.ellipsis")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }

            Toggle("多页识别结果自动插入分页分隔线", isOn: $pageBreak)
                .font(.caption)
                .foregroundStyle(StudioTheme.textMuted)

            if !sourceImages.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(Array(sourceImages.enumerated()), id: \.offset) { idx, img in
                            Image(uiImage: img)
                                .resizable()
                                .scaledToFill()
                                .frame(width: 52, height: 66)
                                .clipped()
                                .clipShape(RoundedRectangle(cornerRadius: 6))
                                .overlay(
                                    Text("\(idx + 1)")
                                        .font(.system(size: 9, weight: .bold))
                                        .foregroundStyle(.white)
                                        .padding(3)
                                        .background(Color.black.opacity(0.6))
                                        .clipShape(RoundedRectangle(cornerRadius: 4)),
                                    alignment: .bottomTrailing
                                )
                        }
                    }
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var proofreadEditorCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("校对与编辑文本")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                Spacer()
                Text("\(editableText.count) 字")
                    .font(.caption2.monospaced())
                    .foregroundStyle(StudioTheme.textMuted)
            }

            TextEditor(text: $editableText)
                .font(.callout)
                .foregroundStyle(StudioTheme.textPrimary)
                .scrollContentBackground(.hidden)
                .padding(8)
                .frame(minHeight: 160)
                .background(StudioTheme.stage)
                .overlay(
                    RoundedRectangle(cornerRadius: 10)
                        .stroke(StudioTheme.border, lineWidth: 1)
                )
                .clipShape(RoundedRectangle(cornerRadius: 10))

            TtsProofreadingReaderBar(text: editableText)

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    Button("规范标点与空格") {
                        editableText = DocScannerAlgorithms.cleanAndFormatOcrText(
                            editableText,
                            addCjkSpacing: true,
                            normalizePunctuation: true,
                            removeBlankLines: true
                        )
                        onNotify("已完成标点规范与中英文混排整理")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button("复制全文") {
                        UIPasteboard.general.string = editableText
                        onNotify("已复制全部文字到剪贴板")
                    }
                    .disabled(editableText.isEmpty)
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button("翻译对照") {
                        runTranslate()
                    }
                    .disabled(editableText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
            }

            HStack(spacing: 8) {
                Button("导出 TXT") {
                    exportPlainText(format: "txt")
                }
                .disabled(editableText.isEmpty)
                .buttonStyle(.bordered)
                .controlSize(.small)
                .frame(maxWidth: .infinity)

                Button("导出 MD") {
                    exportPlainText(format: "md")
                }
                .disabled(editableText.isEmpty && currentTable == nil)
                .buttonStyle(.bordered)
                .controlSize(.small)
                .frame(maxWidth: .infinity)

                Button("导出 Word") {
                    exportOcrToDocx()
                }
                .disabled(editableText.isEmpty && currentTable == nil)
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .frame(maxWidth: .infinity)
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var translationResultCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("译文对照结果")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.success)
                Spacer()
                Button("复制译文") {
                    UIPasteboard.general.string = translatedText
                    onNotify("已复制译文")
                }
                .font(.caption2)
                Button("收起") {
                    translatedText = ""
                }
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)
            }
            Text(translatedText)
                .font(.caption)
                .foregroundStyle(StudioTheme.textPrimary)
                .textSelection(.enabled)
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(StudioTheme.stage)
                .clipShape(RoundedRectangle(cornerRadius: 10))
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var editableTableCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("可编辑识别表格")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Spacer()
                if editableRows.isEmpty {
                    Button("+ 新建空白表格") {
                        editableRows = [["项目", "内容", "备注"], ["", "", ""]]
                    }
                    .font(.caption2.bold())
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                } else {
                    Button("+ 加行") { addTableRow() }
                        .font(.caption2)
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    Button("+ 加列") { addTableColumn() }
                        .font(.caption2)
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    Button("清空", role: .destructive) { editableRows = [] }
                        .font(.caption2)
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                }
            }

            if editableRows.isEmpty {
                Text("导入含表格的图片后将自动解析为可编辑网格，也可点击右上角手动新建表格并导出 Excel / CSV。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            } else {
                let colCount = max(1, editableRows.map { r -> Int in r.count }.max() ?? 1)
                ScrollView(.horizontal, showsIndicators: true) {
                    VStack(spacing: 4) {
                        ForEach(0..<editableRows.count, id: \.self) { rIdx in
                            HStack(spacing: 4) {
                                Text("\(rIdx + 1)")
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(StudioTheme.textMuted)
                                    .frame(width: 22)

                                ForEach(0..<colCount, id: \.self) { cIdx in
                                    TextField(
                                        rIdx == 0 ? "列 \(cIdx + 1)" : "",
                                        text: cellBinding(row: rIdx, col: cIdx)
                                    )
                                    .font(.caption)
                                    .foregroundStyle(StudioTheme.textPrimary)
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 6)
                                    .frame(width: 112, alignment: .leading)
                                    .background(rIdx == 0 ? StudioTheme.brandPrimary.opacity(0.22) : StudioTheme.elevated)
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 6)
                                            .stroke(StudioTheme.border, lineWidth: 1)
                                    )
                                    .clipShape(RoundedRectangle(cornerRadius: 6))
                                }

                                if editableRows.count > 1 {
                                    Button(role: .destructive) {
                                        if rIdx < editableRows.count {
                                            editableRows.remove(at: rIdx)
                                        }
                                    } label: {
                                        Image(systemName: "minus.circle")
                                            .font(.caption)
                                            .foregroundStyle(StudioTheme.danger)
                                    }
                                    .accessibilityLabel("删除第 \(rIdx + 1) 行")
                                }
                            }
                        }
                    }
                    .padding(.vertical, 4)
                }

                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                    Button {
                        exportTableXlsx(uploadAfter: false)
                    } label: {
                        Label("导出 Excel (.xlsx)", systemImage: "tablecells")
                            .font(.caption.bold())
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)

                    Button {
                        exportTableCsv()
                    } label: {
                        Label("导出 CSV", systemImage: "doc.plaintext")
                            .font(.caption)
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)

                    Button {
                        if let tbl = currentTable {
                            UIPasteboard.general.string = DocScannerAlgorithms.tableToMarkdown(tbl)
                            onNotify("Markdown 表格已复制到剪贴板")
                        }
                    } label: {
                        Label("复制 MD 表格", systemImage: "doc.on.clipboard")
                            .font(.caption)
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)

                    Button {
                        exportTableXlsx(uploadAfter: true)
                    } label: {
                        Label("上传 Excel 到网盘", systemImage: "icloud.and.arrow.up")
                            .font(.caption)
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                }

                multiTableXlsxMergeBar
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var multiTableXlsxMergeBar: some View {
        VStack(alignment: .leading, spacing: 8) {
            Divider().overlay(StudioTheme.border)
            HStack {
                Text("多表合并导出单个 Excel 工作簿（队列 \(multiTablesBucketV18.count) 表）")
                    .font(.caption2.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Spacer()
                Button("+ 加入当前表") {
                    if !editableRows.isEmpty {
                        multiTablesBucketV18.append(NamedTableInputV18(
                            sheetName: "表格\(multiTablesBucketV18.count + 1)",
                            rows: editableRows
                        ))
                        onNotify("已加入多表合并队列（共 \(multiTablesBucketV18.count) 张表）")
                    }
                }
                .font(.caption2)
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }
            Picker("合并模式", selection: $xlsxMergeModeV18) {
                ForEach(XlsxTableMergeModeV18.allCases, id: \.rawValue) { m in
                    Text(m.rawValue).tag(m)
                }
            }
            .pickerStyle(.segmented)
            Button {
                exportMergedTablesXlsxV18()
            } label: {
                Label("导出多表合并工作簿 (.xlsx)", systemImage: "tablecells.badge.ellipsis")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(multiTablesBucketV18.isEmpty && editableRows.isEmpty)
            .buttonStyle(.borderedProminent)
            .controlSize(.small)
        }
    }

    private func exportMergedTablesXlsxV18() {
        let tablesToMerge = multiTablesBucketV18.isEmpty
            ? [NamedTableInputV18(sheetName: "Sheet1", rows: editableRows)]
            : multiTablesBucketV18
        switch DocUltimateV18Core.exportMergedTablesToXlsxV18(tables: tablesToMerge, mode: xlsxMergeModeV18) {
        case .success(let xlsxData):
            let fname = "PinShot_MergedTables_\(docHubTimestampTag()).xlsx"
            let rec = DocScannerNativeEngine.saveExportedFile(
                studio: studio,
                data: xlsxData,
                fileName: fname,
                format: "xlsx",
                sourceTag: xlsxMergeModeV18.rawValue
            )
            convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
            onNotify("已导出合并工作簿 \(fname)（\(xlsxMergeModeV18.rawValue)）")
            onShareURL(URL(fileURLWithPath: rec.filePath))
        case .failure(let err):
            onNotify("合并导出失败：\(err.localizedDescription)")
        }
    }

    private var structuredFieldsCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("智能提取票据 / 证照关键字段（\(extractedFields.count) 项）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.proText)
                Spacer()
                Button("复制全部") {
                    let all = extractedFields
                        .map { f -> String in "\(f.label)：\(f.value)" }
                        .joined(separator: "\n")
                    UIPasteboard.general.string = all
                    onNotify("已复制全部结构化字段")
                }
                .font(.caption2)
            }

            ForEach(extractedFields) { field in
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 6) {
                            Text(field.category)
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(StudioTheme.brandText)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(StudioTheme.brandPrimary.opacity(0.16))
                                .clipShape(Capsule())
                            Text(field.label)
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.textMuted)
                        }
                        Text(field.value)
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.textPrimary)
                            .textSelection(.enabled)
                    }
                    Spacer()
                    Button("复制") {
                        UIPasteboard.general.string = field.value
                        onNotify("已复制 \(field.label)")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }
                .padding(8)
                .background(StudioTheme.elevated)
                .clipShape(RoundedRectangle(cornerRadius: 8))
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    // MARK: - OCR & Table Logic

    private func runOcr(on images: [UIImage]) async {
        guard !images.isEmpty else { return }
        busyMessage = "正在离线高精度识别文字与表格（共 \(images.count) 页）…"
        let res: Result<OcrStructuredResult, Error>
        if images.count == 1 {
            res = await DocScannerNativeEngine.recognizeStructuredOcr(image: images[0])
        } else {
            res = await DocScannerNativeEngine.batchRecognizeOcr(images: images, pageBreak: pageBreak)
        }
        busyMessage = ""
        switch res {
        case .success(let parsed):
            editableText = parsed.formattedText
            editableRows = parsed.table?.rows ?? []
            tableMergedSpans = parsed.table?.mergedSpans ?? []
            recognizedFormulas = parsed.formulas
            detectedTwoColumn = parsed.isTwoColumnLayout
            extractedFields = parsed.extractedFields
            translatedText = ""
            syncLinesV18 = parsed.lines.enumerated().map { idx, box in
                ProofreadSyncLineV18(
                    id: "sync_\(idx)",
                    pageIndex: max(0, Int(floor(box.top))),
                    text: box.text,
                    left: box.left,
                    top: box.top - floor(box.top),
                    right: box.right,
                    bottom: box.bottom - floor(box.top)
                )
            }
            selectedSyncLineId = syncLinesV18.first?.id
            if let tbl = parsed.table, !tbl.rows.isEmpty {
                multiTablesBucketV18.append(NamedTableInputV18(
                    sheetName: "表格\(multiTablesBucketV18.count + 1)",
                    rows: tbl.rows
                ))
            }
            let tblHint = parsed.table.map { "，检测到 \($0.rows.count) 行表格" } ?? ""
            let fmlHint = parsed.formulas.isEmpty ? "" : "，解析 \(parsed.formulas.count) 条公式"
            onNotify("识别完成：共 \(parsed.charCount) 字\(tblHint)\(fmlHint)")
        case .failure(let err):
            onNotify("识字失败：\(err.localizedDescription)")
        }
    }

    private func runTranslate() {
        let content = editableText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !content.isEmpty else { return }
        guard !studio.translateEndpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            onNotify("请先在「设置/Pro」中配置自定义翻译接口地址")
            return
        }
        busyMessage = "正在调用已配置翻译接口进行对照翻译…"
        Task {
            let res = await CloudUploadAndTranslateService.translateText(
                content,
                endpoint: studio.translateEndpoint,
                apiKey: studio.translateApiKey,
                model: studio.translateModel
            )
            busyMessage = ""
            switch res {
            case .success(let output):
                translatedText = output
                onNotify("翻译对照已完成")
            case .failure(let err):
                onNotify("翻译失败：\(err.localizedDescription)")
            }
        }
    }

    private func cellBinding(row: Int, col: Int) -> Binding<String> {
        Binding(
            get: {
                guard row >= 0, row < editableRows.count, col >= 0, col < editableRows[row].count else { return "" }
                return editableRows[row][col]
            },
            set: { newVal in
                guard row >= 0, row < editableRows.count else { return }
                if col >= editableRows[row].count {
                    editableRows[row].append(contentsOf: Array(repeating: "", count: col - editableRows[row].count + 1))
                }
                editableRows[row][col] = newVal
            }
        )
    }

    private func addTableRow() {
        let cols = max(1, editableRows.map { r -> Int in r.count }.max() ?? 3)
        editableRows.append(Array(repeating: "", count: cols))
    }

    private func addTableColumn() {
        if editableRows.isEmpty {
            editableRows = [["列 1"], [""]]
            return
        }
        for i in editableRows.indices {
            editableRows[i].append(i == 0 ? "列 \(editableRows[i].count + 1)" : "")
        }
    }

    private func exportPlainText(format: String) {
        var content = editableText
        if format == "md", let tbl = currentTable {
            let mdTable = DocScannerAlgorithms.tableToMarkdown(tbl)
            if !content.isEmpty { content += "\n\n" }
            content += mdTable
        }
        let data = Data(content.utf8)
        let fname = "PinShot_Text_\(docHubTimestampTag()).\(format)"
        let rec = DocScannerNativeEngine.saveExportedFile(
            studio: studio,
            data: data,
            fileName: fname,
            format: format,
            sourceTag: "识字表格"
        )
        convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
        onNotify("已导出 \(fname)")
        onShareURL(URL(fileURLWithPath: rec.filePath))
    }

    private func exportOcrToDocx() {
        let text = editableText
        let tbl = currentTable
        let fmls = recognizedFormulas
        let colCnt = detectedTwoColumn ? 2 : 1
        let fname = "PinShot_OCR_\(docHubTimestampTag()).docx"
        busyMessage = "正在生成含原生表格与可编辑公式的 Word (.docx)…"
        Task {
            let data = await Task.detached(priority: .userInitiated) {
                let paras = text.components(separatedBy: .newlines).filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
                return OfficeOpenXmlExporter.buildDocx(
                    title: "瞬贴识字文档",
                    paragraphs: paras,
                    tables: tbl.map { [$0] } ?? [],
                    embeddedPageJpegs: [],
                    includeImages: false,
                    formulas: fmls,
                    columnCount: colCnt
                )
            }.value
            busyMessage = ""
            let rec = DocScannerNativeEngine.saveExportedFile(
                studio: studio,
                data: data,
                fileName: fname,
                format: "docx",
                sourceTag: "识字转 Word"
            )
            convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
            onNotify("已导出 Word 文档：\(fname)")
            onShareURL(URL(fileURLWithPath: rec.filePath))
        }
    }

    private func exportTableXlsx(uploadAfter: Bool) {
        guard let tbl = currentTable else { return }
        let fname = "PinShot_Table_\(docHubTimestampTag()).xlsx"
        busyMessage = "正在生成 Excel (.xlsx)…"
        Task {
            let data = await Task.detached(priority: .userInitiated) {
                OfficeOpenXmlExporter.buildXlsx(sheetName: "识别表格", table: tbl)
            }.value
            busyMessage = ""
            let rec = DocScannerNativeEngine.saveExportedFile(
                studio: studio,
                data: data,
                fileName: fname,
                format: "xlsx",
                sourceTag: "表格转 Excel"
            )
            convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
            if uploadAfter {
                onRequestCloudUpload(CloudUploadDraft(data: data, fileName: fname, mimeType: docHubMimeType(forExt: "xlsx")))
            } else {
                onNotify("Excel 已导出：\(fname)")
                onShareURL(URL(fileURLWithPath: rec.filePath))
            }
        }
    }

    private func exportTableCsv() {
        guard let tbl = currentTable else { return }
        let data = DocScannerAlgorithms.tableToCsvData(tbl)
        let fname = "PinShot_Table_\(docHubTimestampTag()).csv"
        let rec = DocScannerNativeEngine.saveExportedFile(
            studio: studio,
            data: data,
            fileName: fname,
            format: "csv",
            sourceTag: "表格转 CSV"
        )
        convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
        onNotify("CSV 已导出（含 UTF-8 BOM）：\(fname)")
        onShareURL(URL(fileURLWithPath: rec.filePath))
    }
}

// MARK: - Tab 2: All-In-One PDF & Office Format Converter

private struct PdfConverterTabView: View {
    @EnvironmentObject private var studio: StudioStore

    @Binding var convertedFiles: [ConvertedFileRecord]
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void
    let onRequestCloudUpload: (CloudUploadDraft) -> Void

    @State private var busyMessage: String = ""
    @State private var embedOriginalImagesInDocx: Bool = false
    @State private var pptxLayoutMode: PptxLayoutMode = .editableOverlay
    @State private var splitRangeSpec: String = "1-3"
    @State private var compressQuality: Double = 62
    @State private var pdfWatermarkText: String = ""
    @State private var pdfPasswordInput: String = ""
    @State private var showPdfPassword: Bool = false
    @State private var renderedPdfThumbs: [UIImage] = []

    @State private var pendingSingleAction: PdfConverterSingleAction = .toDocx
    @State private var showSinglePdfImporter: Bool = false
    @State private var showMultiPdfImporter: Bool = false
    @State private var showOfficeToPdfImporter: Bool = false
    @State private var visualEditSession: VisualPdfEditSessionTarget? = nil
    @State private var contractSealFormSession: VisualPdfEditSessionTarget? = nil
    @State private var fullDocTranslateSession: VisualPdfEditSessionTarget? = nil
    @State private var pendingMultiImageFormat: MultiImageTargetFormat = .pdf
    @State private var showMultiImagePicker: Bool = false
    @State private var multiImageItems: [PhotosPickerItem] = []
    @State private var showTextToDocSheet: Bool = false
    @State private var showDocUltimateV18Sheet: Bool = false
    @State private var showV18UnlockPdfImporter: Bool = false
    @State private var showV18PdfToRichImporter: Bool = false
    @State private var pendingV18UnlockPassword: String = ""
    @State private var pendingV18RichTarget: RichDocTargetFormatV18 = .epub

    private var officeAllowedTypes: [UTType] {
        var list: [UTType] = []
        for ext in ["docx", "xlsx", "pptx", "doc", "wps", "xls", "et", "ppt", "dps", "rtf", "epub", "html", "htm"] {
            if let t = UTType(filenameExtension: ext) { list.append(t) }
        }
        list.append(contentsOf: [.data, .item])
        return list
    }

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                if !busyMessage.isEmpty {
                    busyStatusBar(busyMessage)
                }

                visualEditorAndReverseOfficeCard
                pdfFormatConvertCard
                pdfSecurityCard
                pdfEditToolsCard
                textAndImageConvertCard

                if !renderedPdfThumbs.isEmpty {
                    renderedPagesPreviewCard
                }

                recentConvertedFilesCard
            }
            .padding(12)
        }
        .background(
            ZStack {
                Color.clear
                    .frame(width: 0, height: 0)
                    .fileImporter(
                        isPresented: $showSinglePdfImporter,
                        allowedContentTypes: [.pdf],
                        allowsMultipleSelection: false
                    ) { result in
                        if case .success(let urls) = result, let url = urls.first {
                            handleSinglePdfSelection(url)
                        }
                    }

                Color.clear
                    .frame(width: 0, height: 0)
                    .fileImporter(
                        isPresented: $showMultiPdfImporter,
                        allowedContentTypes: [.pdf],
                        allowsMultipleSelection: true
                    ) { result in
                        if case .success(let urls) = result, !urls.isEmpty {
                            handleMultiPdfMerge(urls)
                        }
                    }

                Color.clear
                    .frame(width: 0, height: 0)
                    .fileImporter(
                        isPresented: $showOfficeToPdfImporter,
                        allowedContentTypes: officeAllowedTypes,
                        allowsMultipleSelection: false
                    ) { result in
                        if case .success(let urls) = result, let url = urls.first {
                            handleOfficeToPdfSelection(url)
                        }
                    }

                Color.clear
                    .frame(width: 0, height: 0)
                    .fileImporter(
                        isPresented: $showV18UnlockPdfImporter,
                        allowedContentTypes: [.pdf],
                        allowsMultipleSelection: false
                    ) { result in
                        if case .success(let urls) = result, let url = urls.first {
                            handleV18ModernPdfUnlock(url)
                        }
                    }

                Color.clear
                    .frame(width: 0, height: 0)
                    .fileImporter(
                        isPresented: $showV18PdfToRichImporter,
                        allowedContentTypes: [.pdf],
                        allowsMultipleSelection: false
                    ) { result in
                        if case .success(let urls) = result, let url = urls.first {
                            handleV18PdfToRichDoc(url)
                        }
                    }
            }
        )
        .sheet(isPresented: $showDocUltimateV18Sheet) {
            DocUltimateV18SheetView(
                onRunAction: { act in
                    showDocUltimateV18Sheet = false
                    handleDocUltimateV18Action(act)
                },
                onDismiss: { showDocUltimateV18Sheet = false }
            )
        }
        .fullScreenCover(item: $visualEditSession) { target in
            VisualPdfPageEditorSheet(
                sourceURL: target.url,
                documentStem: target.stem,
                onSaved: { _, savedURL in
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onShareURL(savedURL)
                },
                onNotify: onNotify
            )
        }
        .fullScreenCover(item: $contractSealFormSession) { target in
            ContractStraddleSealAndFormSheet(
                sourceURL: target.url,
                documentStem: target.stem,
                convertedFiles: $convertedFiles,
                onShareURL: onShareURL,
                onNotify: onNotify
            )
        }
        .fullScreenCover(item: $fullDocTranslateSession) { target in
            PdfFullDocumentTranslationSheet(
                sourceURL: target.url,
                documentStem: target.stem,
                convertedFiles: $convertedFiles,
                onShareURL: onShareURL,
                onNotify: onNotify
            )
        }
        .photosPicker(
            isPresented: $showMultiImagePicker,
            selection: $multiImageItems,
            maxSelectionCount: 25,
            matching: .images
        )
        .onChange(of: multiImageItems) { items in
            guard !items.isEmpty else { return }
            let snapshot = items
            multiImageItems = []
            handleMultiImageConversion(snapshot)
        }
        .sheet(isPresented: $showTextToDocSheet) {
            TextToDocSheet(
                onExportPdf: { title, text in
                    showTextToDocSheet = false
                    convertPlainTextToPdf(title: title, text: text)
                },
                onExportDocx: { title, text in
                    showTextToDocSheet = false
                    convertPlainTextToDocx(title: title, text: text)
                },
                onCancel: { showTextToDocSheet = false }
            )
        }
    }

    private var visualEditorAndReverseOfficeCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("可视化 PDF 精编盖章 · 办公文档反向转 PDF")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                converterTile("PDF 页面精编与红章", "调序旋转·涂改改字·盖公章", "seal.fill") {
                    pendingSingleAction = .visualPageEditor
                    showSinglePdfImporter = true
                }
                converterTile("多页合同骑缝章与填表", "无损增量填表·PKCS#7签章", "checkmark.seal.fill") {
                    pendingSingleAction = .straddleSealAndForm
                    showSinglePdfImporter = true
                }
                converterTile("书页页码重排 · 板书提纯", "缺页诊断·黑板投影转PPTX", "doc.text.magnifyingglass") {
                    let probe = DocUltimateV17Core.reorderScannedBookPages(["第 2 页", "第 1 页"])
                    let plan = CloudVaultAndKaraokeV17Core.planChunkedUpload(fileName: "doc.pdf", data: Data(repeating: 0, count: 1024))
                    onNotify("无损填表、PKCS#7 验签、三线表/板书提纯与 4MB 云秒传已就绪（测试重排 \(probe.swappedCount) 页 · \(plan.chunks.count) 分片）")
                }
                converterTile("PDF 全文双语对照翻译", "跨页排版回填·左右双语对照", "character.book.closed.fill") {
                    pendingSingleAction = .fullDocumentTranslation
                    showSinglePdfImporter = true
                }
                converterTile("全系办公/富文本转 PDF", "doc/wps/xls/ppt/rtf/epub/html", "arrow.uturn.backward.square") {
                    showOfficeToPdfImporter = true
                }
                converterTile("PDF 2.0解锁 · 国密签章", "AES-256·SM2/SM3·PDF转EPUB", "lock.shield.fill") {
                    showDocUltimateV18Sheet = true
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var pdfFormatConvertCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("PDF 格式互转（本地离线处理）")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            Toggle("PDF / 多图转 Word 时同时嵌入高清原页图片", isOn: $embedOriginalImagesInDocx)
                .font(.caption)
                .foregroundStyle(StudioTheme.textMuted)

            VStack(alignment: .leading, spacing: 6) {
                Text("PPT 转换版式")
                    .font(.caption2.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                Picker("PPT 转换版式", selection: $pptxLayoutMode) {
                    ForEach(PptxLayoutMode.allCases, id: \.rawValue) { m in
                        Text(m.label).tag(m)
                    }
                }
                .pickerStyle(.segmented)
                Text(pptxLayoutMode.subtitle)
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            }

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                converterTile("PDF 转高清图片", "逐页渲染并存相册", "photo.on.rectangle") {
                    pendingSingleAction = .toImages
                    showSinglePdfImporter = true
                }
                converterTile("PDF 转 Word (.docx)", "标题段落与原生表格", "doc.text") {
                    pendingSingleAction = .toDocx
                    showSinglePdfImporter = true
                }
                converterTile("PDF 转 Excel (.xlsx)", "精准提取二维表格", "tablecells") {
                    pendingSingleAction = .toXlsx
                    showSinglePdfImporter = true
                }
                converterTile("PDF 转 PPT (.pptx)", pptxLayoutMode.label, "rectangle.stack") {
                    pendingSingleAction = .toPptx
                    showSinglePdfImporter = true
                }
                converterTile("PDF 转纯文本 / MD", "批量抽字导出文档", "doc.plaintext") {
                    pendingSingleAction = .toTextMd
                    showSinglePdfImporter = true
                }
                converterTile("电子 PDF 高保真转 Word", "保留字号配色超链接与线框表", "doc.richtext") {
                    pendingSingleAction = .highFidelityDocx
                    showSinglePdfImporter = true
                }
                converterTile("电子 PDF 线框表转 Excel", "矢量表格线与合并格精准还原", "tablecells.badge.ellipsis") {
                    pendingSingleAction = .highFidelityXlsx
                    showSinglePdfImporter = true
                }
                converterTile("电子 PDF 原生流转 PPT", "保留标题配色与矢量表格页", "play.rectangle.on.rectangle") {
                    pendingSingleAction = .highFidelityPptx
                    showSinglePdfImporter = true
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var pdfSecurityCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("PDF 加密保护与密码解锁")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            HStack(spacing: 8) {
                if showPdfPassword {
                    TextField("输入 PDF 打开密码", text: $pdfPasswordInput)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption)
                } else {
                    SecureField("输入 PDF 打开密码", text: $pdfPasswordInput)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption)
                }
                Button {
                    showPdfPassword.toggle()
                } label: {
                    Image(systemName: showPdfPassword ? "eye.slash" : "eye")
                        .font(.caption)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .accessibilityLabel(showPdfPassword ? "隐藏密码" : "显示密码")
            }

            HStack(spacing: 8) {
                Button {
                    pendingSingleAction = .encryptPdf
                    showSinglePdfImporter = true
                } label: {
                    Label("PDF 加密保护", systemImage: "lock.doc")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .disabled(pdfPasswordInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .buttonStyle(.borderedProminent)

                Button {
                    pendingSingleAction = .unlockPdf
                    showSinglePdfImporter = true
                } label: {
                    Label("PDF 密码解锁", systemImage: "lock.open")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .disabled(pdfPasswordInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .buttonStyle(.bordered)
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var pdfEditToolsCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("PDF 合并 · 拆分 · 瘦身与水印")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.textPrimary)

            Button {
                showMultiPdfImporter = true
            } label: {
                Label("选择多个 PDF 一键合并", systemImage: "doc.on.doc")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)

            Divider().overlay(StudioTheme.border)

            HStack(spacing: 8) {
                TextField("页码范围，如 1-3,5", text: $splitRangeSpec)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                Button("选择 PDF 拆分") {
                    pendingSingleAction = .split
                    showSinglePdfImporter = true
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
            if !splitRangeSpec.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let parsedPreview = DocScannerAlgorithms.parsePdfPageRange(splitRangeSpec, totalPages: 999)
                Text(parsedPreview.isEmpty ? "页码格式示例：1-3,5（留空提取全部页）" : "将提取 \(parsedPreview.count) 页（第 \(parsedPreview.prefix(8).map { String($0 + 1) }.joined(separator: ",")) 页\(parsedPreview.count > 8 ? "…" : "")）")
                    .font(.caption2)
                    .foregroundStyle(parsedPreview.isEmpty ? StudioTheme.danger : StudioTheme.textMuted)
            }

            Divider().overlay(StudioTheme.border)

            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("压缩画质：\(Int(compressQuality))%")
                        .font(.caption)
                        .foregroundStyle(StudioTheme.textMuted)
                    Spacer()
                    Text(compressQuality < 55 ? "极致瘦身" : (compressQuality < 78 ? "均衡清晰" : "高清保真"))
                        .font(.caption2.bold())
                        .foregroundStyle(StudioTheme.brandText)
                }
                Slider(value: $compressQuality, in: 30...95, step: 1)

                HStack(spacing: 8) {
                    TextField("可选 PDF 水印文字（留空仅压缩）", text: $pdfWatermarkText)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption)
                    Button("压缩/加水印") {
                        pendingSingleAction = .compressWatermark
                        showSinglePdfImporter = true
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var textAndImageConvertCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("多图与纯文本格式转换")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.textPrimary)

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                converterTile("多图转 PDF", "最多 25 张合成 A4", "doc.richtext") {
                    pendingMultiImageFormat = .pdf
                    showMultiImagePicker = true
                }
                converterTile("多图转 Word (.docx)", "图文识别一键成稿", "doc.badge.plus") {
                    pendingMultiImageFormat = .docx
                    showMultiImagePicker = true
                }
                converterTile("多图转 PPT (.pptx)", "多图一键排成幻灯片", "rectangle.stack") {
                    pendingMultiImageFormat = .pptx
                    showMultiImagePicker = true
                }
            }

            Button {
                showTextToDocSheet = true
            } label: {
                Label("纯文本 / Markdown 转 Word (.docx) 或 PDF", systemImage: "square.and.pencil")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var renderedPagesPreviewCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("已渲染 PDF 页面预览（\(renderedPdfThumbs.count) 页）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.success)
                Spacer()
                Button("清除预览") { renderedPdfThumbs = [] }
                    .font(.caption2)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(Array(renderedPdfThumbs.enumerated()), id: \.offset) { idx, img in
                        VStack(spacing: 3) {
                            Image(uiImage: img)
                                .resizable()
                                .scaledToFill()
                                .frame(width: 72, height: 96)
                                .clipped()
                                .clipShape(RoundedRectangle(cornerRadius: 8))
                            Text("第 \(idx + 1) 页")
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.textMuted)
                        }
                    }
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var recentConvertedFilesCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("最近转换成品（\(convertedFiles.count)）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                Spacer()
                if !convertedFiles.isEmpty {
                    Text("支持系统分享与网盘上传")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
            }

            if convertedFiles.isEmpty {
                Text("转换完成的 PDF、Word、Excel 与 Markdown 文件将自动记录在此处。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
                    .padding(.vertical, 6)
            } else {
                ForEach(convertedFiles.prefix(12)) { rec in
                    ConvertedFileRowView(
                        record: rec,
                        onShare: {
                            let url = URL(fileURLWithPath: rec.filePath)
                            if FileManager.default.fileExists(atPath: url.path) {
                                onShareURL(url)
                            } else {
                                onNotify("本地文件已不存在")
                            }
                        },
                        onUpload: {
                            let url = URL(fileURLWithPath: rec.filePath)
                            if let data = try? Data(contentsOf: url) {
                                onRequestCloudUpload(
                                    CloudUploadDraft(
                                        data: data,
                                        fileName: url.lastPathComponent,
                                        mimeType: docHubMimeType(forExt: rec.format)
                                    )
                                )
                            } else {
                                onNotify("读取本地文件失败")
                            }
                        },
                        onDelete: {
                            deleteConvertedRecord(rec)
                        }
                    )
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func converterTile(_ title: String, _ sub: String, _ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Image(systemName: icon)
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.brandText)
                    Text(title)
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                        .lineLimit(1)
                }
                Text(sub)
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
                    .lineLimit(1)
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(StudioTheme.elevated)
            .clipShape(RoundedRectangle(cornerRadius: 10))
        }
    }

    // MARK: - Converter Execution

    private func handleSinglePdfSelection(_ url: URL) {
        guard let localURL = copySecurityScopedFileToTemp(url) else {
            onNotify("无法读取所选 PDF 文件")
            return
        }
        let stem = docHubSafeFileStem(url.deletingPathExtension().lastPathComponent, fallback: "PinShot_PDF_\(docHubTimestampTag())")
        let action = pendingSingleAction

        switch action {
        case .toImages:
            busyMessage = "正在将 PDF 渲染为高清图片并保存相册…"
            Task {
                let imgs = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.renderPdfPages(url: localURL, maxPages: 30, maxEdge: 1600)
                }.value
                var saved = 0
                for img in imgs {
                    if case .success = await StudioImageEngine.saveImageToPhotos(img) {
                        saved += 1
                    }
                }
                renderedPdfThumbs = imgs
                busyMessage = ""
                onNotify(imgs.isEmpty ? "未能从 PDF 提取有效页面" : "已渲染 \(imgs.count) 页高清图，保存 \(saved) 张到系统相册")
            }

        case .toDocx:
            let embed = embedOriginalImagesInDocx
            busyMessage = "正在离线解析 PDF 并转换为 Word (.docx)…"
            Task {
                let res = await DocScannerNativeEngine.convertPdfToDocx(url: localURL, title: stem, embedOriginalImages: embed)
                busyMessage = ""
                switch res {
                case .success(let pair):
                    let fname = "\(stem).docx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: pair.0, fileName: fname, format: "docx", sourceTag: "PDF 转 Word")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("PDF 转 Word 成功（识别 \(pair.1.charCount) 字）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("PDF 转 Word 失败：\(err.localizedDescription)")
                }
            }

        case .toXlsx:
            busyMessage = "正在从 PDF 提取表格并生成 Excel (.xlsx)…"
            Task {
                let res = await DocScannerNativeEngine.convertPdfToXlsx(url: localURL, sheetName: "识别表格")
                busyMessage = ""
                switch res {
                case .success(let pair):
                    let fname = "\(stem).xlsx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: pair.0, fileName: fname, format: "xlsx", sourceTag: "PDF 转 Excel")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("PDF 转 Excel 成功（\(pair.1.rows.count) 行 × \(pair.1.columnCount) 列）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("PDF 转 Excel 失败：\(err.localizedDescription)")
                }
            }

        case .toPptx:
            let mode = pptxLayoutMode
            busyMessage = mode == .imageOnly
                ? "正在将 PDF 逐页生成高清 PPT (.pptx)…"
                : "正在离线解析 PDF 并生成可编辑 PPT（\(mode.label)）…"
            Task {
                let res = await DocScannerNativeEngine.convertPdfToEditablePptx(
                    url: localURL,
                    title: stem,
                    layoutMode: mode,
                    quality: 86
                )
                busyMessage = ""
                switch res {
                case .success(let triple):
                    let fname = "\(stem).pptx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: triple.0, fileName: fname, format: "pptx", sourceTag: "PDF 转 PPT")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    let boxNote = triple.2 > 0 ? "，含 \(triple.2) 个可编辑文本框" : ""
                    onNotify("PDF 转 PPT 成功（共 \(triple.1) 页\(boxNote)）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("PDF 转 PPT 失败：\(err.localizedDescription)")
                }
            }

        case .encryptPdf:
            let pwd = pdfPasswordInput.trimmingCharacters(in: .whitespacesAndNewlines)
            busyMessage = "正在对 PDF 施加打开密码保护…"
            Task {
                let res = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.encryptPdfWithPassword(url: localURL, password: pwd)
                }.value
                busyMessage = ""
                switch res {
                case .success(let data):
                    let fname = "\(stem)_加密_\(docHubTimestampTag()).pdf"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "PDF 加密保护")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("PDF 加密保护完成：\(fname)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("PDF 加密保护失败：\(err.localizedDescription)")
                }
            }

        case .unlockPdf:
            let pwd = pdfPasswordInput.trimmingCharacters(in: .whitespacesAndNewlines)
            busyMessage = "正在验证密码并导出无密码版本…"
            Task {
                let res = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.unlockPdfWithPassword(url: localURL, password: pwd)
                }.value
                busyMessage = ""
                switch res {
                case .success(let data):
                    let fname = "\(stem)_已解锁_\(docHubTimestampTag()).pdf"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "PDF 密码解锁")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("PDF 解锁成功：\(fname)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("PDF 解锁失败：\(err.localizedDescription)")
                }
            }

        case .toTextMd:
            busyMessage = "正在提取 PDF 全文并导出 Markdown…"
            Task {
                let imgs = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.renderPdfPages(url: localURL, maxPages: 30, maxEdge: 1600)
                }.value
                guard !imgs.isEmpty else {
                    busyMessage = ""
                    onNotify("未能读取 PDF 页面")
                    return
                }
                let ocr = await DocScannerNativeEngine.batchRecognizeOcr(images: imgs, pageBreak: true)
                busyMessage = ""
                switch ocr {
                case .success(let parsed):
                    var md = "# \(stem)\n\n\(parsed.formattedText)"
                    if let tbl = parsed.table {
                        md += "\n\n" + DocScannerAlgorithms.tableToMarkdown(tbl)
                    }
                    let fname = "\(stem).md"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: Data(md.utf8), fileName: fname, format: "md", sourceTag: "PDF 转 MD")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    UIPasteboard.general.string = parsed.formattedText
                    onNotify("已提取 \(parsed.charCount) 字并保存为 \(fname)（纯文本已复制）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("提取失败：\(err.localizedDescription)")
                }
            }

        case .split:
            let spec = splitRangeSpec.trimmingCharacters(in: .whitespacesAndNewlines)
            busyMessage = "正在按页码范围「\(spec.isEmpty ? "全部" : spec)」拆分 PDF…"
            Task {
                let res = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.splitPdf(url: localURL, rangeSpec: spec)
                }.value
                busyMessage = ""
                switch res {
                case .success(let data):
                    let fname = "\(stem)_split_\(docHubTimestampTag()).pdf"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "PDF 拆分")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("PDF 拆分完成：\(fname)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("PDF 拆分失败：\(err.localizedDescription)")
                }
            }

        case .compressWatermark:
            let q = Int(compressQuality)
            let wm = pdfWatermarkText
            busyMessage = "正在压缩 PDF 并写入水印…"
            Task {
                let res = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.compressOrWatermarkPdf(url: localURL, quality: q, maxEdge: 1280, watermarkText: wm)
                }.value
                busyMessage = ""
                switch res {
                case .success(let data):
                    let fname = "\(stem)_opt_\(docHubTimestampTag()).pdf"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "PDF 压缩水印")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("PDF 处理完成（\(docHubFormatBytes(rec.sizeBytes))）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("PDF 处理失败：\(err.localizedDescription)")
                }
            }

        case .visualPageEditor:
            visualEditSession = VisualPdfEditSessionTarget(url: localURL, stem: stem)

        case .straddleSealAndForm:
            contractSealFormSession = VisualPdfEditSessionTarget(url: localURL, stem: stem)

        case .fullDocumentTranslation:
            fullDocTranslateSession = VisualPdfEditSessionTarget(url: localURL, stem: stem)

        case .highFidelityDocx, .highFidelityXlsx, .highFidelityPptx:
            let fmt: String
            let label: String
            switch action {
            case .highFidelityXlsx: fmt = "xlsx"; label = "Excel"
            case .highFidelityPptx: fmt = "pptx"; label = "PPT"
            default: fmt = "docx"; label = "Word"
            }
            busyMessage = "正在提取 PDF 原生样式字流、超链接与矢量线框表生成 \(label)…"
            Task {
                let res = await DocUltimateNativeEngine.convertNativePdfHighFidelity(
                    url: localURL,
                    title: stem,
                    targetFormat: fmt
                )
                busyMessage = ""
                switch res {
                case .success(let out):
                    let fname = "\(stem)_高保真.\(fmt)"
                    let rec = DocScannerNativeEngine.saveExportedFile(
                        studio: studio,
                        data: out.data,
                        fileName: fname,
                        format: fmt,
                        sourceTag: "高保真转 \(label)"
                    )
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("高保真转 \(label) 完成：\(out.summary)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("高保真转 \(label) 失败：\(err.localizedDescription)")
                }
            }
        }
    }

    private func handleOfficeToPdfSelection(_ url: URL) {
        guard let localURL = copySecurityScopedFileToTemp(url) else {
            onNotify("无法读取所选办公文档")
            return
        }
        let stem = docHubSafeFileStem(url.deletingPathExtension().lastPathComponent, fallback: "Office_\(docHubTimestampTag())")
        let origExt = url.pathExtension.uppercased()
        let lowerExt = url.pathExtension.lowercased()
        let isLegacyOrRich = ["doc", "wps", "xls", "et", "ppt", "dps", "rtf", "epub", "html", "htm"].contains(lowerExt)
        busyMessage = "正在离线解析 \(origExt) 并排版生成高清多页 PDF…"
        Task {
            if isLegacyOrRich {
                let res = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.convertLegacyOrRichDocumentToPdf(url: localURL)
                }.value
                switch res {
                case .success(let pdfBytes):
                    let fname = "\(stem).pdf"
                    let rec = DocScannerNativeEngine.saveExportedFile(
                        studio: studio,
                        data: pdfBytes,
                        fileName: fname,
                        format: "pdf",
                        sourceTag: "\(origExt) 转 PDF"
                    )
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    busyMessage = ""
                    onNotify("\(origExt) 转换 PDF 完成（\(docHubFormatBytes(rec.sizeBytes))）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    busyMessage = ""
                    onNotify("\(origExt) 转 PDF 失败：\(err.localizedDescription)")
                }
                return
            }
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.convertOfficeFileToPdf(url: localURL, titleOverride: stem)
            }.value
            switch res {
            case .success(let pair):
                let fname = "\(stem).pdf"
                let rec = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: pair.0,
                    fileName: fname,
                    format: "pdf",
                    sourceTag: "\(origExt) 转 PDF"
                )
                let savedURL = URL(fileURLWithPath: rec.filePath)
                let thumbs = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.renderPdfPages(url: savedURL, maxPages: 12, maxEdge: 1000)
                }.value
                renderedPdfThumbs = thumbs
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                busyMessage = ""
                onNotify("\(origExt) 转高清 PDF 完成：共 \(pair.1) 页（\(docHubFormatBytes(rec.sizeBytes))）")
                onShareURL(savedURL)
            case .failure(let err):
                busyMessage = ""
                onNotify("办公文档转 PDF 失败：\(err.localizedDescription)")
            }
        }
    }

    private func handleMultiPdfMerge(_ urls: [URL]) {
        let localURLs: [URL] = urls.compactMap { u -> URL? in
            copySecurityScopedFileToTemp(u)
        }
        guard localURLs.count >= 2 else {
            onNotify("请至少选择 2 个 PDF 文件进行合并")
            return
        }
        busyMessage = "正在合并 \(localURLs.count) 个 PDF 文档…"
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.mergePdfs(urls: localURLs)
            }.value
            busyMessage = ""
            switch res {
            case .success(let data):
                let fname = "PinShot_Merged_\(docHubTimestampTag()).pdf"
                let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "PDF 合并")
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                onNotify("已合并 \(localURLs.count) 份 PDF（\(docHubFormatBytes(rec.sizeBytes))）")
                onShareURL(URL(fileURLWithPath: rec.filePath))
            case .failure(let err):
                onNotify("PDF 合并失败：\(err.localizedDescription)")
            }
        }
    }

    private func handleMultiImageConversion(_ items: [PhotosPickerItem]) {
        let target = pendingMultiImageFormat
        busyMessage = "正在加载并转换 \(items.count) 张图片…"
        Task {
            var loaded: [UIImage] = []
            for it in items {
                if let d = try? await it.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                    loaded.append(StudioImageEngine.normalizeOrientation(img, maxDimension: 1800))
                }
            }
            guard !loaded.isEmpty else {
                busyMessage = ""
                onNotify("未能读取所选图片")
                return
            }
            if target == .pdf {
                let res = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.exportPagesToPdf(pages: loaded, mode: .a4Portrait, quality: 86, watermarkText: "")
                }.value
                busyMessage = ""
                switch res {
                case .success(let data):
                    let fname = "PinShot_Images_\(docHubTimestampTag()).pdf"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "多图转 PDF")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("多图转 PDF 成功（共 \(loaded.count) 页）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("多图转 PDF 失败：\(err.localizedDescription)")
                }
            } else if target == .pptx {
                let stem = "PinShot_Slides_\(docHubTimestampTag())"
                let mode = pptxLayoutMode
                let res = await DocScannerNativeEngine.exportPagesToEditablePptx(
                    title: stem,
                    pages: loaded,
                    layoutMode: mode,
                    quality: 86
                )
                busyMessage = ""
                switch res {
                case .success(let pair):
                    let fname = "\(stem).pptx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: pair.0, fileName: fname, format: "pptx", sourceTag: "多图转 PPT")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    let boxNote = pair.1 > 0 ? "，含 \(pair.1) 个可编辑文本框" : ""
                    onNotify("多图转 PPT 成功（共 \(loaded.count) 页\(boxNote)）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("多图转 PPT 失败：\(err.localizedDescription)")
                }
            } else {
                let includeImgs = embedOriginalImagesInDocx
                let res = await DocScannerNativeEngine.exportPagesToDocx(
                    title: "多图汇总文档",
                    pages: loaded,
                    includeImages: includeImgs
                )
                busyMessage = ""
                switch res {
                case .success(let triple):
                    let fname = "PinShot_Images_\(docHubTimestampTag()).docx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: triple.0, fileName: fname, format: "docx", sourceTag: "多图转 Word")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    let tblNote = triple.2 > 0 ? "，含 \(triple.2) 张原生表格" : ""
                    onNotify("多图转 Word 成功（共 \(loaded.count) 页\(tblNote)）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("多图转 Word 失败：\(err.localizedDescription)")
                }
            }
        }
    }

    private func convertPlainTextToPdf(title: String, text: String) {
        let stem = docHubSafeFileStem(title, fallback: "PinShot_Text_\(docHubTimestampTag())")
        busyMessage = "正在排版生成 PDF…"
        Task {
            let data = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.convertTextToPdf(title: stem, text: text)
            }.value
            busyMessage = ""
            let fname = "\(stem).pdf"
            let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "文本转 PDF")
            convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
            onNotify("文本已导出为 PDF：\(fname)")
            onShareURL(URL(fileURLWithPath: rec.filePath))
        }
    }

    private func convertPlainTextToDocx(title: String, text: String) {
        let stem = docHubSafeFileStem(title, fallback: "PinShot_Text_\(docHubTimestampTag())")
        busyMessage = "正在封装 Word (.docx)…"
        Task {
            let data = await Task.detached(priority: .userInitiated) {
                let paras = text.components(separatedBy: .newlines).filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
                return OfficeOpenXmlExporter.buildDocx(title: stem, paragraphs: paras, tables: [], embeddedPageJpegs: [])
            }.value
            busyMessage = ""
            let fname = "\(stem).docx"
            let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "docx", sourceTag: "文本转 Word")
            convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
            onNotify("文本已导出为 Word：\(fname)")
            onShareURL(URL(fileURLWithPath: rec.filePath))
        }
    }

    private func handleDocUltimateV18Action(_ act: String) {
        if act.hasPrefix("unlock_pdf:") {
            pendingV18UnlockPassword = String(act.dropFirst("unlock_pdf:".count))
            showV18UnlockPdfImporter = true
        } else if act.hasPrefix("xref_acroform_probe:") {
            let xrefPdf = DocUltimateV18Core.buildSyntheticXRefStreamPdfV18(sampleText: "XRef Probe")
            if case .success(let updated) = DocUltimateV18Core.appendLosslessAcroFormUpdateV18(
                originalPdf: xrefPdf,
                fields: [IncrementalAcroFieldSpecV17(fieldName: "status", value: "Verified")]
            ) {
                onNotify("压缩 XRef 流无损增量 AcroForm 填表校验通过（\(updated.count) B）")
            }
        } else if act == "legacy_to_pdf" {
            showOfficeToPdfImporter = true
        } else if act.hasPrefix("pdf_to_rich:") {
            let rawFmt = String(act.dropFirst("pdf_to_rich:".count))
            pendingV18RichTarget = RichDocTargetFormatV18(rawValue: rawFmt) ?? .epub
            showV18PdfToRichImporter = true
        } else if act.hasPrefix("seal_sign_verify:") {
            let parts = String(act.dropFirst("seal_sign_verify:".count)).components(separatedBy: "|")
            let alg = PdfSignAlgorithmV18(rawValue: parts.first ?? "") ?? .sm2Sm3
            let cn = parts.count > 1 && !parts[1].isEmpty ? parts[1] : "瞬贴电子章"
            let basePdf = DocUltimateV18Core.buildVectorTextPdfV18(title: cn, pages: [["PinShot Seal Verification"]])
            let identity = DocUltimateV18Core.createSealSignerIdentityV18(algorithm: alg, commonName: cn)
            if case .success(let signed) = DocUltimateV18Core.signPdfSealV18(originalPdf: basePdf, signer: identity) {
                let ver = DocUltimateV18Core.verifyPdfSealV18(signed)
                onNotify(ver.summary)
            }
        } else if act == "p12_pbes1_probe" {
            let salt = Data([1, 2, 3, 4, 5, 6, 7, 8])
            let enc = DocUltimateV18Core.encryptLegacyP12PayloadV18(plaintext: Data("P12-OK".utf8), password: "test", salt: salt, iterations: 64, cipher: .pbeSha13DesCbc)
            if case .success = DocUltimateV18Core.decryptLegacyP12PayloadV18(ciphertext: enc.ciphertext, password: "test", salt: salt, iterations: 64, cipher: .pbeSha13DesCbc, explicitIv: enc.iv) {
                onNotify("传统 .p12 PBES1（3DES-CBC / 40位·128位 RC2-CBC）解密通道校验通过")
            }
        }
    }

    private func handleV18ModernPdfUnlock(_ url: URL) {
        guard let localURL = copySecurityScopedFileToTemp(url) else {
            onNotify("无法读取加密 PDF 文件")
            return
        }
        let pwd = pendingV18UnlockPassword
        let stem = docHubSafeFileStem(url.deletingPathExtension().lastPathComponent, fallback: "Unlocked_\(docHubTimestampTag())")
        busyMessage = "正在执行 PDF 1.6/1.7/2.0 密码解锁…"
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.unlockModernPdfFile(url: localURL, password: pwd)
            }.value
            busyMessage = ""
            switch res {
            case .success(let unlocked):
                let fname = "\(stem)_unlocked.pdf"
                let rec = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: unlocked.decryptedPdfData,
                    fileName: fname,
                    format: "pdf",
                    sourceTag: "PDF 现代解锁"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                onNotify("解锁成功（\(unlocked.encryptionInfo.cipher.rawValue)，已解密 \(unlocked.decryptedObjectCount) 个对象）")
                onShareURL(URL(fileURLWithPath: rec.filePath))
            case .failure(let err):
                onNotify("解锁失败：\(err.localizedDescription)")
            }
        }
    }

    private func handleV18PdfToRichDoc(_ url: URL) {
        guard let localURL = copySecurityScopedFileToTemp(url) else {
            onNotify("无法读取 PDF 文件")
            return
        }
        let target = pendingV18RichTarget
        let stem = docHubSafeFileStem(url.deletingPathExtension().lastPathComponent, fallback: "Export_\(docHubTimestampTag())")
        busyMessage = "正在将 PDF 转换为 \(target.label)…"
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.convertPdfFileToRichDoc(url: localURL, target: target)
            }.value
            busyMessage = ""
            switch res {
            case .success(let data):
                let fname = "\(stem).\(target.rawValue)"
                let rec = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: data,
                    fileName: fname,
                    format: target.rawValue,
                    sourceTag: "PDF 转 \(target.rawValue.uppercased())"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                onNotify("已导出 \(fname)（\(docHubFormatBytes(rec.sizeBytes))）")
                onShareURL(URL(fileURLWithPath: rec.filePath))
            case .failure(let err):
                onNotify("导出失败：\(err.localizedDescription)")
            }
        }
    }

    private func deleteConvertedRecord(_ rec: ConvertedFileRecord) {
        try? FileManager.default.removeItem(atPath: rec.filePath)
        convertedFiles.removeAll { $0.id == rec.id }
        DocScannerNativeEngine.saveConvertedFiles(convertedFiles)
        onNotify("已移除成品记录")
    }
}

// MARK: - Tab 3: Cloud Drive Documents & Local Document Vault

private struct CloudDocsTabView: View {
    @EnvironmentObject private var studio: StudioStore

    let sources: [MediaSourceConfig]
    @Binding var docLocalSources: [MediaSourceConfig]
    @Binding var scannedDocs: [ScannedDocumentRecord]
    @Binding var convertedFiles: [ConvertedFileRecord]
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void
    let onRequestCloudUpload: (CloudUploadDraft) -> Void
    let onOpenCloudConfig: () -> Void
    let onSendImageToOcr: (UIImage) -> Void

    @State private var selectedSourceId: String = ""
    @State private var currentRemoteDir: String = "/"
    @State private var folderIdByPath: [String: String] = ["/": "root"]
    @State private var remoteItems: [CloudDriveDocItem] = []
    @State private var selectedFilter: CloudDocFilter = .all
    @State private var searchQuery: String = ""
    @State private var busyMessage: String = ""
    @State private var showUploadLocalPickerSheet: Bool = false
    @State private var quickPresetSheetTarget: MediaSourcePreset?
    @State private var oauthReauthSourceTarget: MediaSourceConfig? = nil
    @State private var showSmbFilesImporter: Bool = false
    @State private var smbDirectEndpointInput: String = ""
    @State private var smbDirectUsernameInput: String = ""
    @State private var smbDirectPasswordInput: String = ""
    @State private var lastVaultSyncSummary: String = ""

    private var selectedSource: MediaSourceConfig? {
        if let found = sources.first(where: { $0.id == selectedSourceId }) {
            return found
        }
        return sources.first(where: { $0.kind.supportsDocCloudBrowse }) ?? sources.first
    }

    private var filteredRemoteItems: [CloudDriveDocItem] {
        DocScannerAlgorithms.filterCloudDocs(remoteItems, filter: selectedFilter, query: searchQuery)
    }

    private var docQuickPresets: [MediaSourcePreset] {
        MediaSourceScraper.presets.filter { $0.supportsDocHub && $0.kind != .localFiles }
    }

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                OfficialOneIdVaultCardView(
                    convertedFiles: convertedFiles,
                    onShareURL: onShareURL,
                    onNotify: onNotify
                )

                cloudSourceHeaderCard

                if !busyMessage.isEmpty {
                    busyStatusBar(busyMessage)
                }

                if let src = selectedSource {
                    if src.kind == .smb {
                        smbFilesQuickCard(source: src)
                    }
                    docVaultBidirectionalSyncCard(source: src)
                    cloudBrowserCard
                }

                localScannedVaultCard
                localConvertedVaultCard
            }
            .padding(12)
        }
        .onAppear {
            if selectedSourceId.isEmpty, let def = selectedSource {
                selectedSourceId = def.id
                currentRemoteDir = DocScannerAlgorithms.normalizeRemoteDir(def.rootPath)
                folderIdByPath = ["/": "root"]
                syncSmbDirectInputs(from: def)
                if def.kind.supportsDocCloudBrowse {
                    refreshCloudDirectory()
                }
            }
        }
        .sheet(isPresented: $showUploadLocalPickerSheet) {
            LocalFilePickForCloudSheet(
                convertedFiles: convertedFiles,
                targetDir: currentRemoteDir,
                onPickData: { data, fileName, mime in
                    showUploadLocalPickerSheet = false
                    uploadToCurrentDir(data: data, fileName: fileName, mimeType: mime)
                },
                onCancel: { showUploadLocalPickerSheet = false }
            )
        }
        .sheet(item: $quickPresetSheetTarget) { preset in
            QuickCloudSourceSheet(
                initialPreset: preset,
                onSave: { newSource in
                    quickPresetSheetTarget = nil
                    docLocalSources.removeAll { $0.id == newSource.id }
                    docLocalSources.insert(newSource, at: 0)
                    DocScannerNativeEngine.saveDocCloudSources(docLocalSources)
                    selectedSourceId = newSource.id
                    currentRemoteDir = DocScannerAlgorithms.normalizeRemoteDir(newSource.rootPath)
                    folderIdByPath = ["/": "root"]
                    onNotify("已保存网盘源「\(newSource.name)」，令牌已本地加密存储")
                    if newSource.kind.supportsDocCloudBrowse {
                        refreshCloudDirectory(sourceOverride: newSource)
                    }
                },
                onCancel: { quickPresetSheetTarget = nil }
            )
        }
        .sheet(item: $oauthReauthSourceTarget) { existingSrc in
            if let preset = MediaSourceScraper.preset(for: existingSrc.kind) {
                QuickCloudSourceSheet(
                    initialPreset: preset,
                    existingSource: existingSrc,
                    onSave: { updatedSrc in
                        oauthReauthSourceTarget = nil
                        docLocalSources.removeAll { $0.id == updatedSrc.id }
                        docLocalSources.insert(updatedSrc, at: 0)
                        DocScannerNativeEngine.saveDocCloudSources(docLocalSources)
                        selectedSourceId = updatedSrc.id
                        onNotify("已完成「\(updatedSrc.name)」授权更新")
                        refreshCloudDirectory(sourceOverride: updatedSrc)
                    },
                    onCancel: { oauthReauthSourceTarget = nil }
                )
            }
        }
        .fileImporter(
            isPresented: $showSmbFilesImporter,
            allowedContentTypes: [.pdf, .image, .data, .item],
            allowsMultipleSelection: false
        ) { result in
            if case .success(let urls) = result, let url = urls.first {
                handleImportedSmbFile(url)
            }
        }
    }

    private var cloudSourceHeaderCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("网盘 / NAS 文档库")
                        .font(.subheadline.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                    Text("直连阿里云盘、百度网盘、OneDrive、WebDAV 与 NAS，在线浏览、互转并直传扫描件")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                Button("影音云盘管理") {
                    onOpenCloudConfig()
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }

            VStack(alignment: .leading, spacing: 6) {
                Text("快捷接入主流网盘预设")
                    .font(.caption2.bold())
                    .foregroundStyle(StudioTheme.brandText)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(docQuickPresets) { preset in
                            Button {
                                quickPresetSheetTarget = preset
                            } label: {
                                Label(preset.kind.shortLabel, systemImage: iconForSourceKind(preset.kind))
                                    .font(.caption2.bold())
                                    .foregroundStyle(StudioTheme.textPrimary)
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 6)
                                    .background(StudioTheme.elevated)
                                    .overlay(
                                        Capsule().stroke(StudioTheme.brandText.opacity(0.35), lineWidth: 1)
                                    )
                                    .clipShape(Capsule())
                            }
                        }
                    }
                }
            }

            if sources.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    Text("尚未接入第三方云盘或 NAS。点击上方「阿里云盘 / 百度网盘 / OneDrive / WebDAV」快捷预设即可一键配置，令牌与密码仅保存在系统安全加密存储中。")
                        .font(.caption)
                        .foregroundStyle(StudioTheme.textMuted)
                    HStack(spacing: 8) {
                        Button("立即接入阿里云盘") {
                            if let p = MediaSourceScraper.preset(for: .aliyunDrive) {
                                quickPresetSheetTarget = p
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)

                        Button("接入百度网盘") {
                            if let p = MediaSourceScraper.preset(for: .baiduNetdisk) {
                                quickPresetSheetTarget = p
                            }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                    }
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(StudioTheme.elevated)
                .clipShape(RoundedRectangle(cornerRadius: 10))
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(sources) { src in
                            let isSel = selectedSource?.id == src.id
                            Button {
                                selectedSourceId = src.id
                                currentRemoteDir = DocScannerAlgorithms.normalizeRemoteDir(src.rootPath)
                                folderIdByPath = ["/": "root"]
                                remoteItems = []
                                syncSmbDirectInputs(from: src)
                                if src.kind.supportsDocCloudBrowse {
                                    refreshCloudDirectory(sourceOverride: src)
                                }
                            } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(src.name)
                                        .font(.caption.bold())
                                        .foregroundStyle(isSel ? .white : StudioTheme.textPrimary)
                                    Text(src.kind.shortLabel)
                                        .font(.system(size: 9))
                                        .foregroundStyle(isSel ? Color.white.opacity(0.85) : StudioTheme.textMuted)
                                        .lineLimit(1)
                                }
                                .padding(.horizontal, 10)
                                .padding(.vertical, 6)
                                .background(isSel ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                .clipShape(RoundedRectangle(cornerRadius: 10))
                            }
                        }
                    }
                }

                if let active = selectedSource {
                    HStack(spacing: 8) {
                        if let preset = MediaSourceScraper.preset(for: active.kind) {
                            Text(preset.hint)
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.textMuted)
                                .lineLimit(2)
                        }
                        Spacer()
                        if CloudOAuthProvider.from(sourceKind: active.kind) != nil {
                            Button {
                                oauthReauthSourceTarget = active
                            } label: {
                                Label("网页授权", systemImage: "person.badge.key.fill")
                                    .font(.caption2.bold())
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)
                        }
                        if docLocalSources.contains(where: { $0.id == active.id }) {
                            Button(role: .destructive) {
                                DocScannerNativeEngine.deleteDocCloudSource(id: active.id)
                                docLocalSources.removeAll { $0.id == active.id }
                                selectedSourceId = ""
                                remoteItems = []
                                onNotify("已移除网盘源「\(active.name)」")
                            } label: {
                                Image(systemName: "trash")
                                    .font(.caption2)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)
                            .accessibilityLabel("移除当前网盘源")
                        }
                    }
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func syncSmbDirectInputs(from src: MediaSourceConfig) {
        guard src.kind == .smb else { return }
        smbDirectEndpointInput = src.endpoint
        smbDirectUsernameInput = src.username
        smbDirectPasswordInput = src.secret
    }

    private func connectAndRefreshDirectSmb2(baseSource: MediaSourceConfig) {
        let rawEp = smbDirectEndpointInput.trimmingCharacters(in: .whitespacesAndNewlines)
        let candidateEp = rawEp.isEmpty ? baseSource.endpoint : rawEp
        switch Smb2WireCodecV18.parseSmbEndpoint(
            endpoint: candidateEp,
            usernameHint: smbDirectUsernameInput,
            rootPathHint: baseSource.rootPath
        ) {
        case .failure(let err):
            onNotify(err.localizedDescription)
        case .success(let spec):
            let normalizedEp = spec.port == 445
                ? "smb://\(spec.host)/\(spec.share)/"
                : "smb://\(spec.host):\(spec.port)/\(spec.share)/"
            var updated = baseSource
            updated.endpoint = normalizedEp
            updated.username = smbDirectUsernameInput.trimmingCharacters(in: .whitespacesAndNewlines)
            if !smbDirectPasswordInput.isEmpty {
                updated.secret = smbDirectPasswordInput
            }
            docLocalSources.removeAll { $0.id == updated.id }
            docLocalSources.insert(updated, at: 0)
            DocScannerNativeEngine.saveDocCloudSources(docLocalSources)
            selectedSourceId = updated.id
            refreshCloudDirectory(sourceOverride: updated)
        }
    }

    private func smbFilesQuickCard(source: MediaSourceConfig) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: "network")
                    .foregroundStyle(StudioTheme.brandText)
                VStack(alignment: .leading, spacing: 2) {
                    Text("SMB2 局域网直连 (TCP 445)：\(source.name)")
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                    Text(source.endpoint.isEmpty ? "smb://192.168.1.10/Documents" : source.endpoint)
                        .font(.caption2.monospaced())
                        .foregroundStyle(StudioTheme.textMuted)
                        .lineLimit(1)
                }
            }

            VStack(spacing: 6) {
                TextField("主机与共享名（如 smb://192.168.1.10/Documents 或 \\\\NAS\\Share）", text: $smbDirectEndpointInput)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                    .autocorrectionDisabled()
                    .textInputAutocapitalization(.never)

                HStack(spacing: 6) {
                    TextField("用户名（支持 DOMAIN\\user，访客可留空）", text: $smbDirectUsernameInput)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)

                    SecureField("访问密码", text: $smbDirectPasswordInput)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                }
            }

            Text("填写主机/共享目录与账号密码即可通过 TCP 445 协议直接浏览目录、拉取局域网文档转换或回传成品；同时保留系统「文件」本地挂载目录作为可选备用通道。")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)

            HStack(spacing: 8) {
                Button {
                    connectAndRefreshDirectSmb2(baseSource: source)
                } label: {
                    Label("TCP 445 直连拉取目录", systemImage: "bolt.horizontal.circle.fill")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)

                Button {
                    showSmbFilesImporter = true
                } label: {
                    Label("系统「文件」挂载导入", systemImage: "folder.badge.gearshape")
                        .font(.caption)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .onAppear {
            if smbDirectEndpointInput.isEmpty {
                syncSmbDirectInputs(from: source)
            }
        }
    }

    private func docVaultBidirectionalSyncCard(source: MediaSourceConfig) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("双向云同步目录：/PinShot-DocVault/")
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.brandText)
                    Text(lastVaultSyncSummary.isEmpty ? "自动比对本机与「\(source.name)」文档修改时间，增量上传新成品并拉取云端新文档" : lastVaultSyncSummary)
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                if DocScannerNativeEngine.loadOAuthTokenBundle(sourceId: source.id) != nil {
                    Text("自动续期已启用")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(StudioTheme.success)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(StudioTheme.success.opacity(0.16))
                        .clipShape(Capsule())
                }
            }

            Button {
                runBidirectionalVaultSync(source: source)
            } label: {
                Label("一键双向同步 /PinShot-DocVault/", systemImage: "arrow.triangle.2.circlepath.icloud")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.small)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func runBidirectionalVaultSync(source: MediaSourceConfig) {
        busyMessage = "正在与「\(source.name)」双向同步 /PinShot-DocVault/ 文档库…"
        Task {
            let res = await DocScannerNativeEngine.syncDocVaultBidirectional(studio: studio, source: source)
            busyMessage = ""
            switch res {
            case .success(let rep):
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                let msg = "同步完成：上传 \(rep.uploadedCount) 份 · 下载 \(rep.downloadedCount) 份 · 已最新 \(rep.upToDateCount) 份"
                lastVaultSyncSummary = msg
                onNotify(msg)
                if DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir) == rep.vaultRemoteDir {
                    refreshCloudDirectory(sourceOverride: source)
                }
            case .failure(let err):
                onNotify("双向同步失败：\(err.localizedDescription)")
            }
        }
    }

    private func iconForSourceKind(_ kind: MediaSourceKind) -> String {
        switch kind {
        case .aliyunDrive: return "cloud.fill"
        case .baiduNetdisk: return "externaldrive.badge.icloud"
        case .oneDrive: return "icloud.circle.fill"
        case .quarkDrive: return "sparkles"
        case .tianyiCloud: return "cloud.bolt.fill"
        case .drive115: return "tray.full.fill"
        case .googleDrive: return "globe.americas.fill"
        case .dropbox: return "shippingbox.fill"
        case .webDav: return "server.rack"
        case .smb: return "network"
        case .cloudAlist: return "square.stack.3d.up"
        case .localFiles: return "folder"
        case .emby, .jellyfin: return "play.tv"
        }
    }

    private var cloudBrowserCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Button {
                    navigateParentDir()
                } label: {
                    Label("上级", systemImage: "chevron.left")
                }
                .disabled(DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir) == "/")
                .buttonStyle(.bordered)
                .controlSize(.mini)

                Text(DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir))
                    .font(.caption.monospaced())
                    .foregroundStyle(StudioTheme.brandText)
                    .lineLimit(1)
                    .truncationMode(.head)

                Spacer()

                Button {
                    refreshCloudDirectory()
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
                .accessibilityLabel("刷新目录")
            }

            HStack(spacing: 8) {
                TextField("搜索当前目录文档名…", text: $searchQuery)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)

                Button {
                    showUploadLocalPickerSheet = true
                } label: {
                    Label("上传成品", systemImage: "arrow.up.doc")
                        .font(.caption.bold())
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(CloudDocFilter.allCases, id: \.rawValue) { flt in
                        let active = selectedFilter == flt
                        Button(flt.label) {
                            selectedFilter = flt
                        }
                        .font(.caption2.weight(active ? .bold : .medium))
                        .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                        .clipShape(Capsule())
                    }
                }
            }

            if filteredRemoteItems.isEmpty {
                Text(remoteItems.isEmpty ? "当前目录暂无文件，或点击右上角刷新连接网盘。" : "当前筛选条件下暂无匹配文档。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
                    .padding(.vertical, 8)
            } else {
                VStack(spacing: 8) {
                    ForEach(filteredRemoteItems) { item in
                        cloudItemRow(item)
                    }
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func cloudItemRow(_ item: CloudDriveDocItem) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Image(systemName: iconForCloudItem(item))
                    .font(.subheadline)
                    .foregroundStyle(item.isDirectory ? StudioTheme.proText : StudioTheme.brandText)
                    .frame(width: 24)

                VStack(alignment: .leading, spacing: 2) {
                    Text(item.name)
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                        .lineLimit(1)
                    Text(item.isDirectory ? "文件夹" : "\(item.ext.uppercased()) · \(docHubFormatBytes(item.sizeBytes))")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }

                Spacer()

                if item.isDirectory {
                    Button("进入") {
                        let nextDir = DocScannerAlgorithms.normalizeRemoteDir(item.remotePath)
                        if !item.remoteFileId.isEmpty {
                            folderIdByPath[nextDir] = item.remoteFileId
                        }
                        currentRemoteDir = nextDir
                        refreshCloudDirectory()
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                } else {
                    Button("分享") {
                        downloadAndProcessCloudItem(item, action: .share)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }
            }

            if !item.isDirectory {
                let ext = item.ext.lowercased()
                if ext == "pdf" {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            Button("转 Word") {
                                downloadAndProcessCloudItem(item, action: .pdfToDocx)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)

                            Button("转 Excel") {
                                downloadAndProcessCloudItem(item, action: .pdfToXlsx)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)

                            Button("转可编辑 PPT") {
                                downloadAndProcessCloudItem(item, action: .pdfToPptx)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)

                            Button("转图片") {
                                downloadAndProcessCloudItem(item, action: .pdfToImages)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)
                        }
                    }
                } else if ["docx", "xlsx", "pptx"].contains(ext) {
                    HStack(spacing: 6) {
                        Button("离线转高清 PDF") {
                            downloadAndProcessCloudItem(item, action: .officeToPdf)
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                } else if ["jpg", "jpeg", "png", "heic", "webp", "bmp", "tif", "tiff"].contains(ext) {
                    HStack(spacing: 6) {
                        Button("下载并识字提表") {
                            downloadAndProcessCloudItem(item, action: .imageToOcr)
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                }
            }
        }
        .padding(9)
        .background(StudioTheme.elevated)
        .clipShape(RoundedRectangle(cornerRadius: 10))
    }

    private var localScannedVaultCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("本地扫描文档库（\(scannedDocs.count)）")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.textPrimary)

            if scannedDocs.isEmpty {
                Text("在「文档扫描」中点击「保存到本地扫描库」后，可随时再次导出 PDF 或上传网盘。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            } else {
                ForEach(scannedDocs) { doc in
                    HStack(spacing: 8) {
                        Image(systemName: "doc.on.doc.fill")
                            .foregroundStyle(StudioTheme.brandText)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(doc.title)
                                .font(.caption.bold())
                                .foregroundStyle(StudioTheme.textPrimary)
                                .lineLimit(1)
                            Text("\(doc.pages.count) 页 · \(doc.folderName)\(doc.watermarkText.isEmpty ? "" : " · 含水印")")
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.textMuted)
                        }
                        Spacer()
                        Button("导出PDF") {
                            exportVaultDocAsPdf(doc, uploadAfter: false)
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)

                        Button("传网盘") {
                            exportVaultDocAsPdf(doc, uploadAfter: true)
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)

                        Button(role: .destructive) {
                            deleteScannedDoc(doc)
                        } label: {
                            Image(systemName: "trash")
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                    .padding(9)
                    .background(StudioTheme.elevated)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var localConvertedVaultCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("本机转换成品档案（\(convertedFiles.count)）")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.textPrimary)

            if convertedFiles.isEmpty {
                Text("暂无本地转换成品。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            } else {
                ForEach(convertedFiles) { rec in
                    ConvertedFileRowView(
                        record: rec,
                        onShare: {
                            let u = URL(fileURLWithPath: rec.filePath)
                            if FileManager.default.fileExists(atPath: u.path) {
                                onShareURL(u)
                            } else {
                                onNotify("文件已不存在")
                            }
                        },
                        onUpload: {
                            let u = URL(fileURLWithPath: rec.filePath)
                            if let data = try? Data(contentsOf: u) {
                                onRequestCloudUpload(
                                    CloudUploadDraft(
                                        data: data,
                                        fileName: u.lastPathComponent,
                                        mimeType: docHubMimeType(forExt: rec.format)
                                    )
                                )
                            } else {
                                onNotify("无法读取本地文件")
                            }
                        },
                        onDelete: {
                            try? FileManager.default.removeItem(atPath: rec.filePath)
                            convertedFiles.removeAll { $0.id == rec.id }
                            DocScannerNativeEngine.saveConvertedFiles(convertedFiles)
                            onNotify("已删除成品")
                        }
                    )
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private enum CloudItemDownloadAction {
        case share, pdfToDocx, pdfToXlsx, pdfToPptx, pdfToImages, officeToPdf, imageToOcr
    }

    private func iconForCloudItem(_ item: CloudDriveDocItem) -> String {
        if item.isDirectory { return "folder.fill" }
        switch item.ext.lowercased() {
        case "pdf": return "doc.richtext.fill"
        case "doc", "docx": return "doc.text.fill"
        case "xls", "xlsx", "csv": return "tablecells.fill"
        case "ppt", "pptx": return "rectangle.stack.fill"
        case "jpg", "jpeg", "png", "heic", "webp": return "photo.fill"
        default: return "doc.fill"
        }
    }

    private func navigateParentDir() {
        let next = DocScannerAlgorithms.parentRemoteDir(currentRemoteDir)
        guard next != DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir) else { return }
        currentRemoteDir = next
        refreshCloudDirectory()
    }

    private func refreshCloudDirectory(sourceOverride: MediaSourceConfig? = nil) {
        guard let src = sourceOverride ?? selectedSource else { return }
        let dir = DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir)
        let folderId = folderIdByPath[dir] ?? ""
        busyMessage = "正在读取网盘目录 \(dir)…"
        Task {
            let res = await DocScannerNativeEngine.listCloudDriveDirectory(
                source: src,
                remoteDir: dir,
                remoteFolderId: folderId
            )
            busyMessage = ""
            switch res {
            case .success(let items):
                remoteItems = items
                for it in items where it.isDirectory && !it.remoteFileId.isEmpty {
                    folderIdByPath[DocScannerAlgorithms.normalizeRemoteDir(it.remotePath)] = it.remoteFileId
                }
            case .failure(let err):
                remoteItems = []
                onNotify("读取网盘目录失败：\(err.localizedDescription)")
            }
        }
    }

    private func uploadToCurrentDir(data: Data, fileName: String, mimeType: String) {
        guard let src = selectedSource else {
            onNotify("请先配置并选择一个网盘源")
            return
        }
        let dir = DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir)
        let folderId = folderIdByPath[dir] ?? ""
        busyMessage = "正在上传 \(fileName) 至 \(src.name)…"
        Task {
            let res = await DocScannerNativeEngine.uploadFileToCloudDrive(
                source: src,
                remoteDir: dir,
                fileName: fileName,
                data: data,
                mimeType: mimeType,
                remoteFolderId: folderId
            )
            busyMessage = ""
            switch res {
            case .success(let path):
                onNotify("已上传到网盘：\(path)")
                refreshCloudDirectory()
            case .failure(let err):
                onNotify("上传失败：\(err.localizedDescription)")
            }
        }
    }

    private func handleImportedSmbFile(_ url: URL) {
        guard let localURL = copySecurityScopedFileToTemp(url) else {
            onNotify("无法读取所选 SMB 共享文档")
            return
        }
        let ext = localURL.pathExtension.lowercased()
        if ext == "pdf" {
            let stem = docHubSafeFileStem(url.deletingPathExtension().lastPathComponent, fallback: "SmbDoc")
            busyMessage = "正在将局域网 PDF 转为 Word (.docx)…"
            Task {
                let res = await DocScannerNativeEngine.convertPdfToDocx(url: localURL, title: stem, embedOriginalImages: false)
                busyMessage = ""
                switch res {
                case .success(let pair):
                    let fname = "\(stem).docx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: pair.0, fileName: fname, format: "docx", sourceTag: "SMB PDF 转 Word")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("SMB 文档已转为 Word：\(fname)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("转换失败：\(err.localizedDescription)")
                }
            }
        } else if let img = UIImage(contentsOfFile: localURL.path) {
            onSendImageToOcr(img)
        } else {
            onShareURL(localURL)
        }
    }

    private func downloadAndProcessCloudItem(_ item: CloudDriveDocItem, action: CloudItemDownloadAction) {
        guard let src = selectedSource else { return }
        busyMessage = "正在从网盘下载 \(item.name)…"
        Task {
            let dlRes = await DocScannerNativeEngine.downloadCloudDriveFile(studio: studio, source: src, item: item)
            guard case .success(let localURL) = dlRes else {
                busyMessage = ""
                if case .failure(let err) = dlRes {
                    onNotify("下载失败：\(err.localizedDescription)")
                }
                return
            }

            let stem = docHubSafeFileStem(localURL.deletingPathExtension().lastPathComponent, fallback: "CloudDoc")
            switch action {
            case .share:
                busyMessage = ""
                onShareURL(localURL)

            case .pdfToDocx:
                busyMessage = "已下载，正在转换为 Word (.docx)…"
                let res = await DocScannerNativeEngine.convertPdfToDocx(url: localURL, title: stem, embedOriginalImages: false)
                busyMessage = ""
                switch res {
                case .success(let pair):
                    let fname = "\(stem).docx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: pair.0, fileName: fname, format: "docx", sourceTag: "网盘 PDF 转 Word")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("网盘文档已转为 Word：\(fname)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("转 Word 失败：\(err.localizedDescription)")
                }

            case .pdfToXlsx:
                busyMessage = "已下载，正在提取表格为 Excel (.xlsx)…"
                let res = await DocScannerNativeEngine.convertPdfToXlsx(url: localURL, sheetName: "网盘表格")
                busyMessage = ""
                switch res {
                case .success(let pair):
                    let fname = "\(stem).xlsx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: pair.0, fileName: fname, format: "xlsx", sourceTag: "网盘 PDF 转 Excel")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("网盘文档已转为 Excel：\(fname)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("转 Excel 失败：\(err.localizedDescription)")
                }

            case .pdfToPptx:
                busyMessage = "已下载，正在生成可编辑 PPT (.pptx)…"
                let res = await DocScannerNativeEngine.convertPdfToEditablePptx(
                    url: localURL,
                    title: stem,
                    layoutMode: .editableOverlay,
                    quality: 86
                )
                busyMessage = ""
                switch res {
                case .success(let triple):
                    let fname = "\(stem).pptx"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: triple.0, fileName: fname, format: "pptx", sourceTag: "网盘 PDF 转 PPT")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    let boxNote = triple.2 > 0 ? "（含 \(triple.2) 个可编辑文本框）" : ""
                    onNotify("网盘文档已转为 PPT：\(fname)\(boxNote)")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("转 PPT 失败：\(err.localizedDescription)")
                }

            case .pdfToImages:
                busyMessage = "已下载，正在渲染高清图片并保存相册…"
                let imgs = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.renderPdfPages(url: localURL, maxPages: 30, maxEdge: 1600)
                }.value
                var ok = 0
                for img in imgs {
                    if case .success = await StudioImageEngine.saveImageToPhotos(img) {
                        ok += 1
                    }
                }
                busyMessage = ""
                onNotify("已将网盘 PDF 导出 \(ok)/\(imgs.count) 张图片至系统相册")

            case .officeToPdf:
                busyMessage = "已下载，正在离线转换为高清多页 PDF…"
                let res = await Task.detached(priority: .userInitiated) {
                    DocScannerNativeEngine.convertOfficeFileToPdf(url: localURL, titleOverride: stem)
                }.value
                busyMessage = ""
                switch res {
                case .success(let pair):
                    let fname = "\(stem).pdf"
                    let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: pair.0, fileName: fname, format: "pdf", sourceTag: "网盘文档转 PDF")
                    convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                    onNotify("网盘文档已转为 PDF：\(fname)（共 \(pair.1) 页）")
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                case .failure(let err):
                    onNotify("转 PDF 失败：\(err.localizedDescription)")
                }

            case .imageToOcr:
                busyMessage = ""
                if let img = UIImage(contentsOfFile: localURL.path) {
                    onSendImageToOcr(img)
                } else {
                    onNotify("无法解析下载的图片文件")
                }
            }
        }
    }

    private func exportVaultDocAsPdf(_ doc: ScannedDocumentRecord, uploadAfter: Bool) {
        let imgs: [UIImage] = doc.pages.compactMap { page -> UIImage? in
            let path = page.processedPath.isEmpty ? page.originalPath : page.processedPath
            return UIImage(contentsOfFile: path)
        }
        guard !imgs.isEmpty else {
            onNotify("扫描库图片文件已丢失")
            return
        }
        let wm = doc.watermarkText
        let fname = "\(docHubSafeFileStem(doc.title, fallback: "ScanDoc")).pdf"
        busyMessage = "正在合成 PDF…"
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.exportPagesToPdf(pages: imgs, mode: .a4Portrait, quality: 86, watermarkText: wm)
            }.value
            busyMessage = ""
            switch res {
            case .success(let data):
                let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "扫描库导出")
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                if uploadAfter {
                    onRequestCloudUpload(CloudUploadDraft(data: data, fileName: fname, mimeType: "application/pdf"))
                } else {
                    onShareURL(URL(fileURLWithPath: rec.filePath))
                }
            case .failure(let err):
                onNotify("导出失败：\(err.localizedDescription)")
            }
        }
    }

    private func deleteScannedDoc(_ doc: ScannedDocumentRecord) {
        scannedDocs.removeAll { $0.id == doc.id }
        DocScannerNativeEngine.saveScannedDocs(scannedDocs)
        onNotify("已删除扫描库记录")
    }
}

// MARK: - Shared Reusable Subviews

private func busyStatusBar(_ message: String) -> some View {
    HStack(spacing: 8) {
        ProgressView()
            .tint(StudioTheme.brandText)
        Text(message)
            .font(.caption)
            .foregroundStyle(StudioTheme.brandText)
        Spacer()
    }
    .padding(10)
    .background(StudioTheme.brandPrimary.opacity(0.14))
    .clipShape(RoundedRectangle(cornerRadius: 10))
}

private struct ConvertedFileRowView: View {
    let record: ConvertedFileRecord
    let onShare: () -> Void
    let onUpload: () -> Void
    let onDelete: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Text(record.format.uppercased())
                .font(.system(size: 10, weight: .bold))
                .foregroundStyle(.white)
                .padding(.horizontal, 7)
                .padding(.vertical, 4)
                .background(badgeColor(for: record.format))
                .clipShape(RoundedRectangle(cornerRadius: 6))

            VStack(alignment: .leading, spacing: 2) {
                Text(record.title)
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                    .lineLimit(1)
                Text("\(record.sourceTag) · \(docHubFormatBytes(record.sizeBytes))")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            }

            Spacer()

            Button("分享", action: onShare)
                .buttonStyle(.bordered)
                .controlSize(.mini)

            Button("传网盘", action: onUpload)
                .buttonStyle(.bordered)
                .controlSize(.mini)

            Button(role: .destructive, action: onDelete) {
                Image(systemName: "trash")
            }
            .buttonStyle(.bordered)
            .controlSize(.mini)
        }
        .padding(8)
        .background(StudioTheme.elevated)
        .clipShape(RoundedRectangle(cornerRadius: 10))
    }

    private func badgeColor(for format: String) -> Color {
        switch format.lowercased() {
        case "pdf": return Color(red: 220/255, green: 38/255, blue: 38/255)
        case "docx", "doc": return StudioTheme.brandPrimary
        case "xlsx", "xls", "csv": return Color(red: 16/255, green: 155/255, blue: 105/255)
        case "pptx", "ppt": return Color(red: 217/255, green: 119/255, blue: 6/255)
        default: return Color(red: 100/255, green: 116/255, blue: 139/255)
        }
    }
}

// MARK: - Interactive 4-Corner Perspective Quad Overlay

private struct QuadCornerOverlayView: View {
    let image: UIImage
    @Binding var quad: ScanQuad

    var body: some View {
        GeometryReader { geo in
            let rect = fittedImageRect(imageSize: image.size, containerSize: geo.size)
            let pTL = toViewPoint(quad.tl, in: rect)
            let pTR = toViewPoint(quad.tr, in: rect)
            let pBR = toViewPoint(quad.br, in: rect)
            let pBL = toViewPoint(quad.bl, in: rect)

            ZStack {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFit()
                    .frame(width: geo.size.width, height: geo.size.height)

                Path { path in
                    path.move(to: pTL)
                    path.addLine(to: pTR)
                    path.addLine(to: pBR)
                    path.addLine(to: pBL)
                    path.closeSubpath()
                }
                .fill(StudioTheme.brandPrimary.opacity(0.16))

                Path { path in
                    path.move(to: pTL)
                    path.addLine(to: pTR)
                    path.addLine(to: pBR)
                    path.addLine(to: pBL)
                    path.closeSubpath()
                }
                .stroke(StudioTheme.brandText, style: StrokeStyle(lineWidth: 2.2, lineJoin: .round))

                cornerHandle(point: pTL, label: "左上") { loc in
                    quad.tl = toNormPoint(loc, in: rect)
                }
                cornerHandle(point: pTR, label: "右上") { loc in
                    quad.tr = toNormPoint(loc, in: rect)
                }
                cornerHandle(point: pBR, label: "右下") { loc in
                    quad.br = toNormPoint(loc, in: rect)
                }
                cornerHandle(point: pBL, label: "左下") { loc in
                    quad.bl = toNormPoint(loc, in: rect)
                }
            }
        }
    }

    private func cornerHandle(point: CGPoint, label: String, onMove: @escaping (CGPoint) -> Void) -> some View {
        ZStack {
            Circle()
                .fill(StudioTheme.brandPrimary.opacity(0.32))
                .frame(width: 36, height: 36)
            Circle()
                .fill(Color.white)
                .frame(width: 16, height: 16)
                .overlay(Circle().stroke(StudioTheme.brandPrimary, lineWidth: 3))
        }
        .position(point)
        .accessibilityLabel("\(label)角点")
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { value in
                    onMove(value.location)
                }
        )
    }

    private func fittedImageRect(imageSize: CGSize, containerSize: CGSize) -> CGRect {
        let iw = max(1, imageSize.width)
        let ih = max(1, imageSize.height)
        let scale = min(containerSize.width / iw, containerSize.height / ih)
        let dw = iw * scale
        let dh = ih * scale
        let ox = (containerSize.width - dw) * 0.5
        let oy = (containerSize.height - dh) * 0.5
        return CGRect(x: ox, y: oy, width: dw, height: dh)
    }

    private func toViewPoint(_ pt: NormPoint, in rect: CGRect) -> CGPoint {
        CGPoint(
            x: rect.minX + CGFloat(pt.x) * rect.width,
            y: rect.minY + CGFloat(pt.y) * rect.height
        )
    }

    private func toNormPoint(_ pt: CGPoint, in rect: CGRect) -> NormPoint {
        let nx = Double((pt.x - rect.minX) / max(1, rect.width))
        let ny = Double((pt.y - rect.minY) / max(1, rect.height))
        return NormPoint(
            x: max(0.01, min(0.99, nx)),
            y: max(0.01, min(0.99, ny))
        )
    }
}

// MARK: - ID Card Dual-Side A4 Sheet

private struct IdCardComposerSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore

    let onAddPage: (UIImage) -> Void
    let onShareURL: (URL) -> Void
    let onNotify: (String) -> Void
    let onRecordCreated: (ConvertedFileRecord) -> Void

    @State private var template: IdCardTemplate = .idCardA4
    @State private var frontImage: UIImage?
    @State private var backImage: UIImage?
    @State private var watermarkText: String = "仅限办理相关业务使用，他用无效"
    @State private var previewA4: UIImage?

    @State private var showFrontPicker: Bool = false
    @State private var frontItem: PhotosPickerItem?
    @State private var showBackPicker: Bool = false
    @State private var backItem: PhotosPickerItem?

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("选择证件排版模板（1:1 标准 A4 比例）")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.brandText)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 8) {
                                ForEach(IdCardTemplate.allCases, id: \.rawValue) { tpl in
                                    let active = template == tpl
                                    Button(tpl.label) {
                                        template = tpl
                                        refreshPreview()
                                    }
                                    .font(.caption.weight(active ? .bold : .medium))
                                    .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                                    .padding(.horizontal, 12)
                                    .padding(.vertical, 7)
                                    .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                    .clipShape(Capsule())
                                }
                            }
                        }
                    }
                    .padding(12)
                    .background(StudioTheme.card)
                    .clipShape(RoundedRectangle(cornerRadius: 14))

                    HStack(spacing: 10) {
                        idSideCard(title: "正面 / 首页", image: frontImage) {
                            showFrontPicker = true
                        }
                        idSideCard(title: "反面 / 副页（可选）", image: backImage) {
                            showBackPicker = true
                        }
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        Text("防盗水印文字")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.textPrimary)
                        HStack(spacing: 8) {
                            TextField("输入防盗水印文字", text: $watermarkText)
                                .textFieldStyle(.roundedBorder)
                                .font(.caption)
                            Button("刷新预览") {
                                refreshPreview()
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                        }
                    }
                    .padding(12)
                    .background(StudioTheme.card)
                    .clipShape(RoundedRectangle(cornerRadius: 14))

                    if let composed = previewA4 {
                        VStack(spacing: 10) {
                            Image(uiImage: composed)
                                .resizable()
                                .scaledToFit()
                                .frame(maxHeight: 340)
                                .background(Color.white)
                                .clipShape(RoundedRectangle(cornerRadius: 10))

                            HStack(spacing: 8) {
                                Button("加入扫描文档") {
                                    onAddPage(composed)
                                }
                                .buttonStyle(.borderedProminent)
                                .frame(maxWidth: .infinity)

                                Button("存系统相册") {
                                    Task {
                                        let r = await StudioImageEngine.saveImageToPhotos(composed)
                                        if case .success = r {
                                            onNotify("证件 A4 排版图已保存至系统相册")
                                        } else {
                                            onNotify("保存相册失败")
                                        }
                                    }
                                }
                                .buttonStyle(.bordered)
                                .frame(maxWidth: .infinity)

                                Button("导出 A4 PDF") {
                                    exportIdCardPdf(composed)
                                }
                                .buttonStyle(.bordered)
                                .frame(maxWidth: .infinity)
                            }
                        }
                        .padding(12)
                        .background(StudioTheme.card)
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                    }
                }
                .padding(12)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("证件双面 A4 排版")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") {
                        dismiss()
                    }
                }
            }
        }
        .preferredColorScheme(.dark)
        .photosPicker(isPresented: $showFrontPicker, selection: $frontItem, matching: .images)
        .photosPicker(isPresented: $showBackPicker, selection: $backItem, matching: .images)
        .onChange(of: frontItem) { item in
            guard let item else { return }
            frontItem = nil
            Task {
                if let d = try? await item.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                    frontImage = StudioImageEngine.normalizeOrientation(img, maxDimension: 1800)
                    refreshPreview()
                }
            }
        }
        .onChange(of: backItem) { item in
            guard let item else { return }
            backItem = nil
            Task {
                if let d = try? await item.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                    backImage = StudioImageEngine.normalizeOrientation(img, maxDimension: 1800)
                    refreshPreview()
                }
            }
        }
    }

    private func idSideCard(title: String, image: UIImage?, onTap: @escaping () -> Void) -> some View {
        Button(action: onTap) {
            VStack(spacing: 6) {
                if let img = image {
                    Image(uiImage: img)
                        .resizable()
                        .scaledToFill()
                        .frame(height: 92)
                        .frame(maxWidth: .infinity)
                        .clipped()
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                } else {
                    RoundedRectangle(cornerRadius: 8)
                        .fill(StudioTheme.stage)
                        .frame(height: 92)
                        .overlay(
                            Image(systemName: "plus.viewfinder")
                                .font(.title2)
                                .foregroundStyle(StudioTheme.brandText)
                        )
                }
                Text(title)
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
            }
            .padding(8)
            .frame(maxWidth: .infinity)
            .background(StudioTheme.card)
            .clipShape(RoundedRectangle(cornerRadius: 12))
        }
    }

    private func refreshPreview() {
        guard let front = frontImage else { return }
        let back = backImage
        let tpl = template
        let wm = watermarkText
        Task {
            let out = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.composeIdCardA4(front: front, back: back, template: tpl, watermarkText: wm)
            }.value
            previewA4 = out
        }
    }

    private func exportIdCardPdf(_ composed: UIImage) {
        let fname = "PinShot_IDCard_\(docHubTimestampTag()).pdf"
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.exportPagesToPdf(pages: [composed], mode: .a4Portrait, quality: 90, watermarkText: "")
            }.value
            if case .success(let data) = res {
                let rec = DocScannerNativeEngine.saveExportedFile(studio: studio, data: data, fileName: fname, format: "pdf", sourceTag: "证件 A4")
                onRecordCreated(rec)
                onNotify("已生成证件 A4 PDF：\(fname)")
                onShareURL(URL(fileURLWithPath: rec.filePath))
            } else {
                onNotify("导出证件 PDF 失败")
            }
        }
    }
}

// MARK: - Electronic Signature Drawing Sheet

private struct SignaturePadSheet: View {
    private enum SignaturePlacement: String, CaseIterable {
        case bottomRight = "右下角签字区"
        case bottomLeft = "左下角签字区"
        case center = "居中签批"
    }

    let initialStrokes: [[NormPoint]]
    let onApply: ([[NormPoint]]) -> Void
    let onCancel: () -> Void

    @State private var strokes: [[NormPoint]] = []
    @State private var activeStroke: [NormPoint] = []
    @State private var placement: SignaturePlacement = .bottomRight

    init(initialStrokes: [[NormPoint]], onApply: @escaping ([[NormPoint]]) -> Void, onCancel: @escaping () -> Void) {
        self.initialStrokes = initialStrokes
        self.onApply = onApply
        self.onCancel = onCancel
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                Text("在下方白色签字区域手写签名，应用后将按所选签批位置叠加至当前扫描页。")
                    .font(.caption)
                    .foregroundStyle(StudioTheme.textMuted)
                    .padding(.horizontal)

                Picker("签名位置", selection: $placement) {
                    ForEach(SignaturePlacement.allCases, id: \.rawValue) { pos in
                        Text(pos.rawValue).tag(pos)
                    }
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 14)

                GeometryReader { geo in
                    ZStack {
                        RoundedRectangle(cornerRadius: 14)
                            .fill(Color.white)
                        Canvas { ctx, size in
                            let all = strokes + (activeStroke.isEmpty ? [] : [activeStroke])
                            for stroke in all where stroke.count >= 2 {
                                var p = Path()
                                for (idx, pt) in stroke.enumerated() {
                                    let cg = CGPoint(x: pt.x * size.width, y: pt.y * size.height)
                                    if idx == 0 { p.move(to: cg) }
                                    else { p.addLine(to: cg) }
                                }
                                ctx.stroke(p, with: .color(.black), style: StrokeStyle(lineWidth: 3.5, lineCap: .round, lineJoin: .round))
                            }
                        }
                    }
                    .clipShape(RoundedRectangle(cornerRadius: 14))
                    .gesture(
                        DragGesture(minimumDistance: 0)
                            .onChanged { value in
                                let nx = max(0, min(1, Double(value.location.x / max(1, geo.size.width))))
                                let ny = max(0, min(1, Double(value.location.y / max(1, geo.size.height))))
                                activeStroke.append(NormPoint(x: nx, y: ny))
                            }
                            .onEnded { _ in
                                if activeStroke.count >= 2 {
                                    strokes.append(activeStroke)
                                }
                                activeStroke = []
                            }
                    )
                }
                .frame(height: 250)
                .padding(.horizontal, 14)

                HStack(spacing: 10) {
                    Button("撤销一笔") {
                        if !strokes.isEmpty { strokes.removeLast() }
                    }
                    .disabled(strokes.isEmpty)
                    .buttonStyle(.bordered)

                    Button("清空", role: .destructive) {
                        strokes = []
                        activeStroke = []
                    }
                    .buttonStyle(.bordered)

                    if !initialStrokes.isEmpty {
                        Button("移除原签名", role: .destructive) {
                            onApply([])
                        }
                        .buttonStyle(.bordered)
                    }

                    Spacer()

                    Button("应用签名") {
                        onApply(mappedStrokes())
                    }
                    .disabled(strokes.isEmpty)
                    .buttonStyle(.borderedProminent)
                }
                .padding(.horizontal, 14)

                Spacer()
            }
            .padding(.top, 12)
            .background(StudioTheme.canvas)
            .navigationTitle("电子手写签名")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消", action: onCancel)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("应用") { onApply(mappedStrokes()) }
                        .disabled(strokes.isEmpty)
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private func mappedStrokes() -> [[NormPoint]] {
        let box: (x: Double, y: Double, w: Double, h: Double)
        switch placement {
        case .bottomRight:
            box = (0.54, 0.74, 0.40, 0.20)
        case .bottomLeft:
            box = (0.06, 0.74, 0.40, 0.20)
        case .center:
            box = (0.20, 0.36, 0.60, 0.28)
        }
        return strokes.map { stroke -> [NormPoint] in
            stroke.map { pt -> NormPoint in
                NormPoint(
                    x: box.x + pt.x * box.w,
                    y: box.y + pt.y * box.h
                )
            }
        }
    }
}

// MARK: - Plain Text / Markdown to PDF or DOCX Sheet

private struct TextToDocSheet: View {
    let onExportPdf: (String, String) -> Void
    let onExportDocx: (String, String) -> Void
    let onCancel: () -> Void

    @State private var title: String = "瞬贴文档_\(docHubTimestampTag())"
    @State private var bodyText: String = ""

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                TextField("文档标题", text: $title)
                    .textFieldStyle(.roundedBorder)
                    .font(.callout)

                TextEditor(text: $bodyText)
                    .font(.callout)
                    .foregroundStyle(StudioTheme.textPrimary)
                    .scrollContentBackground(.hidden)
                    .padding(10)
                    .background(StudioTheme.stage)
                    .overlay(
                        RoundedRectangle(cornerRadius: 10)
                            .stroke(StudioTheme.border, lineWidth: 1)
                    )
                    .clipShape(RoundedRectangle(cornerRadius: 10))

                HStack(spacing: 10) {
                    Button("导出 Word (.docx)") {
                        onExportDocx(title, bodyText)
                    }
                    .disabled(bodyText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .buttonStyle(.borderedProminent)
                    .frame(maxWidth: .infinity)

                    Button("导出 PDF") {
                        onExportPdf(title, bodyText)
                    }
                    .disabled(bodyText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .buttonStyle(.bordered)
                    .frame(maxWidth: .infinity)
                }
            }
            .padding(14)
            .background(StudioTheme.canvas)
            .navigationTitle("文本 / Markdown 转文档")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消", action: onCancel)
                }
            }
        }
        .preferredColorScheme(.dark)
    }
}

// MARK: - Quick Cloud Drive Preset Setup Sheet (Aliyun / Baidu / OneDrive / WebDAV / SMB)

private struct QuickCloudSourceSheet: View {
    let initialPreset: MediaSourcePreset
    let existingSource: MediaSourceConfig?
    let onSave: (MediaSourceConfig) -> Void
    let onCancel: () -> Void

    @State private var activePreset: MediaSourcePreset
    @State private var name: String
    @State private var endpoint: String
    @State private var rootPath: String
    @State private var account: String
    @State private var secret: String
    @State private var oauthClientId: String
    @State private var oauthClientSecret: String = ""
    @State private var oauthCallbackCodeInput: String = ""
    @State private var browserOAuthState: String = ""
    @State private var browserOAuthVerifier: String = ""
    @State private var pendingOAuthBundle: CloudOAuthTokenBundle? = nil
    @State private var authorizingOAuth: Bool = false
    @State private var revealSecret: Bool = false
    @State private var validationError: String = ""

    private var availablePresets: [MediaSourcePreset] {
        MediaSourceScraper.presets.filter { $0.supportsDocHub }
    }

    init(
        initialPreset: MediaSourcePreset,
        existingSource: MediaSourceConfig? = nil,
        onSave: @escaping (MediaSourceConfig) -> Void,
        onCancel: @escaping () -> Void
    ) {
        self.initialPreset = initialPreset
        self.existingSource = existingSource
        self.onSave = onSave
        self.onCancel = onCancel
        self._activePreset = State(initialValue: initialPreset)
        self._name = State(initialValue: existingSource?.name ?? initialPreset.kind.shortLabel)
        self._endpoint = State(initialValue: existingSource?.endpoint ?? initialPreset.endpointDefault)
        self._rootPath = State(initialValue: existingSource?.rootPath ?? initialPreset.rootPathDefault)
        self._account = State(initialValue: existingSource?.username ?? "")
        self._secret = State(initialValue: existingSource?.secret ?? "")
        let savedBundle = existingSource.flatMap { DocScannerNativeEngine.loadOAuthTokenBundle(sourceId: $0.id) }
        self._oauthClientId = State(initialValue: savedBundle?.clientId ?? (existingSource?.username ?? ""))
        self._pendingOAuthBundle = State(initialValue: savedBundle)
    }

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("选择网盘 / NAS 预设")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.brandText)

                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(availablePresets) { preset in
                                    let selected = preset.id == activePreset.id
                                    Button(preset.kind.shortLabel) {
                                        applyPreset(preset)
                                    }
                                    .font(.caption.weight(selected ? .bold : .medium))
                                    .foregroundStyle(selected ? .white : StudioTheme.textPrimary)
                                    .padding(.horizontal, 11)
                                    .padding(.vertical, 6)
                                    .background(selected ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                    .clipShape(Capsule())
                                }
                            }
                        }

                        Text(activePreset.hint)
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.textMuted)
                            .padding(8)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(StudioTheme.elevated)
                            .clipShape(RoundedRectangle(cornerRadius: 8))
                    }
                    .padding(12)
                    .background(StudioTheme.card)
                    .clipShape(RoundedRectangle(cornerRadius: 12))

                    VStack(alignment: .leading, spacing: 10) {
                        Text("连接配置")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.textPrimary)

                        TextField("显示名称（如：工作阿里云盘）", text: $name)
                            .textFieldStyle(.roundedBorder)
                            .font(.caption)

                        if activePreset.kind != .localFiles {
                            VStack(alignment: .leading, spacing: 4) {
                                Text("服务地址")
                                    .font(.caption2)
                                    .foregroundStyle(StudioTheme.textMuted)
                                TextField(activePreset.endpointPlaceholder, text: $endpoint)
                                    .textFieldStyle(.roundedBorder)
                                    .font(.caption)
                                    .autocorrectionDisabled()
                                    .textInputAutocapitalization(.never)
                            }
                        }

                        VStack(alignment: .leading, spacing: 4) {
                            Text("默认起始目录")
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.textMuted)
                            TextField(activePreset.rootPathDefault, text: $rootPath)
                                .textFieldStyle(.roundedBorder)
                                .font(.caption)
                                .autocorrectionDisabled()
                                .textInputAutocapitalization(.never)
                        }

                        if !activePreset.accountLabel.isEmpty {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(activePreset.accountLabel)
                                    .font(.caption2)
                                    .foregroundStyle(StudioTheme.textMuted)
                                TextField(activePreset.accountLabel, text: $account)
                                    .textFieldStyle(.roundedBorder)
                                    .font(.caption)
                                    .autocorrectionDisabled()
                                    .textInputAutocapitalization(.never)
                            }
                        }

                        if !activePreset.secretLabel.isEmpty {
                            if let oauthProvider = CloudOAuthProvider.from(sourceKind: activePreset.kind) {
                                VStack(alignment: .leading, spacing: 6) {
                                    Text("OAuth 2.0 安全网页授权（支持夸克 / 天翼 / 115 / Google Drive / Dropbox 等自动续期）")
                                        .font(.caption2.bold())
                                        .foregroundStyle(StudioTheme.brandText)
                                    TextField("开放平台应用 Client ID（支持 PKCE 授权免填密钥）", text: $oauthClientId)
                                        .textFieldStyle(.roundedBorder)
                                        .font(.caption)
                                        .autocorrectionDisabled()
                                        .textInputAutocapitalization(.never)
                                    SecureField("客户端密钥 Client Secret（选填）", text: $oauthClientSecret)
                                        .textFieldStyle(.roundedBorder)
                                        .font(.caption)
                                        .autocorrectionDisabled()
                                        .textInputAutocapitalization(.never)
                                    HStack(spacing: 6) {
                                        Button {
                                            startPkceWebLogin(provider: oauthProvider)
                                        } label: {
                                            Label(
                                                authorizingOAuth ? "等待授权回调…" : (pendingOAuthBundle != nil ? "重新内嵌授权" : "一键安全登录授权"),
                                                systemImage: pendingOAuthBundle != nil ? "checkmark.seal.fill" : "person.badge.key.fill"
                                            )
                                            .font(.caption.bold())
                                            .frame(maxWidth: .infinity)
                                        }
                                        .disabled(authorizingOAuth || oauthClientId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                                        .buttonStyle(.borderedProminent)

                                        Button {
                                            openBrowserOAuthPage(provider: oauthProvider)
                                        } label: {
                                            Label("浏览器授权", systemImage: "safari")
                                                .font(.caption)
                                        }
                                        .disabled(authorizingOAuth || oauthClientId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                                        .buttonStyle(.bordered)
                                    }

                                    HStack(spacing: 6) {
                                        TextField("粘贴授权码 (code) 或完整回调链接换取令牌", text: $oauthCallbackCodeInput)
                                            .textFieldStyle(.roundedBorder)
                                            .font(.caption2)
                                            .autocorrectionDisabled()
                                            .textInputAutocapitalization(.never)

                                        Button("换取令牌") {
                                            exchangePastedOAuthCode(provider: oauthProvider)
                                        }
                                        .font(.caption2.bold())
                                        .disabled(
                                            authorizingOAuth
                                                || oauthClientId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                                                || oauthCallbackCodeInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                                        )
                                        .buttonStyle(.bordered)
                                    }
                                }
                                .padding(8)
                                .background(StudioTheme.elevated)
                                .clipShape(RoundedRectangle(cornerRadius: 8))
                                .onReceive(NotificationCenter.default.publisher(for: Notification.Name("PinShotOAuthCallbackURL"))) { note in
                                    if let cbUrl = note.object as? URL {
                                        oauthCallbackCodeInput = cbUrl.absoluteString
                                        exchangePastedOAuthCode(provider: oauthProvider)
                                    }
                                }
                            }

                            VStack(alignment: .leading, spacing: 4) {
                                Text(activePreset.secretLabel)
                                    .font(.caption2)
                                    .foregroundStyle(StudioTheme.textMuted)
                                HStack(spacing: 8) {
                                    if revealSecret {
                                        TextField(activePreset.secretLabel, text: $secret)
                                            .textFieldStyle(.roundedBorder)
                                            .font(.caption)
                                            .autocorrectionDisabled()
                                            .textInputAutocapitalization(.never)
                                    } else {
                                        SecureField(activePreset.secretLabel, text: $secret)
                                            .textFieldStyle(.roundedBorder)
                                            .font(.caption)
                                            .autocorrectionDisabled()
                                            .textInputAutocapitalization(.never)
                                    }
                                    Button {
                                        revealSecret.toggle()
                                    } label: {
                                        Image(systemName: revealSecret ? "eye.slash" : "eye")
                                            .font(.caption)
                                    }
                                    .buttonStyle(.bordered)
                                    .controlSize(.small)
                                    .accessibilityLabel(revealSecret ? "隐藏令牌或密码" : "显示令牌或密码")
                                }
                            }
                        }

                        if !validationError.isEmpty {
                            Text(validationError)
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.danger)
                        }

                        Text("访问令牌与账号密码仅由系统本地加密保存，不会明文落盘或上传至第三方。")
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.textMuted)

                        Button {
                            submitSource()
                        } label: {
                            Label("保存并启用该网盘源", systemImage: "checkmark.shield.fill")
                                .font(.callout.bold())
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.borderedProminent)
                    }
                    .padding(12)
                    .background(StudioTheme.card)
                    .clipShape(RoundedRectangle(cornerRadius: 12))
                }
                .padding(14)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("快捷接入网盘 / NAS")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消", action: onCancel)
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private func applyPreset(_ preset: MediaSourcePreset) {
        activePreset = preset
        name = preset.kind.shortLabel
        endpoint = preset.endpointDefault
        rootPath = preset.rootPathDefault
        account = ""
        secret = ""
        pendingOAuthBundle = nil
        validationError = ""
    }

    private func startPkceWebLogin(provider: CloudOAuthProvider) {
        validationError = ""
        authorizingOAuth = true
        let cid = oauthClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let csec = oauthClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        Task {
            let res = await DocScannerNativeEngine.authorizeCloudDriveWithPkce(
                provider: provider,
                clientId: cid,
                clientSecret: csec,
                sourceId: existingSource?.id ?? ""
            )
            authorizingOAuth = false
            switch res {
            case .success(let bundle):
                pendingOAuthBundle = bundle
                secret = bundle.accessToken
            case .failure(let err):
                validationError = err.localizedDescription
            }
        }
    }

    private func openBrowserOAuthPage(provider: CloudOAuthProvider) {
        validationError = ""
        let cid = oauthClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        switch DocScannerNativeEngine.prepareBrowserOAuthSession(provider: provider, clientId: cid) {
        case .failure(let err):
            validationError = err.localizedDescription
        case .success(let session):
            browserOAuthState = session.state
            browserOAuthVerifier = session.codeVerifier
            UIApplication.shared.open(session.authorizeURL)
        }
    }

    private func exchangePastedOAuthCode(provider: CloudOAuthProvider) {
        validationError = ""
        let cid = oauthClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let csec = oauthClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        let rawInput = oauthCallbackCodeInput.trimmingCharacters(in: .whitespacesAndNewlines)
        let verifier = browserOAuthVerifier.isEmpty ? CloudOAuthPkceCodec.generateCodeVerifier() : browserOAuthVerifier
        let expectedState = rawInput.contains("state=") ? browserOAuthState : ""
        authorizingOAuth = true
        Task {
            let res = await DocScannerNativeEngine.completeOAuthCodeExchange(
                provider: provider,
                clientId: cid,
                clientSecret: csec,
                rawCodeOrCallbackUrl: rawInput,
                expectedState: expectedState,
                codeVerifier: verifier,
                sourceId: existingSource?.id ?? ""
            )
            authorizingOAuth = false
            switch res {
            case .success(let bundle):
                pendingOAuthBundle = bundle
                secret = bundle.accessToken
                oauthCallbackCodeInput = ""
            case .failure(let err):
                validationError = err.localizedDescription
            }
        }
    }

    private func submitSource() {
        validationError = ""
        let trimmedName = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let trimmedSecret = secret.trimmingCharacters(in: .whitespacesAndNewlines)
        let trimmedAccount = account.trimmingCharacters(in: .whitespacesAndNewlines)
        let normRoot = DocScannerAlgorithms.normalizeRemoteDir(rootPath.isEmpty ? activePreset.rootPathDefault : rootPath)

        var resolvedEndpoint = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        switch activePreset.kind {
        case .aliyunDrive:
            if resolvedEndpoint.isEmpty {
                resolvedEndpoint = CloudDriveOpenApiCodec.defaultAliyunEndpoint
            }
            if !CloudDriveOpenApiCodec.isAliyunWebDavBridge(endpoint: resolvedEndpoint) && trimmedSecret.isEmpty {
                validationError = "请完成安全登录授权或填写阿里云盘访问令牌"
                return
            }
        case .baiduNetdisk:
            if resolvedEndpoint.isEmpty {
                resolvedEndpoint = CloudDriveOpenApiCodec.defaultBaiduEndpoint
            }
            if trimmedSecret.isEmpty {
                validationError = "请完成安全登录授权或填写百度网盘访问令牌"
                return
            }
        case .oneDrive:
            if resolvedEndpoint.isEmpty {
                resolvedEndpoint = CloudDriveOpenApiCodec.defaultOneDriveEndpoint
            }
            if trimmedSecret.isEmpty {
                validationError = "请完成安全登录授权或填写 OneDrive 访问令牌"
                return
            }
        case .quarkDrive:
            if resolvedEndpoint.isEmpty {
                resolvedEndpoint = "https://drive-pc.quark.cn"
            }
            if DocUltimateV18Core.isQuarkNativeRestEndpoint(resolvedEndpoint) && trimmedSecret.isEmpty {
                validationError = "请完成夸克网盘授权或填写访问令牌 / Cookie"
                return
            }
        case .tianyiCloud:
            if resolvedEndpoint.isEmpty { resolvedEndpoint = "https://api.cloud.189.cn" }
            if trimmedSecret.isEmpty {
                validationError = "请完成天翼云盘授权或填写访问令牌"
                return
            }
        case .drive115:
            if resolvedEndpoint.isEmpty { resolvedEndpoint = "https://proapi.115.com" }
            if trimmedSecret.isEmpty {
                validationError = "请完成 115 网盘授权或填写访问令牌"
                return
            }
        case .googleDrive:
            if resolvedEndpoint.isEmpty { resolvedEndpoint = "https://www.googleapis.com/drive/v3" }
            if trimmedSecret.isEmpty {
                validationError = "请完成 Google Drive 授权或填写访问令牌"
                return
            }
        case .dropbox:
            if resolvedEndpoint.isEmpty { resolvedEndpoint = "https://api.dropboxapi.com/2" }
            if trimmedSecret.isEmpty {
                validationError = "请完成 Dropbox 授权或填写访问令牌"
                return
            }
        case .webDav, .cloudAlist:
            guard let url = URL(string: resolvedEndpoint),
                  let scheme = url.scheme?.lowercased(),
                  scheme == "http" || scheme == "https" else {
                validationError = "请输入有效的 http:// 或 https:// WebDAV 地址"
                return
            }
        case .smb:
            if case .success(let spec) = Smb2WireCodecV18.parseSmbEndpoint(endpoint: resolvedEndpoint, usernameHint: trimmedAccount) {
                resolvedEndpoint = spec.port == 445
                    ? "smb://\(spec.host)/\(spec.share)/"
                    : "smb://\(spec.host):\(spec.port)/\(spec.share)/"
            } else {
                let normSmb = MediaSourceScraper.normalizeSmbURL(resolvedEndpoint)
                guard !normSmb.isEmpty else {
                    validationError = "请输入有效的 SMB 局域网地址，例如 smb://192.168.1.10/Documents 或 \\\\192.168.1.10\\Documents"
                    return
                }
                resolvedEndpoint = normSmb
            }
        case .localFiles:
            resolvedEndpoint = ""
        case .emby, .jellyfin:
            break
        }

        let sourceId = existingSource?.id ?? "doc_src_\(Int(Date().timeIntervalSince1970))_\(UUID().uuidString.prefix(5))"
        if let bundle = pendingOAuthBundle {
            DocScannerNativeEngine.saveOAuthTokenBundle(bundle, forSourceId: sourceId)
        }
        let cfg = MediaSourceConfig(
            id: sourceId,
            name: trimmedName.isEmpty ? activePreset.kind.shortLabel : trimmedName,
            kind: activePreset.kind,
            endpoint: resolvedEndpoint,
            rootPath: normRoot,
            username: trimmedAccount,
            secret: trimmedSecret
        )
        onSave(cfg)
    }
}

// MARK: - Cloud Upload Target Sheet

private struct CloudUploadTargetSheet: View {
    let sources: [MediaSourceConfig]
    let draft: CloudUploadDraft
    let onSaveQuickSource: (MediaSourceConfig) -> Void
    let onOpenCloudConfig: () -> Void
    let onClose: () -> Void
    let onNotify: (String) -> Void

    @State private var selectedSourceId: String = ""
    @State private var remoteDir: String = "/PinShotDocs"
    @State private var uploading: Bool = false
    @State private var quickPresetTarget: MediaSourcePreset?
    @State private var localAddedSources: [MediaSourceConfig] = []

    private var uploadableSources: [MediaSourceConfig] {
        DocScannerNativeEngine.mergedCloudSources(external: sources, docLocal: localAddedSources)
            .filter { $0.kind.supportsDocCloudBrowse }
    }

    private var selectedSource: MediaSourceConfig? {
        uploadableSources.first(where: { $0.id == selectedSourceId })
            ?? uploadableSources.first
            ?? sources.first
    }

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("待上传成品")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.brandText)
                        Text("\(draft.fileName)（\(docHubFormatBytes(Int64(draft.data.count)))）")
                            .font(.callout.bold())
                            .foregroundStyle(StudioTheme.textPrimary)
                    }
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(StudioTheme.card)
                    .clipShape(RoundedRectangle(cornerRadius: 12))

                    if uploadableSources.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("暂未配置支持直传的第三方网盘源。可一键接入阿里云盘、百度网盘、OneDrive、WebDAV 或私有 NAS。")
                                .font(.caption)
                                .foregroundStyle(StudioTheme.textMuted)
                            HStack(spacing: 8) {
                                Button("接入阿里云盘 / 百度") {
                                    if let p = MediaSourceScraper.preset(for: .aliyunDrive) {
                                        quickPresetTarget = p
                                    }
                                }
                                .buttonStyle(.borderedProminent)
                                .controlSize(.small)

                                Button("影音云盘管理", action: onOpenCloudConfig)
                                    .buttonStyle(.bordered)
                                    .controlSize(.small)
                            }
                        }
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(StudioTheme.card)
                        .clipShape(RoundedRectangle(cornerRadius: 12))
                    } else {
                        VStack(alignment: .leading, spacing: 10) {
                            HStack {
                                Text("选择目标网盘 / NAS")
                                    .font(.caption.bold())
                                    .foregroundStyle(StudioTheme.textPrimary)
                                Spacer()
                                Button("+ 新增网盘") {
                                    if let p = MediaSourceScraper.preset(for: .aliyunDrive) {
                                        quickPresetTarget = p
                                    }
                                }
                                .font(.caption2.bold())
                                .buttonStyle(.bordered)
                                .controlSize(.mini)
                            }

                            ForEach(uploadableSources) { src in
                                let isSel = selectedSource?.id == src.id
                                Button {
                                    selectedSourceId = src.id
                                    remoteDir = DocScannerAlgorithms.normalizeRemoteDir(src.rootPath)
                                } label: {
                                    HStack {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(src.name)
                                                .font(.caption.bold())
                                                .foregroundStyle(StudioTheme.textPrimary)
                                            Text("\(src.kind.label)\(src.endpoint.isEmpty ? "" : " · \(src.endpoint)")")
                                                .font(.caption2)
                                                .foregroundStyle(StudioTheme.textMuted)
                                                .lineLimit(1)
                                        }
                                        Spacer()
                                        Image(systemName: isSel ? "checkmark.circle.fill" : "circle")
                                            .foregroundStyle(isSel ? StudioTheme.brandText : StudioTheme.textMuted)
                                    }
                                    .padding(10)
                                    .background(isSel ? StudioTheme.brandPrimary.opacity(0.18) : StudioTheme.elevated)
                                    .clipShape(RoundedRectangle(cornerRadius: 10))
                                }
                            }

                            Text("目标远程目录")
                                .font(.caption.bold())
                                .foregroundStyle(StudioTheme.textPrimary)
                            TextField("/PinShotDocs", text: $remoteDir)
                                .textFieldStyle(.roundedBorder)
                                .font(.caption)

                            Button {
                                performUpload()
                            } label: {
                                if uploading {
                                    ProgressView().frame(maxWidth: .infinity)
                                } else {
                                    Label("立即上传至网盘", systemImage: "icloud.and.arrow.up")
                                        .font(.callout.bold())
                                        .frame(maxWidth: .infinity)
                                }
                            }
                            .disabled(uploading || selectedSource == nil)
                            .buttonStyle(.borderedProminent)
                        }
                        .padding(12)
                        .background(StudioTheme.card)
                        .clipShape(RoundedRectangle(cornerRadius: 12))
                    }
                }
                .padding(14)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("上传成品至网盘")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭", action: onClose)
                }
            }
        }
        .preferredColorScheme(.dark)
        .onAppear {
            if selectedSourceId.isEmpty, let def = selectedSource {
                selectedSourceId = def.id
                remoteDir = DocScannerAlgorithms.normalizeRemoteDir(def.rootPath)
            }
        }
        .sheet(item: $quickPresetTarget) { preset in
            QuickCloudSourceSheet(
                initialPreset: preset,
                onSave: { newSrc in
                    quickPresetTarget = nil
                    localAddedSources.removeAll { $0.id == newSrc.id }
                    localAddedSources.insert(newSrc, at: 0)
                    onSaveQuickSource(newSrc)
                    selectedSourceId = newSrc.id
                    remoteDir = DocScannerAlgorithms.normalizeRemoteDir(newSrc.rootPath)
                },
                onCancel: { quickPresetTarget = nil }
            )
        }
    }

    private func performUpload() {
        guard let src = selectedSource else { return }
        uploading = true
        let targetDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
        Task {
            let res = await DocScannerNativeEngine.uploadFileToCloudDrive(
                source: src,
                remoteDir: targetDir,
                fileName: draft.fileName,
                data: draft.data,
                mimeType: draft.mimeType
            )
            uploading = false
            switch res {
            case .success(let path):
                onNotify("上传网盘成功：\(path)")
                onClose()
            case .failure(let err):
                onNotify("上传失败：\(err.localizedDescription)")
            }
        }
    }
}

// MARK: - Pick Local Converted File or Any Local Document to Upload to Cloud

private struct LocalFilePickForCloudSheet: View {
    let convertedFiles: [ConvertedFileRecord]
    let targetDir: String
    let onPickData: (Data, String, String) -> Void
    let onCancel: () -> Void

    @State private var showAnyFileImporter: Bool = false

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(alignment: .leading, spacing: 12) {
                    Text("将上传至当前目录：\(targetDir)")
                        .font(.caption.monospaced())
                        .foregroundStyle(StudioTheme.brandText)

                    Button {
                        showAnyFileImporter = true
                    } label: {
                        Label("从本机「文件」挑选任意文档上传", systemImage: "folder")
                            .font(.caption.bold())
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)

                    if !convertedFiles.isEmpty {
                        Text("或选择本机已生成的成品文件")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.textPrimary)

                        ForEach(convertedFiles) { rec in
                            Button {
                                let u = URL(fileURLWithPath: rec.filePath)
                                if let d = try? Data(contentsOf: u) {
                                    onPickData(d, u.lastPathComponent, docHubMimeType(forExt: rec.format))
                                }
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(rec.title)
                                            .font(.caption.bold())
                                            .foregroundStyle(StudioTheme.textPrimary)
                                            .lineLimit(1)
                                        Text("\(rec.format.uppercased()) · \(docHubFormatBytes(rec.sizeBytes))")
                                            .font(.caption2)
                                            .foregroundStyle(StudioTheme.textMuted)
                                    }
                                    Spacer()
                                    Image(systemName: "arrow.up.circle.fill")
                                        .foregroundStyle(StudioTheme.brandText)
                                }
                                .padding(10)
                                .background(StudioTheme.elevated)
                                .clipShape(RoundedRectangle(cornerRadius: 10))
                            }
                        }
                    }
                }
                .padding(14)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("上传成品到网盘")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消", action: onCancel)
                }
            }
        }
        .preferredColorScheme(.dark)
        .fileImporter(
            isPresented: $showAnyFileImporter,
            allowedContentTypes: [.pdf, .plainText, .image, .data, .item],
            allowsMultipleSelection: false
        ) { result in
            if case .success(let urls) = result, let url = urls.first {
                let accessed = url.startAccessingSecurityScopedResource()
                defer {
                    if accessed {
                        url.stopAccessingSecurityScopedResource()
                    }
                }
                if let data = try? Data(contentsOf: url) {
                    onPickData(data, url.lastPathComponent, docHubMimeType(forExt: url.pathExtension))
                }
            }
        }
    }
}

// MARK: - Native Document Camera Scanner Wrapper (Graceful Simulator Fallback)

private struct DocumentCameraScannerSheet: UIViewControllerRepresentable {
    let onScanPages: ([UIImage]) -> Void
    let onCancel: () -> Void
    let onError: (String) -> Void

    static var isSupported: Bool {
        #if canImport(VisionKit)
        return VNDocumentCameraViewController.isSupported
        #else
        return false
        #endif
    }

    func makeCoordinator() -> Coordinator {
        Coordinator(onScanPages: onScanPages, onCancel: onCancel, onError: onError)
    }

    func makeUIViewController(context: Context) -> UIViewController {
        #if canImport(VisionKit)
        if VNDocumentCameraViewController.isSupported {
            let vc = VNDocumentCameraViewController()
            vc.delegate = context.coordinator
            return vc
        }
        #endif
        let fallback = UIViewController()
        fallback.view.backgroundColor = .systemBackground
        DispatchQueue.main.async {
            onError("当前设备不支持文档连拍相机")
        }
        return fallback
    }

    func updateUIViewController(_ uiViewController: UIViewController, context: Context) {}

    final class Coordinator: NSObject {
        let onScanPages: ([UIImage]) -> Void
        let onCancel: () -> Void
        let onError: (String) -> Void

        init(
            onScanPages: @escaping ([UIImage]) -> Void,
            onCancel: @escaping () -> Void,
            onError: @escaping (String) -> Void
        ) {
            self.onScanPages = onScanPages
            self.onCancel = onCancel
            self.onError = onError
        }
    }
}

#if canImport(VisionKit)
extension DocumentCameraScannerSheet.Coordinator: VNDocumentCameraViewControllerDelegate {
    func documentCameraViewController(
        _ controller: VNDocumentCameraViewController,
        didFinishWith scan: VNDocumentCameraScan
    ) {
        var imgs: [UIImage] = []
        for idx in 0..<scan.pageCount {
            imgs.append(scan.imageOfPage(at: idx))
        }
        onScanPages(imgs)
    }

    func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) {
        onCancel()
    }

    func documentCameraViewController(
        _ controller: VNDocumentCameraViewController,
        didFailWithError error: Error
    ) {
        onError(error.localizedDescription)
    }
}
#endif

// MARK: - Private Share Sheet Wrapper

private struct DocHubShareSheet: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }

    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}

// MARK: - v1.18 Side-by-Side Image <-> Text Click-Sync Proofreading Card (#16)

private struct ImageTextSyncProofreadCardV18: View {
    let sourceImage: UIImage
    @Binding var lines: [ProofreadSyncLineV18]
    @Binding var selectedId: String?
    let onTextEdited: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("图文点击联动校对（共 \(lines.count) 行）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Spacer()
                Text("点击左图框选或右侧行文本双向定位")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            }

            HStack(alignment: .top, spacing: 8) {
                syncImagePane
                    .frame(maxWidth: .infinity)
                syncLinesPane
                    .frame(maxWidth: .infinity)
            }
            .frame(height: 210)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var syncImagePane: some View {
        GeometryReader { geo in
            ZStack(alignment: .topLeading) {
                Image(uiImage: sourceImage)
                    .resizable()
                    .scaledToFit()
                    .frame(width: geo.size.width, height: geo.size.height)
                    .background(StudioTheme.stage)
                    .clipShape(RoundedRectangle(cornerRadius: 8))

                ForEach(lines.filter { $0.pageIndex == 0 }) { line in
                    let isSel = (selectedId == line.id)
                    let rx = CGFloat(max(0, min(1, line.left))) * geo.size.width
                    let ry = CGFloat(max(0, min(1, line.top))) * geo.size.height
                    let rw = max(16, CGFloat(max(0.02, line.right - line.left)) * geo.size.width)
                    let rh = max(12, CGFloat(max(0.02, line.bottom - line.top)) * geo.size.height)
                    Rectangle()
                        .stroke(isSel ? Color.yellow : StudioTheme.brandText.opacity(0.65), lineWidth: isSel ? 2.0 : 1.0)
                        .background(isSel ? Color.yellow.opacity(0.22) : Color.clear)
                        .frame(width: rw, height: rh)
                        .position(x: rx + rw * 0.5, y: ry + rh * 0.5)
                        .onTapGesture {
                            selectedId = line.id
                        }
                }
            }
        }
    }

    private var syncLinesPane: some View {
        ScrollViewReader { proxy in
            ScrollView(.vertical, showsIndicators: true) {
                VStack(spacing: 4) {
                    ForEach(lines.indices, id: \.self) { idx in
                        let item = lines[idx]
                        let isSel = (selectedId == item.id)
                        TextField("", text: Binding(
                            get: { idx < lines.count ? lines[idx].text : "" },
                            set: { newVal in
                                if idx < lines.count {
                                    lines[idx].text = newVal
                                    onTextEdited()
                                }
                            }
                        ))
                        .font(.caption2)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 5)
                        .background(isSel ? StudioTheme.brandPrimary.opacity(0.28) : StudioTheme.stage)
                        .overlay(
                            RoundedRectangle(cornerRadius: 6)
                                .stroke(isSel ? Color.yellow : StudioTheme.border, lineWidth: isSel ? 1.4 : 0.8)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                        .id(item.id)
                        .onTapGesture {
                            selectedId = item.id
                        }
                    }
                }
            }
            .onChange(of: selectedId) { newId in
                if let target = newId {
                    withAnimation(.easeInOut(duration: 0.2)) {
                        proxy.scrollTo(target, anchor: .center)
                    }
                }
            }
        }
    }
}
