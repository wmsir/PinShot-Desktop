import PhotosUI
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

private enum IosViewerSubMode {
    case single, gallery
}

private enum IosViewerActiveModal: String, Identifiable {
    case exifInfo, cutoutId, magicEraser, batchToolkit, duplicates, printSheet
    case annotate, photoEditor, ocr, qr, splitCompare
    var id: String { rawValue }
}

struct PhotoViewerWorkspaceView: View {
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var studio: StudioStore

    @Binding var selectedTab: Int
    @Binding var bannerMessage: String
    @Binding var standaloneMode: Bool

    @State private var subMode: IosViewerSubMode = .single
    @State private var albumItems: [PhotoViewerAlbumItem] = []
    @State private var openTabs: [PhotoViewerAlbumItem] = []
    @State private var activeItem: PhotoViewerAlbumItem? = nil
    @State private var favoriteKeys: Set<String> = Set(UserDefaults.standard.stringArray(forKey: "pinshot_viewer_favs_v1") ?? [])

    @State private var activeImage: UIImage? = nil
    @State private var activeExif: PhotoExifInfo = PhotoExifInfo()
    @State private var activeHistogram: PhotoHistogram? = nil
    @State private var loading: Bool = false

    // Animated GIF / Multi-page TIFF/ICO playback state
    @State private var animSeq: IosAnimatedSequence? = nil
    @State private var animPlaying: Bool = true
    @State private var animFrameIdx: Int = 0
    @State private var animSpeed: Double = 1.0

    // PDFKit multi-page state
    @State private var pdfPageCount: Int = 0
    @State private var pdfPageIdx: Int = 0

    // Interactive zoom, pan, rotate, flip, backdrop, slideshow, eyedropper
    @State private var zoomScale: CGFloat = 1.0
    @State private var lastZoomScale: CGFloat = 1.0
    @State private var panOffset: CGSize = .zero
    @State private var lastPanOffset: CGSize = .zero
    @State private var rotationDeg: Double = 0
    @State private var flipH: Bool = false
    @State private var backdrop: ViewerBackdropMode = .obsidian
    @State private var showFilmstrip: Bool = true
    @State private var chromeHidden: Bool = false
    @State private var slideshowActive: Bool = false
    @State private var slideshowSec: Int = 3
    @State private var eyedropperActive: Bool = false
    @State private var pickedColorText: String = ""

    // Gallery filters & multi-select
    @State private var searchQuery: String = ""
    @State private var albumFilter: String = "全部"
    @State private var sortField: ViewerSortField = .modified
    @State private var sortAsc: Bool = false
    @State private var favoritesOnly: Bool = false
    @State private var selectedKeys: Set<String> = []
    @State private var thumbs: [String: UIImage] = [:]

    // Pickers & Modal sheets
    @State private var showFileImporter: Bool = false
    @State private var activeModal: IosViewerActiveModal? = nil
    @State private var compareImages: [UIImage] = []
    @State private var dupClusters: [DuplicateCluster] = []
    @State private var dupScanning: Bool = false
    @State private var dupMaxHamming: Int = 6
    @State private var shareFileURL: URL? = nil

    private var filteredAlbum: [PhotoViewerAlbumItem] {
        PhotoViewerAlgorithms.sortAndFilterAlbum(
            items: albumItems,
            sortField: sortField,
            ascending: sortAsc,
            query: searchQuery,
            albumFilter: albumFilter,
            favoritesOnly: favoritesOnly,
            favoriteKeys: favoriteKeys
        )
    }

    private var displayedImage: UIImage? {
        if let seq = animSeq, !seq.frames.isEmpty {
            return seq.frames[max(0, min(seq.frames.count - 1, animFrameIdx))]
        }
        return activeImage
    }

    var body: some View {
        VStack(spacing: 0) {
            if !chromeHidden {
                topBar
                if openTabs.count > 1 && subMode == .single {
                    multiTabStrip
                }
            }

            if subMode == .gallery {
                galleryGridView
            } else {
                singleViewerStage
                if !chromeHidden && showFilmstrip && filteredAlbum.count > 1 {
                    filmstripBar
                }
                if !chromeHidden && displayedImage != nil {
                    actionDockBar
                }
            }
        }
        .background(StudioTheme.canvas)
        .task {
            consumePendingIncomingURL()
            if albumItems.isEmpty {
                let items = await PhotoViewerNativeEngine.fetchPhotosLibraryItems(limit: 240)
                albumItems = items
                if activeItem == nil, let first = items.first, studio.pendingIncomingViewerURL == nil {
                    openItem(first)
                }
            }
        }
        .onChange(of: studio.pendingIncomingViewerURL) { _ in
            consumePendingIncomingURL()
        }
        .task(id: "\(animPlaying)-\(animSpeed)-\(animSeq?.frames.count ?? 0)") {
            guard animPlaying, let seq = animSeq, seq.frames.count > 1 else { return }
            while !Task.isCancelled && animPlaying {
                let rawDelay = seq.delaysSec.indices.contains(animFrameIdx) ? seq.delaysSec[animFrameIdx] : 0.1
                let ns = UInt64(max(0.03, rawDelay / max(0.25, animSpeed)) * 1_000_000_000)
                try? await Task.sleep(nanoseconds: ns)
                guard !Task.isCancelled else { break }
                animFrameIdx = (animFrameIdx + 1) % seq.frames.count
            }
        }
        .task(id: "\(slideshowActive)-\(slideshowSec)") {
            guard slideshowActive, filteredAlbum.count > 1 else { return }
            while !Task.isCancelled && slideshowActive {
                try? await Task.sleep(nanoseconds: UInt64(max(1, slideshowSec)) * 1_000_000_000)
                guard !Task.isCancelled && slideshowActive else { break }
                stepSibling(1)
            }
        }
        .fileImporter(
            isPresented: $showFileImporter,
            allowedContentTypes: [.image, .pdf],
            allowsMultipleSelection: false
        ) { res in
            if case .success(let urls) = res, let url = urls.first {
                importLocalFileURL(url)
            }
        }
        .fullScreenCover(item: $activeModal) { modal in
            modalContent(for: modal)
        }
        .sheet(isPresented: Binding(get: { shareFileURL != nil }, set: { if !$0 { shareFileURL = nil } })) {
            if let u = shareFileURL {
                ViewerShareActivitySheet(url: u)
            }
        }
    }

    // MARK: - Top Header & Multi-Tab Bar

