import PhotosUI
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

private enum IosViewerSubMode {
    case single, gallery
}

private enum IosViewerActiveModal: String, Identifiable {
    case exifInfo, cutoutId, magicEraser, visionAiStudio, batchToolkit, duplicates, printSheet
    case archiveReader, creativeStudio, multiSyncCompare, slideshowTheater, rawDevelopBench, psdInspector, cadViewer, ultimateV17Toolkit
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
    @State private var backdrop: ViewerBackdropMode = Self.loadViewerBackdrop()
    @State private var showFilmstrip: Bool = true
    @State private var chromeHidden: Bool = false
    @State private var slideshowActive: Bool = false
    @State private var slideshowSec: Int = 3
    @State private var eyedropperActive: Bool = false
    @State private var pickedColorText: String = ""

    // Gallery filters, ratings, color tags, GPS location clusters & multi-select
    @State private var searchQuery: String = ""
    @State private var albumFilter: String = "全部"
    @State private var sortField: ViewerSortField = .modified
    @State private var sortAsc: Bool = false
    @State private var favoritesOnly: Bool = false
    @State private var minStarFilter: Int = 0
    @State private var colorTagFilter: PhotoColorTag = .none
    @State private var selectedGpsClusterId: String = ""
    @State private var ratingsByKey: [String: Int] = Self.loadViewerRatings()
    @State private var colorTagsByKey: [String: PhotoColorTag] = Self.loadViewerColorTags()
    @State private var selectedKeys: Set<String> = []
    @State private var thumbs: [String: UIImage] = [:]

    // Pickers & Modal sheets
    @State private var showFileImporter: Bool = false
    @State private var activeModal: IosViewerActiveModal? = nil
    @State private var activeRawData: Data? = nil
    @State private var activeArchiveURL: URL? = nil
    @State private var creativeSeedImages: [UIImage] = []
    @State private var compareImages: [UIImage] = []
    @State private var dupClusters: [DuplicateCluster] = []
    @State private var dupScanning: Bool = false
    @State private var dupMaxHamming: Int = 6
    @State private var shareFileURL: URL? = nil

    private var viewerAllowedContentTypes: [UTType] {
        var list: [UTType] = [.image, .pdf, .zip, .archive, .epub, .rawImage]
        for ext in [
            "cbz", "7z", "cb7", "rar", "cbr", "epub", "tar", "tgz", "gz", "zst", "tzst",
            "psd", "psb", "dwg", "dxf", "exr", "hdr", "ico", "cur",
            "dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2"
        ] {
            if let t = UTType(filenameExtension: ext), !list.contains(t) {
                list.append(t)
            }
        }
        list.append(contentsOf: [.data, .item])
        return list
    }

    private var activeFileExtension: String {
        guard let item = activeItem else { return "" }
        let ext = URL(fileURLWithPath: item.sourceKey).pathExtension.lowercased()
        if !ext.isEmpty { return ext }
        return item.formatLabel.lowercased()
    }

    private var isActivePsd: Bool {
        PsdDocumentDecoder.isPsdExtension(activeFileExtension)
    }

    private var isActiveCad: Bool {
        CadDwgDxfParser.isCadExtension(activeFileExtension)
    }

    private var gpsClusters: [PhotoGpsCluster] {
        PhotoViewerAlgorithms.clusterPhotosByGpsLocation(items: albumItems)
    }

    private var activeGpsClusterKeys: Set<String>? {
        guard !selectedGpsClusterId.isEmpty,
              let cl = gpsClusters.first(where: { $0.id == selectedGpsClusterId }) else {
            return nil
        }
        return Set(cl.itemKeys)
    }

    private var filteredAlbum: [PhotoViewerAlbumItem] {
        PhotoViewerAlgorithms.sortAndFilterAlbum(
            items: albumItems,
            sortField: sortField,
            ascending: sortAsc,
            query: searchQuery,
            albumFilter: albumFilter,
            favoritesOnly: favoritesOnly,
            favoriteKeys: favoriteKeys,
            minStarRating: minStarFilter,
            colorTagFilter: colorTagFilter,
            gpsClusterKeys: activeGpsClusterKeys,
            ratingsByKey: ratingsByKey,
            colorTagsByKey: colorTagsByKey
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
            allowedContentTypes: viewerAllowedContentTypes,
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
            return "全格式看图 · 压缩包漫画直读 · RAW 显影 · PSD/CAD · 动图与杂志拼图"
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
        case .followApp: return StudioTheme.stage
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
                        Text("支持 60+ 图像与相机 RAW 显影、ZIP/CBZ 压缩包免解压翻页看图、PSD 图层透视拆解、DWG/DXF 工程图纸测距、2~4 图同步缩放对比、动态 GIF / 九宫格切图 / 杂志画册拼图与配乐幻灯片")
                            .font(.caption)
                            .foregroundStyle(StudioTheme.textMuted)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 28)
                        HStack(spacing: 10) {
                            Button("打开图片 / 压缩包 / 图纸") { showFileImporter = true }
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
                dockChip("背景:\(backdrop == .followApp ? "随主界面" : String(backdrop.label.prefix(2)))") {
                    let all = ViewerBackdropMode.allCases
                    if let idx = all.firstIndex(of: backdrop) {
                        let nextMode = all[(idx + 1) % all.count]
                        backdrop = nextMode
                        Self.saveViewerBackdrop(nextMode)
                    }
                }
                if let key = activeItem?.sourceKey {
                    let starred = favoriteKeys.contains(key)
                    dockChip(starred ? "★已藏" : "☆收藏", active: starred) { toggleFavorite(key) }
                    let curStars = ratingsByKey[key] ?? 0
                    dockChip(curStars > 0 ? "\(curStars)星" : "评星", active: curStars > 0) {
                        setItemRating(key: key, stars: (curStars + 1) % 6)
                    }
                    let curTag = colorTagsByKey[key] ?? .none
                    dockChip(curTag == .none ? "色标" : curTag.label, active: curTag != .none) {
                        let allTags = PhotoColorTag.allCases
                        if let idx = allTags.firstIndex(of: curTag) {
                            setItemColorTag(key: key, tag: allTags[(idx + 1) % allTags.count])
                        }
                    }
                }
                if activeArchiveURL != nil {
                    dockChip("压缩包翻页", active: true) { activeModal = .archiveReader }
                }
                if isActivePsd && activeRawData != nil {
                    dockChip("PSD图层", active: true) { activeModal = .psdInspector }
                }
                if isActiveCad && activeRawData != nil {
                    dockChip("CAD图纸", active: true) { activeModal = .cadViewer }
                }
                dockChip("RAW显影", active: CameraRawFormatDetector.isCameraRawExtension(activeFileExtension)) {
                    activeModal = .rawDevelopBench
                }
                dockChip("7Z/RAR/APNG") { activeModal = .ultimateV17Toolkit }
                dockChip("GIF/切图/杂志") { openCreativeStudioModal() }
                dockChip("多图同步对比") { openMultiSyncCompareModal() }
                dockChip("配乐幻灯片") { activeModal = .slideshowTheater }
                dockChip("视觉精修工坊", active: true) { activeModal = .visionAiStudio }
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
                    Button("GIF/九宫格/杂志") {
                        openCreativeStudioModal()
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                    Button("配乐幻灯片") {
                        activeModal = .slideshowTheater
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                    if selectedKeys.count >= 2 && selectedKeys.count <= 4 {
                        Button("\(selectedKeys.count)图同步对比") {
                            openMultiSyncCompareModal()
                        }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.mini)
                    }
                    if selectedKeys.count == 2 {
                        Button("双图卷帘对比") {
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

            galleryRatingColorAndGpsFilterStrip

            if filteredAlbum.isEmpty {
                Spacer()
                VStack(spacing: 10) {
                    Text(albumItems.isEmpty ? "暂未载入相册图片" : "当前星级 / 色标 / 地点筛选条件下暂无图片")
                        .foregroundStyle(StudioTheme.textMuted)
                    HStack(spacing: 10) {
                        if albumItems.isEmpty {
                            Button("扫描系统相册") {
                                Task { albumItems = await PhotoViewerNativeEngine.fetchPhotosLibraryItems(limit: 240) }
                            }
                            .buttonStyle(.borderedProminent)
                        } else {
                            Button("重置筛选条件") {
                                minStarFilter = 0
                                colorTagFilter = .none
                                selectedGpsClusterId = ""
                                favoritesOnly = false
                                searchQuery = ""
                            }
                            .buttonStyle(.borderedProminent)
                        }
                        Button("打开本地文件") { showFileImporter = true }
                            .buttonStyle(.bordered)
                    }
                }
                Spacer()
            } else {
                ScrollView {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 6)], spacing: 6) {
                        ForEach(filteredAlbum) { item in
                            galleryCellView(item: item)
                        }
                    }
                    .padding(10)
                }
            }
        }
    }