    private var topBar: some View {
        HStack(spacing: 8) {
            if standaloneMode {
                Button("主工作台") {
                    standaloneMode = false
                    selectedTab = 0
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(activeItem?.displayName ?? "瞬贴极速看图")
                    .font(.subheadline.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                    .lineLimit(1)
                Text(headerSubtitle)
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
                    .lineLimit(1)
            }
            Spacer()
            Picker("", selection: $subMode) {
                Text("看图").tag(IosViewerSubMode.single)
                Text("图库").tag(IosViewerSubMode.gallery)
            }
            .pickerStyle(.segmented)
            .frame(width: 112)
            Button("打开") { showFileImporter = true }
                .buttonStyle(.borderedProminent)
                .controlSize(.mini)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(StudioTheme.card)
    }

    private var headerSubtitle: String {
        guard let item = activeItem else {
            return "全格式看图 · 动图拆帧 · PDF 阅读 · 抠图证件照 · 批量处理"
        }
        var parts = [item.formatLabel]
        if pdfPageCount > 0 {
            parts.append("第 \(pdfPageIdx + 1)/\(pdfPageCount) 页")
        } else if let img = displayedImage {
            parts.append("\(Int(img.size.width))×\(Int(img.size.height))")
        }
        if let seq = animSeq {
            parts.append("多帧 \(seq.frames.count)")
        }
        return parts.joined(separator: " · ")
    }

    private var multiTabStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(openTabs) { tab in
                    let isCur = tab.sourceKey == activeItem?.sourceKey
                    HStack(spacing: 4) {
                        Text(tab.displayName)
                            .font(.caption2)
                            .foregroundStyle(isCur ? Color.white : StudioTheme.textMuted)
                            .lineLimit(1)
                            .frame(maxWidth: 96)
                        Button {
                            openTabs.removeAll { $0.sourceKey == tab.sourceKey }
                            if isCur, let last = openTabs.last {
                                openItem(last)
                            }
                        } label: {
                            Image(systemName: "xmark")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(StudioTheme.textMuted)
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 5)
                    .background(isCur ? StudioTheme.brandPrimary.opacity(0.28) : StudioTheme.elevated)
                    .overlay(
                        RoundedRectangle(cornerRadius: 7)
                            .stroke(isCur ? StudioTheme.brandText : StudioTheme.border, lineWidth: 1)
                    )
                    .clipShape(RoundedRectangle(cornerRadius: 7))
                    .onTapGesture { openItem(tab) }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
        }
        .background(StudioTheme.stage)
    }

    // MARK: - Single Photo / GIF / PDF Stage

    private var backdropColor: Color {
        switch backdrop {
        case .obsidian: return Color(red: 14/255, green: 17/255, blue: 23/255)
        case .neutral: return Color(red: 43/255, green: 48/255, blue: 59/255)
        case .light: return Color(red: 243/255, green: 245/255, blue: 248/255)
        case .checker: return Color(red: 31/255, green: 41/255, blue: 55/255)
        }
    }

    private var singleViewerStage: some View {
        GeometryReader { geo in
            ZStack {
                backdropColor

                if loading {
                    ProgressView("正在高速解码…")
                        .foregroundStyle(StudioTheme.textMuted)
                } else if let img = displayedImage {
                    Image(uiImage: img)
                        .resizable()
                        .aspectRatio(contentMode: .fit)
                        .scaleEffect(x: zoomScale * (flipH ? -1 : 1), y: zoomScale)
                        .rotationEffect(.degrees(rotationDeg))
                        .offset(panOffset)
                        .frame(width: geo.size.width, height: geo.size.height)
                        .contentShape(Rectangle())
                        .gesture(
                            MagnificationGesture()
                                .onChanged { val in
                                    zoomScale = max(1.0, min(12.0, lastZoomScale * val))
                                }
                                .onEnded { _ in
                                    lastZoomScale = zoomScale
                                    if zoomScale <= 1.02 {
                                        zoomScale = 1.0; lastZoomScale = 1.0
                                        panOffset = .zero; lastPanOffset = .zero
                                    }
                                }
                        )
                        .simultaneousGesture(
                            DragGesture(minimumDistance: 6)
                                .onChanged { g in
                                    guard !eyedropperActive else { return }
                                    if zoomScale > 1.05 {
                                        let maxX = geo.size.width * (zoomScale - 1) * 0.55
                                        let maxY = geo.size.height * (zoomScale - 1) * 0.55
                                        panOffset = CGSize(
                                            width: max(-maxX, min(maxX, lastPanOffset.width + g.translation.width)),
                                            height: max(-maxY, min(maxY, lastPanOffset.height + g.translation.height))
                                        )
                                    }
                                }
                                .onEnded { g in
                                    if zoomScale > 1.05 {
                                        lastPanOffset = panOffset
                                    } else if abs(g.translation.width) > 65 {
                                        stepSibling(g.translation.width < 0 ? 1 : -1)
                                    }
                                }
                        )
                        .onTapGesture(count: 2) {
                            if zoomScale > 1.15 {
                                zoomScale = 1; lastZoomScale = 1
                                panOffset = .zero; lastPanOffset = .zero
                            } else {
                                zoomScale = 2.6; lastZoomScale = 2.6
                            }
                        }
                        .onTapGesture {
                            if eyedropperActive {
                                let info = StudioImageEngine.samplePixelColor(in: img, normX: 0.5, normY: 0.5)
                                pickedColorText = "\(info.hex) · \(info.rgb)"
                                UIPasteboard.general.string = info.hex
                                bannerMessage = "已复制中心取色 \(info.hex)"
                            } else {
                                chromeHidden.toggle()
                            }
                        }

                    // Eagle-Eye Minimap
                    let mm = PhotoViewerAlgorithms.computeMinimapViewport(
                        scale: Double(zoomScale),
                        offsetX: Double(panOffset.width),
                        offsetY: Double(panOffset.height),
                        stageW: Double(geo.size.width),
                        stageH: Double(geo.size.height)
                    )
                    if mm.visible && !chromeHidden {
                        VStack {
                            Spacer()
                            HStack {
                                Spacer()
                                ZStack(alignment: .topLeading) {
                                    Image(uiImage: img)
                                        .resizable()
                                        .aspectRatio(contentMode: .fill)
                                        .frame(width: 96, height: 70)
                                        .clipped()
                                    Rectangle()
                                        .stroke(Color.cyan, lineWidth: 2)
                                        .frame(width: max(8, 96 * mm.w), height: max(8, 70 * mm.h))
                                        .offset(x: 96 * mm.x, y: 70 * mm.y)
                                }
                                .frame(width: 96, height: 70)
                                .clipShape(RoundedRectangle(cornerRadius: 8))
                                .overlay(RoundedRectangle(cornerRadius: 8).stroke(StudioTheme.border, lineWidth: 1))
                                .padding(12)
                            }
                        }
                    }
                } else {
                    VStack(spacing: 12) {
                        Image(systemName: "photo.on.rectangle.angled")
                            .font(.system(size: 38))
                            .foregroundStyle(StudioTheme.brandText)
                        Text("瞬贴极速看图")
                            .font(.headline)
                            .foregroundStyle(StudioTheme.textPrimary)
                        Text("支持 60+ 图片格式、动图逐帧播放与拆解、PDF 多页阅读、智能抠图证件照、魔法消除笔、相似图清理、创意宫格拼图与多页 AirPrint 打印")
                            .font(.caption)
                            .foregroundStyle(StudioTheme.textMuted)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 28)
                        HStack(spacing: 10) {
                            Button("打开图片 / PDF") { showFileImporter = true }
                                .buttonStyle(.borderedProminent)
                            Button("浏览相册图库") { subMode = .gallery }
                                .buttonStyle(.bordered)
                        }
                    }
                }

                // GIF / Multi-Page Frame Stepper Overlay
                if let seq = animSeq, !chromeHidden {
                    VStack {
                        Spacer()
                        HStack(spacing: 8) {
                            Button(animPlaying ? "暂停" : "播放") { animPlaying.toggle() }
                            Button("上一帧") {
                                animPlaying = false
                                animFrameIdx = (animFrameIdx - 1 + seq.frames.count) % seq.frames.count
                            }
                            Text("\(animFrameIdx + 1)/\(seq.frames.count)")
                                .font(.caption2.monospacedDigit())
                            Button("下一帧") {
                                animPlaying = false
                                animFrameIdx = (animFrameIdx + 1) % seq.frames.count
                            }
                            Button(String(format: "%.1fx", animSpeed)) {
                                animSpeed = animSpeed >= 2.0 ? 0.5 : (animSpeed + 0.5)
                            }
                            Button("存帧") {
                                let frame = seq.frames[animFrameIdx]
                                Task {
                                    let res = await StudioImageEngine.saveImageToPhotos(frame)
                                    bannerMessage = (try? res.get()) != nil ? "已保存当前帧到相册" : "保存失败"
                                }
                            }
                            Button("拆全帧") {
                                Task {
                                    let saved = await PhotoViewerNativeEngine.extractAllAnimationFramesToPhotos(sequence: seq)
                                    bannerMessage = saved > 0 ? "已导出全部 \(saved) 帧高清 PNG 到相册" : "拆帧保存失败"
                                }
                            }
                        }
                        .font(.caption2)
                        .foregroundStyle(.white)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Color.black.opacity(0.76))
                        .clipShape(Capsule())
                        .padding(.bottom, 10)
                    }
                }

                // PDF Multi-Page Stepper Overlay
                if pdfPageCount > 0 && !chromeHidden {
                    VStack {
                        Spacer()
                        HStack(spacing: 10) {
                            Button("上一页") { jumpPdfPage(pdfPageIdx - 1) }.disabled(pdfPageIdx <= 0)
                            Text("PDF \(pdfPageIdx + 1) / \(pdfPageCount)")
                                .font(.caption2.monospacedDigit())
                            Button("下一页") { jumpPdfPage(pdfPageIdx + 1) }.disabled(pdfPageIdx >= pdfPageCount - 1)
                            Button("转存PNG") {
                                guard let img = displayedImage else { return }
                                Task {
                                    let res = await StudioImageEngine.saveImageToPhotos(img)
                                    bannerMessage = (try? res.get()) != nil ? "已保存 PDF 当前页到相册" : "保存失败"
                                }
                            }
                        }
                        .font(.caption2)
                        .foregroundStyle(.white)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Color.black.opacity(0.76))
                        .clipShape(Capsule())
                        .padding(.bottom, 10)
                    }
                }

                // Eyedropper / Slideshow Top Pill
                if eyedropperActive || slideshowActive {
                    VStack {
                        HStack(spacing: 10) {
                            if slideshowActive {
                                Text("幻灯片放映中 (\(slideshowSec)s)")
                                    .foregroundStyle(StudioTheme.success)
                                Button("调速") { slideshowSec = slideshowSec >= 5 ? 2 : slideshowSec + 1 }
                                Button("停止") { slideshowActive = false }.foregroundStyle(StudioTheme.danger)
                            } else {
                                Text(pickedColorText.isEmpty ? "轻点画面采样中心色值并复制 HEX" : "已复制：\(pickedColorText)")
                                    .foregroundStyle(StudioTheme.brandText)
                            }
                        }
                        .font(.caption2)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Color.black.opacity(0.8))
                        .clipShape(Capsule())
                        .padding(.top, 10)
                        Spacer()
                    }
                }
            }
            .clipped()
        }
    }

    // MARK: - Filmstrip & Action Dock

    private var filmstripBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(filteredAlbum.prefix(80)) { item in
                    let isCur = item.sourceKey == activeItem?.sourceKey
                    Group {
                        if let t = thumbs[item.sourceKey] {
                            Image(uiImage: t).resizable().aspectRatio(contentMode: .fill)
                        } else {
                            StudioTheme.elevated
                                .task {
                                    if let loaded = await PhotoViewerNativeEngine.loadThumbnail(for: item, targetSize: CGSize(width: 120, height: 120)) {
                                        thumbs[item.sourceKey] = loaded
                                    }
                                }
                        }
                    }
                    .frame(width: 48, height: 48)
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                    .overlay(
                        RoundedRectangle(cornerRadius: 6)
                            .stroke(isCur ? StudioTheme.brandText : StudioTheme.border, lineWidth: isCur ? 2 : 1)
                    )
                    .onTapGesture { openItem(item) }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
        }
        .background(StudioTheme.stage)
    }

    private var actionDockBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                if filteredAlbum.count > 1 {
                    dockChip("上一张") { stepSibling(-1) }
                    dockChip("下一张") { stepSibling(1) }
                }
                dockChip("旋转") { rotationDeg = (rotationDeg + 90).truncatingRemainder(dividingBy: 360) }
                dockChip("镜像") { flipH.toggle() }
                dockChip("背景:\(backdrop.label.prefix(2))") {
                    let all = ViewerBackdropMode.allCases
                    if let idx = all.firstIndex(of: backdrop) {
                        backdrop = all[(idx + 1) % all.count]
                    }
                }
                if let key = activeItem?.sourceKey {
                    let starred = favoriteKeys.contains(key)
                    dockChip(starred ? "★已藏" : "☆收藏", active: starred) { toggleFavorite(key) }
                }
                dockChip("抠图证件照") { activeModal = .cutoutId }
                dockChip("消除笔") { activeModal = .magicEraser }
                dockChip("调色精修") { activeModal = .photoEditor }
                dockChip("标注重绘") { activeModal = .annotate }
                dockChip("批量/拼图/GIF") {
                    if selectedKeys.isEmpty {
                        selectedKeys = Set(([activeItem?.sourceKey].compactMap { $0 }) + filteredAlbum.prefix(6).map(\.sourceKey))
                    }
                    activeModal = .batchToolkit
                }
                dockChip("相似去重") {
                    activeModal = .duplicates
                    dupScanning = true
                    Task {
                        dupClusters = await PhotoViewerNativeEngine.scanDuplicates(items: filteredAlbum, maxHamming: dupMaxHamming)
                        dupScanning = false
                    }
                }
                dockChip("属性/EXIF") { activeModal = .exifInfo }
                dockChip("取色", active: eyedropperActive) { eyedropperActive.toggle() }
                dockChip("幻灯片", active: slideshowActive) { slideshowActive.toggle() }
                dockChip("识字OCR") { activeModal = .ocr }
                dockChip("扫码") { activeModal = .qr }
                dockChip("打印") { activeModal = .printSheet }
                dockChip("分享") {
                    if let img = displayedImage, let url = studio.writeImageFile(img, prefix: "share") {
                        shareFileURL = url
                    }
                }
                dockChip(showFilmstrip ? "藏胶片" : "显胶片") { showFilmstrip.toggle() }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
        }
        .background(StudioTheme.card)
    }

    private func dockChip(_ label: String, active: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(label)
                .font(.caption2.weight(.medium))
                .foregroundStyle(active ? Color.white : StudioTheme.textPrimary)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(active ? StudioTheme.brandPrimary.opacity(0.32) : StudioTheme.elevated)
                .overlay(RoundedRectangle(cornerRadius: 8).stroke(active ? StudioTheme.brandText : StudioTheme.border, lineWidth: 1))
                .clipShape(RoundedRectangle(cornerRadius: 8))
        }
        .buttonStyle(.plain)
    }

    // MARK: - Album Gallery Grid View

    private var galleryGridView: some View {
        VStack(spacing: 8) {
            HStack(spacing: 8) {
                TextField("搜索文件名 / 格式…", text: $searchQuery)
                    .textFieldStyle(.roundedBorder)
                Button(favoritesOnly ? "★ 仅收藏" : "☆ 收藏") { favoritesOnly.toggle() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
            }
            .padding(.horizontal, 10)
            .padding(.top, 8)

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(ViewerSortField.allCases, id: \.self) { sf in
                        Button("\(sf.label)\(sortField == sf ? (sortAsc ? "↑" : "↓") : "")") {
                            if sortField == sf { sortAsc.toggle() } else { sortField = sf }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                    Button("相似去重") {
                        activeModal = .duplicates
                        dupScanning = true
                        Task {
                            dupClusters = await PhotoViewerNativeEngine.scanDuplicates(items: filteredAlbum, maxHamming: dupMaxHamming)
                            dupScanning = false
                        }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                    Button("批量/拼图/GIF(\(selectedKeys.count))") {
                        if selectedKeys.isEmpty {
                            selectedKeys = Set(filteredAlbum.prefix(9).map(\.sourceKey))
                        }
                        activeModal = .batchToolkit
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.mini)
                    if selectedKeys.count == 2 {
                        Button("双图对比") {
                            Task {
                                let pair = filteredAlbum.filter { selectedKeys.contains($0.sourceKey) }.prefix(2)
                                var loaded: [UIImage] = []
                                for it in pair {
                                    if let d = await PhotoViewerNativeEngine.loadRawData(for: it),
                                       let img = PhotoViewerNativeEngine.decodeDownsampledImage(data: d, maxPixel: 1600) {
                                        loaded.append(img)
                                    }
                                }
                                if loaded.count == 2 {
                                    compareImages = loaded
                                    activeModal = .splitCompare
                                }
                            }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                }
                .padding(.horizontal, 10)
            }

            if filteredAlbum.isEmpty {
                Spacer()
                VStack(spacing: 10) {
                    Text("暂未载入相册图片")
                        .foregroundStyle(StudioTheme.textMuted)
                    HStack(spacing: 10) {
                        Button("扫描系统相册") {
                            Task { albumItems = await PhotoViewerNativeEngine.fetchPhotosLibraryItems(limit: 240) }
                        }
                        .buttonStyle(.borderedProminent)
                        Button("打开本地文件") { showFileImporter = true }
                            .buttonStyle(.bordered)
                    }
                }
                Spacer()
            } else {
                ScrollView {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 6)], spacing: 6) {
                        ForEach(filteredAlbum) { item in
                            let isSel = selectedKeys.contains(item.sourceKey)
                            let isFav = favoriteKeys.contains(item.sourceKey)
                            ZStack(alignment: .bottom) {
                                Group {
                                    if let t = thumbs[item.sourceKey] {
                                        Image(uiImage: t).resizable().aspectRatio(contentMode: .fill)
                                    } else {
                                        StudioTheme.elevated
                                            .task {
                                                if let loaded = await PhotoViewerNativeEngine.loadThumbnail(for: item) {
                                                    thumbs[item.sourceKey] = loaded
                                                }
                                            }
                                    }
                                }
                                .frame(height: 112)
                                .clipped()

                                VStack {
                                    HStack {
                                        Button {
                                            if isSel { selectedKeys.remove(item.sourceKey) } else { selectedKeys.insert(item.sourceKey) }
                                        } label: {
                                            Text(isSel ? "✓" : "+")
                                                .font(.caption2.bold())
                                                .foregroundStyle(.white)
                                                .frame(width: 22, height: 22)
                                                .background(isSel ? StudioTheme.brandPrimary : Color.black.opacity(0.55))
                                                .clipShape(Circle())
                                        }
                                        Spacer()
                                        Button { toggleFavorite(item.sourceKey) } label: {
                                            Image(systemName: isFav ? "star.fill" : "star")
                                                .font(.caption)
                                                .foregroundStyle(isFav ? Color.yellow : Color.white.opacity(0.78))
                                        }
                                    }
                                    .padding(4)
                                    Spacer()
                                }

                                Text("\(item.formatLabel) · \(item.displayName)")
                                    .font(.system(size: 9))
                                    .foregroundStyle(.white)
                                    .lineLimit(1)
                                    .frame(maxWidth: .infinity)
                                    .padding(.horizontal, 4)
                                    .padding(.vertical, 2)
                                    .background(Color.black.opacity(0.65))
                            }
                            .frame(height: 112)
                            .clipShape(RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).stroke(isSel ? Color.cyan : StudioTheme.border, lineWidth: isSel ? 2 : 1))
                            .onTapGesture { openItem(item) }
                        }
                    }
                    .padding(10)
                }
            }
        }
    }

    // MARK: - Modal Sheets

    @ViewBuilder
    private func modalContent(for modal: IosViewerActiveModal) -> some View {
        switch modal {
        case .exifInfo, .cutoutId, .magicEraser, .batchToolkit, .duplicates, .printSheet:
            viewerToolModalContent(for: modal)
        case .annotate, .photoEditor, .ocr, .qr, .splitCompare:
            studioHandoffModalContent(for: modal)
        }
    }

    @ViewBuilder
    private func viewerToolModalContent(for modal: IosViewerActiveModal) -> some View {
        switch modal {
        case .exifInfo:
            IosExifInfoSheet(
                activeItem: activeItem,
                histogram: activeHistogram,
                summaryText: activeItem.map { PhotoViewerAlgorithms.formatExifSummary(item: $0, exif: activeExif) } ?? "",
                displayedImage: displayedImage,
                onNotify: { bannerMessage = $0 },
                onClose: { activeModal = nil }
            )

        case .cutoutId:
            if let img = displayedImage {
                IosCutoutIdPhotoSheet(
                    sourceImage: img,
                    onApply: { updated in
                        activeImage = updated
                        activeModal = nil
                        bannerMessage = "已应用智能抠图 / 证件照换底"
                    },
                    onSaveToPhotos: { updated in
                        Task {
                            let res = await StudioImageEngine.saveImageToPhotos(updated)
                            bannerMessage = (try? res.get()) != nil ? "证件照 / 抠图成品已保存至相册" : "保存失败"
                            activeModal = nil
                        }
                    }
                )
            }

        case .magicEraser:
            if let img = displayedImage {
                IosMagicEraserSheet(sourceImage: img) { healed in
                    activeImage = healed
                    activeModal = nil
                    bannerMessage = "消除笔处理完成，可点「分享」或保存"
                }
            }

        case .batchToolkit:
            let targets = filteredAlbum.filter { selectedKeys.contains($0.sourceKey) }
            IosBatchToolkitSheet(
                items: targets.isEmpty ? [activeItem].compactMap { $0 } : targets,
                onFinished: { msg in
                    activeModal = nil
                    bannerMessage = msg
                }
            )

        case .duplicates:
            IosDuplicatesModalSheet(
                scanning: dupScanning,
                clusters: dupClusters,
                maxHamming: $dupMaxHamming,
                onRescan: { threshold in
                    dupScanning = true
                    Task {
                        dupClusters = await PhotoViewerNativeEngine.scanDuplicates(items: filteredAlbum, maxHamming: threshold)
                        dupScanning = false
                    }
                },
                onDeleteSelected: { probes in
                    let lookup = Dictionary(albumItems.map { ($0.sourceKey, $0) }, uniquingKeysWith: { first, _ in first })
                    Task {
                        let removed = await PhotoViewerNativeEngine.deleteDuplicateProbes(probes, itemsByKey: lookup)
                        bannerMessage = removed > 0 ? "已清理 \(removed) 张重复照片" : "未删除照片或已取消操作"
                        albumItems = await PhotoViewerNativeEngine.fetchPhotosLibraryItems(limit: 240)
                        activeModal = nil
                    }
                },
                onPickSourceKey: { key in
                    if let found = filteredAlbum.first(where: { $0.sourceKey == key }) {
                        openItem(found)
                        activeModal = nil
                    }
                },
                onClose: { activeModal = nil }
            )

        case .printSheet:
            IosMultiUpPrintSheet(image: displayedImage) { activeModal = nil }

        default:
            EmptyView()
        }
    }

    @ViewBuilder
    private func studioHandoffModalContent(for modal: IosViewerActiveModal) -> some View {
        switch modal {
        case .annotate:
            if let img = displayedImage {
                AnnotationStudioSheetView(
                    baseImage: img,
                    initialAnnotations: [],
                    baseImagePath: studio.writeImageFile(img, prefix: "v_ann")?.path ?? "",
                    onRequirePro: { msg in bannerMessage = msg; activeModal = nil; standaloneMode = false; selectedTab = 4 },
                    onNotify: { bannerMessage = $0 },
                    onSwitchSheet: { _, _ in activeModal = nil }
                )
            }

        case .photoEditor:
            if let img = displayedImage {
                PhotoEditorStudioSheetView(sourceImage: img, onNotify: { bannerMessage = $0 })
            }

        case .ocr:
            if let img = displayedImage {
                OcrAndTranslateStudioSheetView(
                    image: img,
                    onOpenRedactions: { _ in activeModal = nil },
                    onNotify: { bannerMessage = $0 }
                )
            }

        case .qr:
            if let img = displayedImage {
                QrScannerStudioSheetView(image: img, onNotify: { bannerMessage = $0 })
            }

        case .splitCompare:
            MultiToolStudioSheetView(
                sheet: .splitCompare,
                images: compareImages,
                videoURL: nil,
                onNotify: { bannerMessage = $0 }
            )

        default:
            EmptyView()
        }
    }

    // MARK: - Actions

    private func toggleFavorite(_ key: String) {
        if favoriteKeys.contains(key) { favoriteKeys.remove(key) } else { favoriteKeys.insert(key) }
        UserDefaults.standard.set(Array(favoriteKeys), forKey: "pinshot_viewer_favs_v1")
        bannerMessage = favoriteKeys.contains(key) ? "已加入收藏夹" : "已取消收藏"
    }

    private func resetTransform() {
        zoomScale = 1; lastZoomScale = 1
        panOffset = .zero; lastPanOffset = .zero
        rotationDeg = 0; flipH = false; pickedColorText = ""
    }

    private func consumePendingIncomingURL() {
        guard let url = studio.pendingIncomingViewerURL else { return }
        studio.pendingIncomingViewerURL = nil
        importLocalFileURL(url)
    }

    private func importLocalFileURL(_ url: URL) {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }
        let ext = url.pathExtension.lowercased()
        let isPdf = ext == "pdf"
        let fname = url.lastPathComponent.isEmpty ? (isPdf ? "document.pdf" : "image.jpg") : url.lastPathComponent
        let dest: URL
        if url.path.hasPrefix(studio.exportsDir.path) && FileManager.default.fileExists(atPath: url.path) {
            dest = url
        } else {
            let copied = studio.exportsDir.appendingPathComponent("viewer_\(UUID().uuidString.prefix(6))_\(fname)")
            try? FileManager.default.copyItem(at: url, to: copied)
            dest = copied
        }
        let size = (try? FileManager.default.attributesOfItem(atPath: dest.path)[.size] as? Int64) ?? 0
        let item = PhotoViewerAlbumItem(
            id: "file_\(UUID().uuidString.prefix(8))",
            sourceKey: dest.path,
            displayName: fname,
            albumName: "本地文件",
            formatLabel: ext.isEmpty ? "IMG" : ext.uppercased(),
            sizeBytes: size,
            modifiedSec: Int64(Date().timeIntervalSince1970),
            isPdf: isPdf,
            isPhotosAsset: false
        )
        openItem(item)
    }

    private func openItem(_ item: PhotoViewerAlbumItem) {
        activeItem = item
        if !openTabs.contains(where: { $0.sourceKey == item.sourceKey }) {
            openTabs.append(item)
            if openTabs.count > 12 { openTabs.removeFirst() }
        }
        subMode = .single
        resetTransform()
        animSeq = nil; animFrameIdx = 0; animPlaying = true
        pdfPageCount = 0; pdfPageIdx = 0
        activeExif = PhotoExifInfo(); activeHistogram = nil
        loading = true

        Task {
            if item.isPdf {
                let url = URL(fileURLWithPath: item.sourceKey)
                let cnt = PhotoViewerNativeEngine.getPdfPageCount(url: url)
                pdfPageCount = max(1, cnt)
                activeImage = PhotoViewerNativeEngine.renderPdfPage(url: url, pageIndex: 0)
                loading = false
            } else if let raw = await PhotoViewerNativeEngine.loadRawData(for: item) {
                let decoded = PhotoViewerNativeEngine.decodeDownsampledImage(data: raw, maxPixel: 2400)
                let exif = PhotoViewerNativeEngine.readExifMetadata(from: raw)
                let seq = PhotoViewerNativeEngine.decodeAnimatedOrMultiPageFrames(from: raw)
                var hist: PhotoHistogram? = nil
                if let small = PhotoViewerNativeEngine.decodeDownsampledImage(data: raw, maxPixel: 360),
                   let (rgba, w, h) = StudioImageEngine.rgbaData(from: small) {
                    hist = PhotoViewerAlgorithms.computeHistogram(rgba: rgba, width: w, height: h)
                }
                activeImage = decoded
                activeExif = exif
                animSeq = seq
                activeHistogram = hist
                loading = false
            } else {
                loading = false
                bannerMessage = "无法加载该图片文件"
            }
        }
    }

    private func jumpPdfPage(_ idx: Int) {
        guard let item = activeItem, pdfPageCount > 0 else { return }
        let clamped = max(0, min(pdfPageCount - 1, idx))
        pdfPageIdx = clamped
        let url = URL(fileURLWithPath: item.sourceKey)
        if let img = PhotoViewerNativeEngine.renderPdfPage(url: url, pageIndex: clamped) {
            activeImage = img
            resetTransform()
        }
    }

    private func stepSibling(_ delta: Int) {
        guard !filteredAlbum.isEmpty else { return }
        let cur = filteredAlbum.firstIndex(where: { $0.sourceKey == activeItem?.sourceKey }) ?? 0
        let next = ((cur + delta) % filteredAlbum.count + filteredAlbum.count) % filteredAlbum.count
        openItem(filteredAlbum[next])
    }
}

// MARK: - Sub-Sheets: EXIF Info, Smart Cutout / ID Photo, Magic Eraser, Batch Toolkit, Multi-Up AirPrint

private struct IosExifInfoSheet: View {
    let activeItem: PhotoViewerAlbumItem?
    let histogram: PhotoHistogram?
    let summaryText: String
    let displayedImage: UIImage?
    let onNotify: (String) -> Void
    let onClose: () -> Void

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(alignment: .leading, spacing: 12) {
                    if let h = histogram {
                        Canvas { ctx, sz in
                            let bw = sz.width / 256.0
                            let denom = CGFloat(max(1, h.maxCount))
                            for i in 0..<256 {
                                let x = CGFloat(i) * bw
                                let lh = (CGFloat(h.luma[i]) / denom) * sz.height
                                let rh = (CGFloat(h.r[i]) / denom) * sz.height
                                let gh = (CGFloat(h.g[i]) / denom) * sz.height
                                let bh = (CGFloat(h.b[i]) / denom) * sz.height
                                ctx.fill(Path(CGRect(x: x, y: sz.height - lh, width: max(1, bw), height: lh)), with: .color(.white.opacity(0.35)))
                                ctx.fill(Path(CGRect(x: x, y: sz.height - rh, width: max(1, bw), height: rh)), with: .color(.red.opacity(0.45)))
                                ctx.fill(Path(CGRect(x: x, y: sz.height - gh, width: max(1, bw), height: gh)), with: .color(.green.opacity(0.45)))
                                ctx.fill(Path(CGRect(x: x, y: sz.height - bh, width: max(1, bw), height: bh)), with: .color(.blue.opacity(0.45)))
                            }
                        }
                        .frame(height: 90)
                        .background(StudioTheme.stage)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                    }
                    if !summaryText.isEmpty {
                        Text(summaryText)
                            .font(.caption.monospaced())
                            .foregroundStyle(StudioTheme.textPrimary)
                    }
                    Button("一键无损清除 EXIF / GPS 隐私另存") {
                        Task {
                            let res = await PhotoViewerNativeEngine.exportLosslessExifStrippedToPhotos(
                                item: activeItem,
                                fallbackImage: displayedImage
                            )
                            if res.saved {
                                onNotify(res.lossless ? "已无损剥离 EXIF/GPS 隐私并保存原画质照片" : "已导出清除 EXIF 隐私的纯净图片")
                            } else {
                                onNotify("隐私去 EXIF 导出失败")
                            }
                            onClose()
                        }
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding()
            }
            .background(StudioTheme.canvas)
            .navigationTitle("图片属性 · EXIF · 直方图")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭", action: onClose)
                }
            }
        }
    }
}