    private var galleryRatingColorAndGpsFilterStrip: some View {
        VStack(spacing: 6) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach([0, 3, 4, 5], id: \.self) { star in
                        let active = minStarFilter == star
                        Button(star == 0 ? "全部星级" : "★\(star)+") {
                            minStarFilter = star
                        }
                        .font(.caption2.weight(active ? .bold : .regular))
                        .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                        .clipShape(Capsule())
                    }

                    Divider().frame(height: 14)

                    ForEach(PhotoColorTag.allCases, id: \.rawValue) { tag in
                        let active = colorTagFilter == tag
                        Button {
                            colorTagFilter = (colorTagFilter == tag && tag != .none) ? .none : tag
                        } label: {
                            HStack(spacing: 4) {
                                if tag != .none {
                                    Circle()
                                        .fill(Color(uiColor: UIColor(pinHex: tag.hexColor)))
                                        .frame(width: 8, height: 8)
                                }
                                Text(tag == .none ? "全部色标" : tag.label)
                                    .font(.caption2.weight(active ? .bold : .regular))
                            }
                            .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                            .clipShape(Capsule())
                        }
                    }
                }
                .padding(.horizontal, 10)
            }

            if !gpsClusters.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        let allLoc = selectedGpsClusterId.isEmpty
                        Button("全部地点") {
                            selectedGpsClusterId = ""
                        }
                        .font(.caption2.weight(allLoc ? .bold : .regular))
                        .foregroundStyle(allLoc ? .white : StudioTheme.textPrimary)
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4)
                        .background(allLoc ? StudioTheme.brandPrimary : StudioTheme.elevated)
                        .clipShape(Capsule())

                        ForEach(gpsClusters) { cl in
                            let isCur = selectedGpsClusterId == cl.id
                            Button {
                                selectedGpsClusterId = isCur ? "" : cl.id
                            } label: {
                                Label("\(cl.label) (\(cl.itemKeys.count))", systemImage: "location.fill")
                                    .font(.caption2.weight(isCur ? .bold : .regular))
                                    .foregroundStyle(isCur ? .white : StudioTheme.brandText)
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 4)
                                    .background(isCur ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                    .clipShape(Capsule())
                            }
                        }
                    }
                    .padding(.horizontal, 10)
                }
            }
        }
    }

    private func galleryCellView(item: PhotoViewerAlbumItem) -> some View {
        let isSel = selectedKeys.contains(item.sourceKey)
        let isFav = favoriteKeys.contains(item.sourceKey)
        let stars = ratingsByKey[item.sourceKey] ?? 0
        let tag = colorTagsByKey[item.sourceKey] ?? .none

        return ZStack(alignment: .bottom) {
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
                HStack(spacing: 4) {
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
                    if tag != .none {
                        Circle()
                            .fill(Color(uiColor: UIColor(pinHex: tag.hexColor)))
                            .frame(width: 10, height: 10)
                            .overlay(Circle().stroke(Color.white, lineWidth: 1))
                    }
                    Spacer()
                    if item.gpsLat != nil {
                        Image(systemName: "location.fill")
                            .font(.system(size: 9))
                            .foregroundStyle(Color.cyan)
                    }
                    Button { toggleFavorite(item.sourceKey) } label: {
                        Image(systemName: isFav ? "star.fill" : "star")
                            .font(.caption)
                            .foregroundStyle(isFav ? Color.yellow : Color.white.opacity(0.78))
                    }
                }
                .padding(4)
                Spacer()
            }

            HStack(spacing: 3) {
                if stars > 0 {
                    Text(String(repeating: "★", count: stars))
                        .font(.system(size: 8, weight: .bold))
                        .foregroundStyle(Color.yellow)
                }
                Text("\(item.formatLabel) · \(item.displayName)")
                    .font(.system(size: 9))
                    .foregroundStyle(.white)
                    .lineLimit(1)
            }
            .frame(maxWidth: .infinity)
            .padding(.horizontal, 4)
            .padding(.vertical, 2)
            .background(Color.black.opacity(0.68))
        }
        .frame(height: 112)
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).stroke(isSel ? Color.cyan : StudioTheme.border, lineWidth: isSel ? 2 : 1))
        .onTapGesture { openItem(item) }
        .contextMenu {
            Menu("设置星级评分") {
                Button("清除星级") { setItemRating(key: item.sourceKey, stars: 0) }
                ForEach(1...5, id: \.self) { s in
                    Button(String(repeating: "★", count: s) + " (\(s) 星)") {
                        setItemRating(key: item.sourceKey, stars: s)
                    }
                }
            }
            Menu("设置颜色标签") {
                ForEach(PhotoColorTag.allCases, id: \.rawValue) { t in
                    Button(t.label) { setItemColorTag(key: item.sourceKey, tag: t) }
                }
            }
            Button(isFav ? "取消收藏" : "加入收藏") { toggleFavorite(item.sourceKey) }
        }
    }

    // MARK: - Modal Sheets

    @ViewBuilder
    private func modalContent(for modal: IosViewerActiveModal) -> some View {
        switch modal {
        case .exifInfo, .cutoutId, .magicEraser, .visionAiStudio, .batchToolkit, .duplicates, .printSheet,
             .archiveReader, .creativeStudio, .multiSyncCompare, .slideshowTheater, .rawDevelopBench, .psdInspector, .cadViewer:
            viewerToolModalContent(for: modal)
        case .ultimateV17Toolkit:
            PhotoUltimateV17SheetView(
                onAction: { act in
                    activeModal = nil
                    if act.hasPrefix("archive_unlock:") {
                        if activeArchiveURL != nil {
                            activeModal = .archiveReader
                        } else {
                            showFileImporter = true
                        }
                        bannerMessage = "7Z / RAR / 加密 ZIP / Deflate64 / BZip2 / LZMA / Zstd 解锁通道已就绪"
                    } else if act == "extended_archive_probe" {
                        if activeArchiveURL != nil {
                            activeModal = .archiveReader
                        } else {
                            showFileImporter = true
                        }
                        bannerMessage = "7Z / CB7 / EPUB / TAR / TAR.GZ / TAR.ZST 扩展图像归档直读已就绪"
                    } else if act == "pack_multi_ico" {
                        if let img = displayedImage, case .success(let icoData) = PhotoViewerNativeEngine.exportMultiSizeIco(from: img) {
                            let dest = FileManager.default.temporaryDirectory.appendingPathComponent("PinShot_Icon_\(Int(Date().timeIntervalSince1970)).ico")
                            try? icoData.write(to: dest, options: .atomic)
                            bannerMessage = "已生成 6 尺寸 .ico 图标包 (16..256，\(max(1, icoData.count / 1024)) KB)"
                        } else {
                            bannerMessage = "请先打开一张图片以生成多尺寸 .ico 图标"
                        }
                    } else if act == "unpack_multiframe" {
                        if let raw = activeRawData,
                           case .success(let unpacked) = PhotoViewerNativeEngine.unpackMultiFrameVisual(data: raw, fileName: activeItem?.displayName ?? "image.tiff") {
                            bannerMessage = "已拆解 \(unpacked.containerKind) 共 \(unpacked.frames.count) 帧"
                        } else {
                            bannerMessage = "多页 TIFF / 多尺寸 ICO·CUR / 动图 HEIC·AVIF 拆帧引擎已就绪"
                        }
                    } else if act == "inspect_hdr_exr" {
                        if let raw = activeRawData,
                           case .success(let hdr) = PhotoViewerNativeEngine.decodeHdr32PsdOrExrToUIImage(data: raw, fileName: activeItem?.displayName ?? "hdr.exr") {
                            activeImage = hdr.image
                            bannerMessage = "已映射 \(hdr.info.formatLabel) (\(hdr.info.compressionLabel), \(hdr.info.width)×\(hdr.info.height))"
                        } else {
                            bannerMessage = "32位浮点 HDR PSD/PSB 与 OpenEXR (PXR24/B44/DWAA) 引擎已就绪"
                        }
                    } else if act == "lossless_rotate_90" {
                        if let raw = activeRawData,
                           case .success(let rotated) = PhotoUltimateV18Core.applyLosslessOrientationV18(raw, rotateClockwiseDegrees: 90) {
                            activeRawData = rotated
                            bannerMessage = "已完成无损 90° 旋转（\(PhotoUltimateV18Core.detectLosslessFormatV18(rotated).rawValue)，\(max(1, rotated.count / 1024)) KB）"
                        } else {
                            bannerMessage = "请先打开 JPEG/WebP/PNG/TIFF/HEIC/AVIF 图片"
                        }
                    } else if act == "lossless_strip_privacy" {
                        if let raw = activeRawData,
                           case .success(let clean) = PhotoUltimateV18Core.stripPrivacyMetadataLosslessV18(raw) {
                            activeRawData = clean
                            bannerMessage = "已无损擦除 EXIF / GPS / XMP 隐私元数据（剩余 \(max(1, clean.count / 1024)) KB）"
                        } else {
                            bannerMessage = "请先打开图片执行无损隐私擦除"
                        }
                    } else if act.hasPrefix("lossless_edit_time:") {
                        let ts = String(act.dropFirst("lossless_edit_time:".count))
                        if let raw = activeRawData,
                           case .success(let stamped) = PhotoUltimateV18Core.editCaptureTimestampLosslessV18(raw, exifDateTime: ts) {
                            activeRawData = stamped
                            bannerMessage = "已无损写入 EXIF 拍摄时间：\(ts)"
                        } else {
                            bannerMessage = "请先打开图片并输入有效时间格式 YYYY:MM:DD HH:MM:SS"
                        }
                    } else if act == "export_apng" {
                        let sample = ApngFrameSpecV17(width: 4, height: 4, rgba: [UInt8](repeating: 220, count: 64))
                        let ok = (try? PhotoUltimateV17Core.encodeApngRgba(frames: [sample]).get().count) ?? 0
                        bannerMessage = "24 位透明通道 APNG 合成引擎已就绪（测试帧 \(ok) B）"
                    } else if act == "inspect_psd" {
                        activeModal = .psdInspector
                    } else if act == "inspect_cr3" {
                        activeModal = .rawDevelopBench
                    } else if act == "inspect_dwg" {
                        activeModal = .cadViewer
                    }
                },
                onDismiss: { activeModal = nil }
            )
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

        case .visionAiStudio:
            if let img = displayedImage {
                IosVisionAiStudioSheet(
                    sourceImage: img,
                    onApply: { out, note in
                        activeImage = out
                        activeModal = nil
                        bannerMessage = note
                    },
                    onSaveToPhotos: { out, note in
                        Task {
                            let res = await StudioImageEngine.saveImageToPhotos(out)
                            bannerMessage = (try? res.get()) != nil ? "\(note)（已保存至系统相册）" : "保存相册失败"
                            activeModal = nil
                        }
                    }
                )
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
            IosMultiUpPrintSheet(
                image: displayedImage,
                onSharePdfURL: { url in
                    activeModal = nil
                    shareFileURL = url
                },
                onNotify: { bannerMessage = $0 },
                onClose: { activeModal = nil }
            )

        case .archiveReader:
            if let url = activeArchiveURL {
                IosArchiveDirectReaderSheet(
                    archiveURL: url,
                    onNotify: { bannerMessage = $0 }
                )
            }

        case .creativeStudio:
            IosCreativeGifGridCollageSheet(
                initialImages: creativeSeedImages.isEmpty ? [displayedImage].compactMap { $0 } : creativeSeedImages,
                onShareURL: { url in
                    activeModal = nil
                    shareFileURL = url
                },
                onNotify: { bannerMessage = $0 }
            )

        case .multiSyncCompare:
            IosMultiPhotoSyncCompareSheet(
                initialImages: compareImages,
                onNotify: { bannerMessage = $0 }
            )

        case .slideshowTheater:
            let startIdx = filteredAlbum.firstIndex(where: { $0.sourceKey == activeItem?.sourceKey }) ?? 0
            IosSlideshowTheaterSheet(
                items: filteredAlbum.isEmpty ? [activeItem].compactMap { $0 } : filteredAlbum,
                startIndex: startIdx
            )

        case .rawDevelopBench:
            if let img = displayedImage {
                let fileUrl: URL? = (activeItem?.isPhotosAsset == false)
                    ? activeItem.map { URL(fileURLWithPath: $0.sourceKey) }
                    : nil
                IosRawDevelopBenchSheet(
                    rawData: activeRawData,
                    fileURL: fileUrl,
                    extensionHint: activeFileExtension,
                    fallbackImage: img,
                    onApply: { developed in
                        activeImage = developed
                        activeModal = nil
                        bannerMessage = "已应用 RAW 传感器线性显影效果"
                    },
                    onSaveToPhotos: { developed in
                        Task {
                            let res = await StudioImageEngine.saveImageToPhotos(developed)
                            bannerMessage = (try? res.get()) != nil ? "显影高清成品已保存至系统相册" : "保存相册失败"
                            activeModal = nil
                        }
                    }
                )
            }

        case .psdInspector:
            if let raw = activeRawData {
                IosPsdLayerInspectorSheet(
                    psdData: raw,
                    fileName: activeItem?.displayName ?? "图层文档.psd",
                    onShareURL: { url in
                        activeModal = nil
                        shareFileURL = url
                    },
                    onNotify: { bannerMessage = $0 }
                )
            }

        case .cadViewer:
            if let raw = activeRawData {
                IosCadDwgDxfViewerSheet(
                    cadData: raw,
                    fileName: activeItem?.displayName ?? "工程图纸.dwg",
                    onNotify: { bannerMessage = $0 }
                )
            }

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

    private static func loadViewerBackdrop() -> ViewerBackdropMode {
        guard let raw = UserDefaults.standard.string(forKey: "pinshot_viewer_backdrop_v2"),
              !raw.isEmpty else {
            return .followApp
        }
        return ViewerBackdropMode(rawValue: raw) ?? .followApp
    }

    private static func saveViewerBackdrop(_ mode: ViewerBackdropMode) {
        UserDefaults.standard.set(mode.rawValue, forKey: "pinshot_viewer_backdrop_v2")
    }

    private static func loadViewerRatings() -> [String: Int] {
        guard let data = UserDefaults.standard.data(forKey: "pinshot_viewer_ratings_v1"),
              let dict = try? JSONDecoder().decode([String: Int].self, from: data) else {
            return [:]
        }
        return dict
    }

    private static func loadViewerColorTags() -> [String: PhotoColorTag] {
        guard let data = UserDefaults.standard.data(forKey: "pinshot_viewer_colortags_v1"),
              let dict = try? JSONDecoder().decode([String: PhotoColorTag].self, from: data) else {
            return [:]
        }
        return dict
    }

    private func setItemRating(key: String, stars: Int) {
        let clamped = max(0, min(5, stars))
        if clamped == 0 {
            ratingsByKey.removeValue(forKey: key)
        } else {
            ratingsByKey[key] = clamped
        }
        if let data = try? JSONEncoder().encode(ratingsByKey) {
            UserDefaults.standard.set(data, forKey: "pinshot_viewer_ratings_v1")
        }
        bannerMessage = clamped == 0 ? "已清除星级评分" : "已设为 \(clamped) 星图片"
    }

    private func setItemColorTag(key: String, tag: PhotoColorTag) {
        if tag == .none {
            colorTagsByKey.removeValue(forKey: key)
        } else {
            colorTagsByKey[key] = tag
        }
        if let data = try? JSONEncoder().encode(colorTagsByKey) {
            UserDefaults.standard.set(data, forKey: "pinshot_viewer_colortags_v1")
        }
        bannerMessage = tag == .none ? "已清除颜色标签" : "已标记为「\(tag.label)」"
    }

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

    private func openCreativeStudioModal() {
        Task {
            var seeds: [UIImage] = []
            let chosen = filteredAlbum.filter { selectedKeys.contains($0.sourceKey) }.prefix(9)
            for it in chosen {
                if let d = await PhotoViewerNativeEngine.loadRawData(for: it),
                   let img = PhotoViewerNativeEngine.decodeDownsampledImage(data: d, maxPixel: 1600) {
                    seeds.append(img)
                }
            }
            if seeds.isEmpty, let cur = displayedImage {
                seeds.append(cur)
            }
            creativeSeedImages = seeds
            activeModal = .creativeStudio
        }
    }

    private func openMultiSyncCompareModal() {
        Task {
            var loaded: [UIImage] = []
            let targets = filteredAlbum.filter { selectedKeys.contains($0.sourceKey) }.prefix(4)
            for it in targets {
                if let d = await PhotoViewerNativeEngine.loadRawData(for: it),
                   let img = PhotoViewerNativeEngine.decodeDownsampledImage(data: d, maxPixel: 1800) {
                    loaded.append(img)
                }
            }
            if loaded.count < 2 {
                if let cur = displayedImage { loaded = [cur] }
                for sib in filteredAlbum.prefix(4) where sib.sourceKey != activeItem?.sourceKey && loaded.count < 2 {
                    if let d = await PhotoViewerNativeEngine.loadRawData(for: sib),
                       let img = PhotoViewerNativeEngine.decodeDownsampledImage(data: d, maxPixel: 1800) {
                        loaded.append(img)
                    }
                }
            }
            compareImages = loaded
            activeModal = .multiSyncCompare
        }
    }

    private static func makeCadBlueprintPlaceholderImage() -> UIImage {
        let size = CGSize(width: 960, height: 600)
        return UIGraphicsImageRenderer(size: size).image { ctx in
            let cg = ctx.cgContext
            UIColor(red: 11/255, green: 18/255, blue: 32/255, alpha: 1.0).setFill()
            cg.fill(CGRect(origin: .zero, size: size))
            UIColor.cyan.withAlphaComponent(0.18).setStroke()
            cg.setLineWidth(1.0)
            for x in stride(from: CGFloat(0), through: size.width, by: 48) {
                cg.move(to: CGPoint(x: x, y: 0))
                cg.addLine(to: CGPoint(x: x, y: size.height))
            }
            for y in stride(from: CGFloat(0), through: size.height, by: 48) {
                cg.move(to: CGPoint(x: 0, y: y))
                cg.addLine(to: CGPoint(x: size.width, y: y))
            }
            cg.strokePath()
            let title = "CAD 工程图纸（点击底部「CAD图纸」开启图层开关与两点测距）" as NSString
            title.draw(
                at: CGPoint(x: 160, y: 286),
                withAttributes: [
                    .font: UIFont.boldSystemFont(ofSize: 22),
                    .foregroundColor: UIColor.cyan
                ]
            )
        }
    }

    private func importLocalFileURL(_ url: URL) {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }
        let ext = url.pathExtension.lowercased()
        let fname = url.lastPathComponent.isEmpty ? (ext == "pdf" ? "document.pdf" : "image.jpg") : url.lastPathComponent
        let isPdf = ext == "pdf"
        let isArchive = PhotoViewerNativeEngine.isSupportedImageArchiveURL(url) || ZipDirectArchiveReader.isArchiveFileName(fname)
        let isCad = CadDwgDxfParser.isCadExtension(ext)
        let isPsd = PsdDocumentDecoder.isPsdExtension(ext)
        let dest: URL
        if url.path.hasPrefix(studio.exportsDir.path) && FileManager.default.fileExists(atPath: url.path) {
            dest = url
        } else {
            let copied = studio.exportsDir.appendingPathComponent("viewer_\(UUID().uuidString.prefix(6))_\(fname)")
            try? FileManager.default.copyItem(at: url, to: copied)
            dest = copied
        }
        let size = (try? FileManager.default.attributesOfItem(atPath: dest.path)[.size] as? Int64) ?? 0
        var localLat: Double? = nil
        var localLon: Double? = nil
        if !isPdf && !isArchive && !isCad && !isPsd, let raw = try? Data(contentsOf: dest) {
            let ex = PhotoViewerNativeEngine.readExifMetadata(from: raw)
            localLat = ex.gpsLat
            localLon = ex.gpsLon
        }
        let item = PhotoViewerAlbumItem(
            id: "file_\(UUID().uuidString.prefix(8))",
            sourceKey: dest.path,
            displayName: fname,
            albumName: "本地文件",
            formatLabel: ext.isEmpty ? "IMG" : ext.uppercased(),
            sizeBytes: size,
            modifiedSec: Int64(Date().timeIntervalSince1970),
            isPdf: isPdf,
            isPhotosAsset: false,
            gpsLat: localLat,
            gpsLon: localLon
        )
        if !albumItems.contains(where: { $0.sourceKey == item.sourceKey }) {
            albumItems.insert(item, at: 0)
        }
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
        activeRawData = nil; activeArchiveURL = nil
        loading = true

        let ext: String = {
            let pExt = URL(fileURLWithPath: item.sourceKey).pathExtension.lowercased()
            return pExt.isEmpty ? item.formatLabel.lowercased() : pExt
        }()

        Task {
            let isArchiveItem = !item.isPhotosAsset && (
                ZipDirectArchiveReader.isArchiveFileName(item.sourceKey)
                || ZipDirectArchiveReader.isArchiveFileName(item.displayName)
                || ZipDirectArchiveReader.isArchiveExtension(ext)
            )
            if isArchiveItem {
                let archiveURL = URL(fileURLWithPath: item.sourceKey)
                activeArchiveURL = archiveURL
                let coverImg: UIImage? = await Task.detached(priority: .userInitiated) {
                    guard case .success(let idx) = PhotoViewerNativeEngine.inspectExtendedImageArchive(at: archiveURL),
                          let first = idx.entries.first,
                          case .success(let bytes) = ZipDirectArchiveReader.readEntryData(at: archiveURL, entry: first) else {
                        return nil
                    }
                    return PhotoViewerNativeEngine.decodeDownsampledImage(data: bytes, maxPixel: 2200)
                }.value
                activeImage = coverImg
                loading = false
                activeModal = .archiveReader
            } else if item.isPdf {
                let url = URL(fileURLWithPath: item.sourceKey)
                let cnt = PhotoViewerNativeEngine.getPdfPageCount(url: url)
                pdfPageCount = max(1, cnt)
                activeImage = PhotoViewerNativeEngine.renderPdfPage(url: url, pageIndex: 0)
                loading = false
            } else if !item.isPhotosAsset && CadDwgDxfParser.isCadExtension(ext) {
                let cadURL = URL(fileURLWithPath: item.sourceKey)
                let raw = try? Data(contentsOf: cadURL)
                activeRawData = raw
                var previewImg: UIImage? = nil
                if let raw,
                   case .success(let sc) = CadDwgDxfParser.parseCadData(raw),
                   let prev = sc.embeddedPreviewData {
                    previewImg = UIImage(data: prev)
                }
                activeImage = previewImg ?? Self.makeCadBlueprintPlaceholderImage()
                loading = false
                activeModal = .cadViewer
            } else if !item.isPhotosAsset && PsdDocumentDecoder.isPsdExtension(ext) {
                let psdURL = URL(fileURLWithPath: item.sourceKey)
                if let raw = try? Data(contentsOf: psdURL) {
                    activeRawData = raw
                    let rendered: UIImage? = await Task.detached(priority: .userInitiated) {
                        if case .success(let doc) = PsdDocumentDecoder.decodePsd(data: raw) {
                            var vis = Set(doc.layers.filter(\.visibleByDefault).map(\.index))
                            if vis.isEmpty { vis = Set(doc.layers.map(\.index)) }
                            if let comp = PhotoViewerUltimateNativeEngine.renderPsdComposite(document: doc, visibleIndices: vis) {
                                return comp
                            }
                        }
                        return PhotoViewerNativeEngine.decodeDownsampledImage(data: raw, maxPixel: 2400)
                    }.value
                    activeImage = rendered
                    loading = false
                    bannerMessage = "已载入 PSD 图层文档，点击下方「PSD图层」可开关图层或导出单层透明 PNG"
                } else {
                    loading = false
                    bannerMessage = "无法读取 PSD 图层文件"
                }
            } else if let raw = await PhotoViewerNativeEngine.loadRawData(for: item) {
                activeRawData = raw
                let localUrl: URL? = item.isPhotosAsset ? nil : URL(fileURLWithPath: item.sourceKey)
                var decoded: UIImage? = nil
                var hist: PhotoHistogram? = nil
                if CameraRawFormatDetector.isCameraRawExtension(ext),
                   let rawDev = PhotoViewerUltimateNativeEngine.developRawOrPhoto(
                       rawData: raw,
                       fileURL: localUrl,
                       extensionHint: ext,
                       fallbackImage: nil,
                       params: RawDevelopParameters()
                   ) {
                    decoded = rawDev.image
                    hist = rawDev.histogram
                } else {
                    decoded = PhotoViewerNativeEngine.decodeDownsampledImage(data: raw, maxPixel: 2400)
                }
                let exif = PhotoViewerNativeEngine.readExifMetadata(from: raw)
                let seq = PhotoViewerNativeEngine.decodeAnimatedOrMultiPageFrames(from: raw)
                if hist == nil,
                   let small = PhotoViewerNativeEngine.decodeDownsampledImage(data: raw, maxPixel: 360),
                   let (rgba, w, h) = StudioImageEngine.rgbaData(from: small) {
                    hist = PhotoViewerAlgorithms.computeHistogram(rgba: rgba, width: w, height: h)
                }
                activeImage = decoded
                activeExif = exif
                animSeq = seq
                activeHistogram = hist
                if let lat = exif.gpsLat, let lon = exif.gpsLon,
                   let idx = albumItems.firstIndex(where: { $0.sourceKey == item.sourceKey }),
                   albumItems[idx].gpsLat == nil {
                    albumItems[idx].gpsLat = lat
                    albumItems[idx].gpsLon = lon
                }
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

// MARK: - Mobile Offline Vision AI Studio (2x/4x Super-Res, Hair Matting, Exemplar Eraser, Old-Photo Restore)

private struct IosVisionAiStudioSheet: View {
    private enum VisionStudioMode: Int, CaseIterable {
        case superRes = 0
        case hairMatting = 1
        case smartEraser = 2
        case oldPhotoRestore = 3

        var label: String {
            switch self {
            case .superRes: return "超清放大"
            case .hairMatting: return "发丝抠图"
            case .smartEraser: return "智能消除"
            case .oldPhotoRestore: return "老照修复"
            }
        }
    }

    @Environment(\.dismiss) private var dismiss
    let sourceImage: UIImage
    let onApply: (UIImage, String) -> Void
    let onSaveToPhotos: (UIImage, String) -> Void

    @State private var mode: VisionStudioMode = .superRes
    @State private var previewImage: UIImage
    @State private var showOriginalCompare: Bool = false
    @State private var processing: Bool = false

    @State private var srScale: Int = 2
    @State private var srDetailStrength: Double = 0.65

    @State private var mattingBackdrop: CutoutBackdropPreset = .idBlue
    @State private var mattingIdPreset: IdPhotoPreset? = nil

    @State private var dragStart: CGPoint? = nil
    @State private var dragEnd: CGPoint? = nil

    @State private var repairScratches: Bool = true
    @State private var smartColorize: Bool = true
    @State private var warmth: Double = 0.16

    init(
        sourceImage: UIImage,
        onApply: @escaping (UIImage, String) -> Void,
        onSaveToPhotos: @escaping (UIImage, String) -> Void
    ) {
        self.sourceImage = sourceImage
        self.onApply = onApply
        self.onSaveToPhotos = onSaveToPhotos
        self._previewImage = State(initialValue: sourceImage)
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                Picker("功能模式", selection: $mode) {
                    ForEach(VisionStudioMode.allCases, id: \.rawValue) { m in
                        Text(m.label).tag(m)
                    }
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 12)
                .onChange(of: mode) { _ in
                    previewImage = sourceImage
                    if mode != .smartEraser {
                        runActiveAlgorithm()
                    }
                }

                previewCanvas

                controlsSection

                HStack(spacing: 8) {
                    Button(showOriginalCompare ? "显示修复后" : "对比原图") {
                        showOriginalCompare.toggle()
                    }
                    .buttonStyle(.bordered)

                    Button("应用画布") {
                        onApply(previewImage, "已完成\(mode.label)（\(Int(previewImage.size.width))×\(Int(previewImage.size.height))）")
                    }
                    .disabled(processing)
                    .buttonStyle(.bordered)
                    .frame(maxWidth: .infinity)

                    Button("保存相册") {
                        onSaveToPhotos(previewImage, "已完成\(mode.label)")
                    }
                    .disabled(processing)
                    .buttonStyle(.borderedProminent)
                    .frame(maxWidth: .infinity)
                }
                .padding(.horizontal, 12)
                .padding(.bottom, 6)
            }
            .padding(.top, 8)
            .background(StudioTheme.canvas)
            .navigationTitle("离线视觉精修工坊")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .onAppear {
                runActiveAlgorithm()
            }
        }
        .preferredColorScheme(.dark)
    }

    private var previewCanvas: some View {
        GeometryReader { geo in
            ZStack {
                StudioTheme.stage

                Image(uiImage: showOriginalCompare ? sourceImage : previewImage)
                    .resizable()
                    .scaledToFit()
                    .frame(width: geo.size.width, height: geo.size.height)

                if mode == .smartEraser, let s = dragStart, let e = dragEnd {
                    let r = CGRect(x: min(s.x, e.x), y: min(s.y, e.y), width: abs(e.x - s.x), height: abs(e.y - s.y))
                    Rectangle()
                        .fill(Color.red.opacity(0.26))
                        .border(Color.red, width: 2)
                        .frame(width: r.width, height: r.height)
                        .position(x: r.midX, y: r.midY)
                }

                if processing {
                    ProgressView("正在端侧离线精修…")
                        .padding(12)
                        .background(Color.black.opacity(0.76))
                        .foregroundStyle(.white)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                }

                VStack {
                    HStack {
                        Text(showOriginalCompare ? "原图预览" : "\(Int(previewImage.size.width))×\(Int(previewImage.size.height)) px")
                            .font(.caption2.monospacedDigit())
                            .foregroundStyle(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(Color.black.opacity(0.66))
                            .clipShape(Capsule())
                        Spacer()
                    }
                    .padding(8)
                    Spacer()
                }
            }
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 4)
                    .onChanged { val in
                        guard mode == .smartEraser else { return }
                        dragStart = val.startLocation
                        dragEnd = val.location
                    }
                    .onEnded { val in
                        guard mode == .smartEraser else { return }
                        let s = val.startLocation
                        let e = val.location
                        dragStart = nil
                        dragEnd = nil
                        let norm = CGRect(
                            x: min(s.x, e.x) / max(1, geo.size.width),
                            y: min(s.y, e.y) / max(1, geo.size.height),
                            width: abs(e.x - s.x) / max(1, geo.size.width),
                            height: abs(e.y - s.y) / max(1, geo.size.height)
                        )
                        runPatchSmartEraser(normRect: norm)
                    }
            )
        }
        .frame(maxHeight: 320)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .padding(.horizontal, 12)
    }

    @ViewBuilder
    private var controlsSection: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 10) {
                switch mode {
                case .superRes:
                    Text("保边超清细节恢复放大")
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.brandText)
                    Picker("放大倍率", selection: $srScale) {
                        Text("2× 超清细节放大").tag(2)
                        Text("4× 极致像素重建").tag(4)
                    }
                    .pickerStyle(.segmented)
                    .onChange(of: srScale) { _ in runActiveAlgorithm() }

                    Text("纹理锐度恢复：\(Int((srDetailStrength * 100).rounded()))%")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                    Slider(value: $srDetailStrength, in: 0.10...1.0, step: 0.05) { editing in
                        if !editing { runActiveAlgorithm() }
                    }

                case .hairMatting:
                    Text("主体与发丝级精细抠图换底")
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.brandText)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(CutoutBackdropPreset.allCases, id: \.self) { bg in
                                Button(bg.label) {
                                    mattingBackdrop = bg
                                    runActiveAlgorithm()
                                }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                                .tint(mattingBackdrop == bg ? StudioTheme.brandPrimary : .gray)
                            }
                        }
                    }
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            Button("保持原比例") {
                                mattingIdPreset = nil
                                runActiveAlgorithm()
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .tint(mattingIdPreset == nil ? StudioTheme.brandPrimary : .gray)

                            ForEach(IdPhotoPreset.allCases, id: \.self) { p in
                                Button(p.label) {
                                    mattingIdPreset = p
                                    runActiveAlgorithm()
                                }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                                .tint(mattingIdPreset == p ? StudioTheme.brandPrimary : .gray)
                            }
                        }
                    }

                case .smartEraser:
                    Text("样本块纹理匹配智能消除")
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.brandText)
                    Text("在上方画面中拖动框选路人、杂物或日期水印，算法将自动搜索周边真实纹理块由外向内无缝修补。")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                    Button("还原至原始画面") {
                        previewImage = sourceImage
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                case .oldPhotoRestore:
                    Text("老照片去折痕划痕与智能自然上色")
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.brandText)
                    Toggle("自动修补白裂折痕与暗色划痕", isOn: $repairScratches)
                        .font(.caption)
                        .onChange(of: repairScratches) { _ in runActiveAlgorithm() }
                    Toggle("黑白/褪色老照片智能自然上色", isOn: $smartColorize)
                        .font(.caption)
                        .onChange(of: smartColorize) { _ in runActiveAlgorithm() }
                    if smartColorize {
                        Text("怀旧暖调平衡：\(Int((warmth * 100).rounded()))")
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.textMuted)
                        Slider(value: $warmth, in: -0.40...0.60, step: 0.05) { editing in
                            if !editing { runActiveAlgorithm() }
                        }
                    }
                }
            }
            .padding(12)
            .background(StudioTheme.card)
            .clipShape(RoundedRectangle(cornerRadius: 12))
            .padding(.horizontal, 12)
        }
    }

    private func runPatchSmartEraser(normRect: CGRect) {
        processing = true
        let cur = previewImage
        Task.detached(priority: .userInitiated) {
            let healed = PhotoViewerNativeEngine.applyMagicEraser(image: cur, normRect: normRect)
            await MainActor.run {
                previewImage = healed
                showOriginalCompare = false
                processing = false
            }
        }
    }

    private func runActiveAlgorithm() {
        guard mode != .smartEraser else { return }
        processing = true
        let src = sourceImage
        let curMode = mode
        let scale = srScale
        let detail = srDetailStrength
        let bg = mattingBackdrop
        let idP = mattingIdPreset
        let fixScratch = repairScratches
        let doColor = smartColorize
        let warm = warmth

        Task.detached(priority: .userInitiated) {
            let out: UIImage
            switch curMode {
            case .superRes:
                out = PhotoViewerNativeEngine.applySuperResolution(image: src, scaleFactor: scale, detailStrength: detail)
            case .hairMatting:
                out = PhotoViewerNativeEngine.applyVisionGuidedHairCutout(image: src, backdrop: bg, idPreset: idP)
            case .oldPhotoRestore:
                out = PhotoViewerNativeEngine.restoreAndColorizeOldPhoto(image: src, repairScratches: fixScratch, colorize: doColor, warmth: warm)
            case .smartEraser:
                out = src
            }
            await MainActor.run {
                previewImage = out
                showOriginalCompare = false
                processing = false
            }
        }
    }
}