private struct IosDuplicatesModalSheet: View {
    let scanning: Bool
    let clusters: [DuplicateCluster]
    @Binding var maxHamming: Int
    let onRescan: (Int) -> Void
    let onDeleteSelected: ([DuplicateProbe]) -> Void
    let onPickSourceKey: (String) -> Void
    let onClose: () -> Void

    @State private var selectedKeys: Set<String> = []

    private var reclaimableBytes: Int64 {
        PhotoViewerAlgorithms.computeDuplicateReclaimableBytes(clusters: clusters)
    }

    var body: some View {
        NavigationStack {
            List {
                Section("相似度灵敏度") {
                    Picker("灵敏度", selection: $maxHamming) {
                        Text("严格相似").tag(3)
                        Text("标准检测").tag(6)
                        Text("宽松相似").tag(10)
                    }
                    .pickerStyle(.segmented)
                    .onChange(of: maxHamming) { nextVal in
                        selectedKeys.removeAll()
                        onRescan(nextVal)
                    }
                }
                if scanning {
                    HStack { ProgressView(); Text("正在离线比对相册视觉指纹…") }
                } else if clusters.isEmpty {
                    Text("未发现重复或高度相似照片。")
                } else {
                    Section {
                        HStack {
                            Text("发现 \(clusters.count) 组 · 预计可释放 \(PhotoViewerAlgorithms.formatFileSize(reclaimableBytes))")
                                .font(.caption)
                                .foregroundStyle(StudioTheme.success)
                            Spacer()
                            Button("全选冗余") {
                                var next: Set<String> = []
                                for cl in clusters {
                                    for pos in 1..<cl.items.count {
                                        next.insert(cl.items[pos].sourceKey)
                                    }
                                }
                                selectedKeys = next
                            }
                            .font(.caption)
                        }
                    }
                    ForEach(Array(clusters.enumerated()), id: \.element.id) { idx, cl in
                        Section("第 \(idx + 1) 组 · \(cl.exactMatch ? "完全相同" : "相似度 \(cl.similarityPct)%")") {
                            ForEach(Array(cl.items.enumerated()), id: \.element.id) { pos, item in
                                let isSelected = selectedKeys.contains(item.sourceKey)
                                Button {
                                    if pos == 0 {
                                        onPickSourceKey(item.sourceKey)
                                    } else if isSelected {
                                        selectedKeys.remove(item.sourceKey)
                                    } else {
                                        selectedKeys.insert(item.sourceKey)
                                    }
                                } label: {
                                    HStack {
                                        Text("\(pos == 0 ? "[推荐保留] " : (isSelected ? "[已选清理] " : "[可清理] "))\(item.displayName)")
                                            .foregroundStyle(
                                                pos == 0
                                                    ? StudioTheme.success
                                                    : (isSelected ? StudioTheme.danger : StudioTheme.textPrimary)
                                            )
                                        Spacer()
                                        Text("\(item.width)×\(item.height)")
                                            .font(.caption2.monospacedDigit())
                                            .foregroundStyle(StudioTheme.textMuted)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle("相似与重复照片清理")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("完成", action: onClose)
                }
                if !selectedKeys.isEmpty {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("清理(\(selectedKeys.count))") {
                            let allProbes = clusters.flatMap(\.items).filter { selectedKeys.contains($0.sourceKey) }
                            onDeleteSelected(allProbes)
                        }
                        .tint(.red)
                    }
                }
            }
        }
    }
}

private struct IosCutoutIdPhotoSheet: View {
    @Environment(\.dismiss) private var dismiss
    let sourceImage: UIImage
    let onApply: (UIImage) -> Void
    let onSaveToPhotos: (UIImage) -> Void

    @State private var tolerance: Double = 42
    @State private var feather: Double = 18
    @State private var backdrop: CutoutBackdropPreset = .idBlue
    @State private var idPreset: IdPhotoPreset? = nil
    @State private var preview: UIImage

    init(sourceImage: UIImage, onApply: @escaping (UIImage) -> Void, onSaveToPhotos: @escaping (UIImage) -> Void) {
        self.sourceImage = sourceImage
        self.onApply = onApply
        self.onSaveToPhotos = onSaveToPhotos
        _preview = State(initialValue: sourceImage)
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                Image(uiImage: preview)
                    .resizable()
                    .aspectRatio(contentMode: .fit)
                    .frame(maxWidth: .infinity, maxHeight: 320)
                    .background(StudioTheme.stage)
                    .clipShape(RoundedRectangle(cornerRadius: 10))

                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("替换背景底色").font(.caption).foregroundStyle(StudioTheme.textMuted)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack {
                                ForEach(CutoutBackdropPreset.allCases, id: \.self) { bg in
                                    Button(bg.label) { backdrop = bg; recompute() }
                                        .buttonStyle(.bordered)
                                        .tint(backdrop == bg ? StudioTheme.brandPrimary : .gray)
                                }
                            }
                        }
                        Text("标准证件照尺寸").font(.caption).foregroundStyle(StudioTheme.textMuted)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack {
                                Button("原图") { idPreset = nil; recompute() }
                                    .buttonStyle(.bordered)
                                    .tint(idPreset == nil ? StudioTheme.brandPrimary : .gray)
                                ForEach(IdPhotoPreset.allCases, id: \.self) { p in
                                    Button("\(p.label)(\(p.widthPx)×\(p.heightPx))") { idPreset = p; recompute() }
                                        .buttonStyle(.bordered)
                                        .tint(idPreset == p ? StudioTheme.brandPrimary : .gray)
                                }
                            }
                        }
                        Text("颜色容差：\(Int(tolerance))  ·  边缘羽化：\(Int(feather))").font(.caption2)
                        Slider(value: $tolerance, in: 8...130, step: 2) { _ in recompute() }
                        Slider(value: $feather, in: 0...50, step: 2) { _ in recompute() }
                    }
                    .padding(.horizontal)
                }

                HStack(spacing: 10) {
                    Button("应用画布") { onApply(preview) }.buttonStyle(.bordered).frame(maxWidth: .infinity)
                    Button("保存相册") { onSaveToPhotos(preview) }.buttonStyle(.borderedProminent).frame(maxWidth: .infinity)
                }
                .padding(.horizontal)
            }
            .padding(.vertical, 8)
            .background(StudioTheme.canvas)
            .navigationTitle("智能抠图与证件照")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("关闭") { dismiss() } } }
            .onAppear { recompute() }
        }
    }

    private func recompute() {
        let tol = Int(tolerance), fea = Int(feather), bg = backdrop, preset = idPreset, src = sourceImage
        Task.detached(priority: .userInitiated) {
            let out = PhotoViewerNativeEngine.applySmartCutout(image: src, tolerance: tol, feather: fea, backdrop: bg, idPreset: preset)
            await MainActor.run { preview = out }
        }
    }
}