// MARK: - 300 DPI Multi-Size Photo Print A4 Layout & AirPrint Sheet

private struct IosMultiUpPrintSheet: View {
    @EnvironmentObject private var studio: StudioStore

    let image: UIImage?
    let onSharePdfURL: (URL) -> Void
    let onNotify: (String) -> Void
    let onClose: () -> Void

    @State private var preset: PhotoPrintLayoutPreset = .oneInch
    @State private var copiesCount: Int = 8
    @State private var includeCropMarks: Bool = true
    @State private var working: Bool = false

    private var currentLayout: A4PrintSheetLayout {
        PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
            preset: preset,
            copiesCount: copiesCount,
            includeCropMarks: includeCropMarks
        )
    }

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("选择 300 DPI 标准相片 / 证件照 A4 拼版规格")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.brandText)

                        LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 6) {
                            ForEach(PhotoPrintLayoutPreset.allCases, id: \.rawValue) { p in
                                let active = preset == p
                                Button {
                                    preset = p
                                    copiesCount = p.maxSlotsPerPage
                                } label: {
                                    Text(p.label)
                                        .font(.caption.weight(active ? .bold : .medium))
                                        .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 8)
                                        .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                        .clipShape(RoundedRectangle(cornerRadius: 8))
                                }
                            }
                        }

                        Text(preset.physicalSpecLabel)
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.textMuted)

                        if preset.maxSlotsPerPage > 1 {
                            Stepper("本页排版张数：\(min(copiesCount, preset.maxSlotsPerPage)) 张", value: $copiesCount, in: 1...preset.maxSlotsPerPage)
                                .font(.caption)
                        }

                        if preset != .fullA4 {
                            Toggle("附带毫米级标准十字裁切角线", isOn: $includeCropMarks)
                                .font(.caption)
                        }
                    }
                    .padding(12)
                    .background(StudioTheme.card)
                    .clipShape(RoundedRectangle(cornerRadius: 14))

                    a4LayoutVisualPreview

                    VStack(spacing: 8) {
                        Button {
                            triggerSystemAirPrint()
                        } label: {
                            Label("直接调用无线打印 (AirPrint)", systemImage: "printer.fill")
                                .font(.callout.bold())
                                .frame(maxWidth: .infinity)
                        }
                        .disabled(image == nil || working)
                        .buttonStyle(.borderedProminent)

                        HStack(spacing: 8) {
                            Button {
                                export300DpiPdf()
                            } label: {
                                Label("导出 300 DPI PDF", systemImage: "doc.richtext")
                                    .font(.caption.bold())
                                    .frame(maxWidth: .infinity)
                            }
                            .disabled(image == nil || working)
                            .buttonStyle(.bordered)

                            Button {
                                save300DpiSheetToPhotos()
                            } label: {
                                Label("存冲印大图到相册", systemImage: "photo.badge.arrow.down")
                                    .font(.caption.bold())
                                    .frame(maxWidth: .infinity)
                            }
                            .disabled(image == nil || working)
                            .buttonStyle(.bordered)
                        }
                    }
                }
                .padding(14)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("300 DPI 多规格相片排版打印")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消", action: onClose)
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private var a4LayoutVisualPreview: some View {
        let layout = currentLayout
        return VStack(spacing: 6) {
            Text("A4 纸张（210×297 mm · 2480×3508 px）实时排版预览")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)

            Canvas { ctx, size in
                let pageAspect = CGFloat(A4PrintSheetLayout.a4WidthPt / A4PrintSheetLayout.a4HeightPt)
                let h = size.height
                let w = h * pageAspect
                let ox = (size.width - w) * 0.5
                let sheetRect = CGRect(x: ox, y: 0, width: w, height: h)
                ctx.fill(Path(sheetRect), with: .color(.white))

                let scaleX = w / CGFloat(A4PrintSheetLayout.a4WidthPt)
                let scaleY = h / CGFloat(A4PrintSheetLayout.a4HeightPt)

                for slot in layout.slots {
                    let r = CGRect(
                        x: ox + CGFloat(slot.xPt) * scaleX,
                        y: CGFloat(slot.yPt) * scaleY,
                        width: CGFloat(slot.widthPt) * scaleX,
                        height: CGFloat(slot.heightPt) * scaleY
                    )
                    ctx.fill(Path(r), with: .color(Color(red: 0.22, green: 0.48, blue: 0.88).opacity(0.24)))
                    ctx.stroke(Path(r), with: .color(Color(red: 0.15, green: 0.38, blue: 0.82)), lineWidth: 1)
                }

                for mk in layout.cropMarks {
                    var p = Path()
                    p.move(to: CGPoint(x: ox + CGFloat(mk.x1Pt) * scaleX, y: CGFloat(mk.y1Pt) * scaleY))
                    p.addLine(to: CGPoint(x: ox + CGFloat(mk.x2Pt) * scaleX, y: CGFloat(mk.y2Pt) * scaleY))
                    ctx.stroke(p, with: .color(.gray), lineWidth: 0.7)
                }
            }
            .frame(height: 230)
            .padding(.vertical, 8)
            .background(StudioTheme.stage)
            .clipShape(RoundedRectangle(cornerRadius: 12))
        }
    }

    private func triggerSystemAirPrint() {
        guard let img = image else { return }
        let p = preset
        let cnt = min(copiesCount, p.maxSlotsPerPage)
        let marks = includeCropMarks
        let pdfData = PhotoViewerNativeEngine.composeA4PrintSheet300DpiPdf(
            images: [img],
            preset: p,
            copiesCount: cnt,
            includeCropMarks: marks
        )
        PhotoViewerNativeEngine.presentAirPrintPdfData(pdfData, jobName: "瞬贴_\(p.label)_A4排版")
        onClose()
    }

    private func export300DpiPdf() {
        guard let img = image else { return }
        working = true
        let p = preset
        let cnt = min(copiesCount, p.maxSlotsPerPage)
        let marks = includeCropMarks
        Task {
            let pdfData = await Task.detached(priority: .userInitiated) {
                PhotoViewerNativeEngine.composeA4PrintSheet300DpiPdf(
                    images: [img],
                    preset: p,
                    copiesCount: cnt,
                    includeCropMarks: marks
                )
            }.value
            let fname = "PinShot_Print_\(p.rawValue)_\(Int(Date().timeIntervalSince1970)).pdf"
            let url = studio.writeExportFile(pdfData, fileName: fname)
            working = false
            onNotify("已生成 300 DPI A4 排版 PDF：\(fname)")
            onSharePdfURL(url)
        }
    }

    private func save300DpiSheetToPhotos() {
        guard let img = image else { return }
        working = true
        let p = preset
        let cnt = min(copiesCount, p.maxSlotsPerPage)
        let marks = includeCropMarks
        Task {
            let sheetImg = await Task.detached(priority: .userInitiated) {
                PhotoViewerNativeEngine.composeA4PrintSheet300DpiImage(
                    images: [img],
                    preset: p,
                    copiesCount: cnt,
                    includeCropMarks: marks
                )
            }.value
            let res = await StudioImageEngine.saveImageToPhotos(sheetImg)
            working = false
            onNotify((try? res.get()) != nil ? "300 DPI A4 排版大图（2480×3508）已保存至相册" : "保存相册失败")
            onClose()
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