private struct IosMagicEraserSheet: View {
    @Environment(\.dismiss) private var dismiss
    let sourceImage: UIImage
    let onDone: (UIImage) -> Void

    @State private var working: UIImage
    @State private var startPt: CGPoint? = nil
    @State private var endPt: CGPoint? = nil

    init(sourceImage: UIImage, onDone: @escaping (UIImage) -> Void) {
        self.sourceImage = sourceImage
        self.onDone = onDone
        _working = State(initialValue: sourceImage)
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                Text("在画面上拖动框选水印或杂物，松手即智能融边消除")
                    .font(.caption)
                    .foregroundStyle(StudioTheme.textMuted)
                GeometryReader { geo in
                    ZStack {
                        Image(uiImage: working)
                            .resizable()
                            .frame(width: geo.size.width, height: geo.size.height)
                        if let s = startPt, let e = endPt {
                            let r = CGRect(x: min(s.x, e.x), y: min(s.y, e.y), width: abs(e.x - s.x), height: abs(e.y - s.y))
                            Rectangle()
                                .fill(Color.red.opacity(0.28))
                                .border(Color.red, width: 2)
                                .frame(width: r.width, height: r.height)
                                .position(x: r.midX, y: r.midY)
                        }
                    }
                    .gesture(
                        DragGesture(minimumDistance: 4)
                            .onChanged { v in startPt = v.startLocation; endPt = v.location }
                            .onEnded { v in
                                let s = v.startLocation, e = v.location
                                startPt = nil; endPt = nil
                                let norm = CGRect(
                                    x: min(s.x, e.x) / max(1, geo.size.width),
                                    y: min(s.y, e.y) / max(1, geo.size.height),
                                    width: abs(e.x - s.x) / max(1, geo.size.width),
                                    height: abs(e.y - s.y) / max(1, geo.size.height)
                                )
                                let cur = working
                                Task.detached(priority: .userInitiated) {
                                    let healed = PhotoViewerNativeEngine.applyMagicEraser(image: cur, normRect: norm)
                                    await MainActor.run { working = healed }
                                }
                            }
                    )
                }
                .clipShape(RoundedRectangle(cornerRadius: 10))
                .padding(.horizontal)

                HStack(spacing: 10) {
                    Button("还原原图") { working = sourceImage }.buttonStyle(.bordered).frame(maxWidth: .infinity)
                    Button("完成消除") { onDone(working) }.buttonStyle(.borderedProminent).frame(maxWidth: .infinity)
                }
                .padding()
            }
            .background(StudioTheme.canvas)
            .navigationTitle("魔法消除笔 · 去水印")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("取消") { dismiss() } } }
        }
    }
}

private struct IosBatchToolkitSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore
    let items: [PhotoViewerAlbumItem]
    let onFinished: (String) -> Void

    @State private var mode: IosBatchMode = .convertCompress
    @State private var format: ExportImageFormat = .jpeg
    @State private var targetMaxKB: Int = 0
    @State private var resizeMaxEdge: Int = 0
    @State private var quality: Double = 90
    @State private var renameEnabled: Bool = false
    @State private var renamePrefix: String = "PinShot"
    @State private var watermarkText: String = ""
    @State private var watermarkTiled: Bool = false
    @State private var collageTemplate: CollageTemplateId = .grid2x2
    @State private var gifFps: Double = 3
    @State private var running: Bool = false

    var body: some View {
        NavigationStack {
            Form {
                Section("处理模式（已选 \(items.count) 张）") {
                    Picker("模式", selection: $mode) {
                        ForEach(IosBatchMode.allCases, id: \.self) { m in Text(m.rawValue).tag(m) }
                    }
                }
                if mode == .collageGrid {
                    Section("宫格拼图模板") {
                        Picker("模板", selection: $collageTemplate) {
                            ForEach(CollageTemplateId.allCases, id: \.self) { t in Text(t.label).tag(t) }
                        }
                    }
                }
                if mode == .makeGif {
                    Section("GIF 动图帧率：\(Int(gifFps)) fps") {
                        Slider(value: $gifFps, in: 1...12, step: 1)
                    }
                }
                if mode != .mergePdf && mode != .makeGif {
                    Section("格式、缩放与目标体积压缩") {
                        Picker("格式", selection: $format) {
                            ForEach(ExportImageFormat.allCases, id: \.self) { f in Text(f.label).tag(f) }
                        }
                        if mode == .convertCompress {
                            Picker("尺寸缩放", selection: $resizeMaxEdge) {
                                Text("原图尺寸").tag(0)
                                Text("长边 ≤2560px").tag(2560)
                                Text("长边 ≤1920px").tag(1920)
                                Text("长边 ≤1280px").tag(1280)
                                Text("长边 ≤800px").tag(800)
                            }
                        }
                        Picker("体积上限", selection: $targetMaxKB) {
                            Text("不限").tag(0)
                            Text("≤100 KB").tag(100)
                            Text("≤200 KB").tag(200)
                            Text("≤500 KB").tag(500)
                            Text("≤1 MB").tag(1024)
                        }
                        Text("导出画质：\(Int(quality))%").font(.caption)
                        Slider(value: $quality, in: 50...100, step: 1)
                    }
                }
                if mode == .convertCompress || mode == .collageGrid {
                    Section("批量水印") {
                        TextField("水印文字（留空不加）", text: $watermarkText)
                        if !watermarkText.isEmpty {
                            Toggle("全图斜向防伪平铺水印", isOn: $watermarkTiled)
                        }
                    }
                }
                Section("文件命名") {
                    Toggle("统一命名前缀", isOn: $renameEnabled)
                    if renameEnabled {
                        TextField("前缀名称", text: $renamePrefix)
                        let sampleExt = mode == .mergePdf ? "pdf" : (mode == .makeGif ? "gif" : format.ext)
                        let preview = PhotoViewerAlgorithms.previewBatchRename(
                            fileNames: Array(items.prefix(2).map(\.displayName)),
                            enabled: true,
                            prefix: renamePrefix,
                            startIndex: 1,
                            padDigits: 3,
                            ext: sampleExt
                        )
                        if !preview.isEmpty {
                            Text("预览：\(preview.map(\.after).joined(separator: " · "))")
                                .font(.caption2.monospaced())
                                .foregroundStyle(StudioTheme.textMuted)
                        }
                    }
                }
                Section {
                    Button(running ? "正在高速处理…" : "开始批量处理") { runBatch() }
                        .disabled(running || items.isEmpty)
                }
            }
            .navigationTitle("批量图片工具箱")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("关闭") { dismiss() }.disabled(running) } }
        }
    }

    private func runBatch() {
        running = true
        Task {
            let decodeLimit: Int
            if mode == .makeGif {
                decodeLimit = 640
            } else if mode == .convertCompress && resizeMaxEdge > 0 {
                decodeLimit = resizeMaxEdge
            } else {
                decodeLimit = 2400
            }
            var loaded: [UIImage] = []
            for it in items.prefix(36) {
                if let raw = await PhotoViewerNativeEngine.loadRawData(for: it),
                   let img = PhotoViewerNativeEngine.decodeDownsampledImage(data: raw, maxPixel: decodeLimit) {
                    loaded.append(img)
                }
            }
            guard !loaded.isEmpty else {
                running = false
                onFinished("未能载入待处理图片")
                return
            }
            let safePrefix = renameEnabled && !renamePrefix.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                ? renamePrefix.trimmingCharacters(in: .whitespacesAndNewlines)
                : "PinShot"
            switch mode {
            case .convertCompress:
                var ok = 0
                for img in loaded {
                    let stamped = watermarkText.isEmpty ? img : PhotoViewerNativeEngine.stampWatermark(image: img, text: watermarkText, tiled: watermarkTiled)
                    if let bytes = PhotoViewerNativeEngine.encodeToTargetKB(image: stamped, format: format, targetMaxKB: targetMaxKB, initialQuality: Int(quality)),
                       let finalImg = UIImage(data: bytes) {
                        if (try? await StudioImageEngine.saveImageToPhotos(finalImg).get()) != nil { ok += 1 }
                    }
                }
                running = false
                onFinished("批量处理完成：已保存 \(ok) 张至系统相册")

            case .collageGrid:
                if var collage = PhotoViewerNativeEngine.composeCollage(images: Array(loaded.prefix(9)), template: collageTemplate) {
                    if !watermarkText.isEmpty { collage = PhotoViewerNativeEngine.stampWatermark(image: collage, text: watermarkText, tiled: watermarkTiled) }
                    _ = await StudioImageEngine.saveImageToPhotos(collage)
                    running = false
                    onFinished("创意宫格拼图已保存至系统相册")
                } else {
                    running = false; onFinished("拼图失败")
                }

            case .stitchVertical, .stitchHorizontal:
                let dir = mode == .stitchHorizontal ? "horizontal" : "vertical"
                if let stitched = StudioImageEngine.stitchImages(loaded, direction: dir, gapPx: 12) {
                    _ = await StudioImageEngine.saveImageToPhotos(stitched)
                    running = false
                    onFinished("多图长拼图已保存至系统相册")
                } else {
                    running = false; onFinished("长图拼接失败")
                }

            case .mergePdf:
                let pages: [PdfPageInput] = loaded.compactMap { img -> PdfPageInput? in
                    guard let jpg = img.jpegData(compressionQuality: CGFloat(quality) / 100.0) else { return nil }
                    return PdfPageInput(widthPx: Int(img.size.width), heightPx: Int(img.size.height), jpegData: jpg)
                }
                if case .success(let pdfData) = Pdf14Exporter.buildPdfFromJpegs(pages, mode: .fitImage) {
                    let url = studio.writeExportFile(pdfData, fileName: "\(safePrefix)_Album_\(Int(Date().timeIntervalSince1970)).pdf")
                    running = false
                    onFinished("多页 PDF 已导出到文件目录：\(url.lastPathComponent)")
                } else {
                    running = false; onFinished("合成 PDF 失败")
                }

            case .makeGif:
                guard loaded.count >= 2 else { running = false; onFinished("合成 GIF 至少需要 2 张图片"); return }
                let delaySec = 1.0 / max(1.0, gifFps)
                if let gifData = PhotoViewerNativeEngine.encodeAnimatedGIFWithImageIO(
                    images: loaded,
                    frameDelaySec: delaySec,
                    loopCount: 0,
                    maxEdge: 640
                ) {
                    let url = studio.writeExportFile(gifData, fileName: "\(safePrefix)_Anim_\(Int(Date().timeIntervalSince1970)).gif")
                    running = false
                    onFinished("循环 GIF 已保存：\(url.lastPathComponent)")
                } else {
                    running = false; onFinished("GIF 合成失败")
                }
            }
        }
    }
}

private struct IosMultiUpPrintSheet: View {
    let image: UIImage?
    let onClose: () -> Void
    @State private var perPage: Int = 1

    var body: some View {
        NavigationStack {
            VStack(spacing: 14) {
                Text("支持单页高清大图打印，或一页 2 / 4 / 9 张拼版打印电子发票与证件照。")
                    .font(.caption)
                    .foregroundStyle(StudioTheme.textMuted)
                Picker("每页张数", selection: $perPage) {
                    Text("每页 1 张").tag(1)
                    Text("每页 2 张(发票)").tag(2)
                    Text("每页 4 张(2×2)").tag(4)
                    Text("每页 9 张(3×3)").tag(9)
                }
                .pickerStyle(.segmented)
                Button("调用系统 AirPrint 打印") {
                    guard let img = image else { return }
                    let list = perPage == 1 ? [img] : Array(repeating: img, count: perPage)
                    PhotoViewerNativeEngine.printImagesMultiUp(images: list, perPage: perPage)
                    onClose()
                }
                .buttonStyle(.borderedProminent)
                Spacer()
            }
            .padding()
            .background(StudioTheme.canvas)
            .navigationTitle("照片与电子发票排版打印")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("取消", action: onClose) } }
        }
    }
}

private struct ViewerShareActivitySheet: UIViewControllerRepresentable {
    let url: URL
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }
    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}
