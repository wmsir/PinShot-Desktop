import AVFoundation
import CoreImage
import CoreImage.CIFilterBuiltins
import ImageIO
import PhotosUI
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

// MARK: - Native Engines for Photo Viewer Ultimate Suite

enum PhotoViewerUltimateNativeEngine {
    private static let rawCiContext = CIContext(options: [
        .useSoftwareRenderer: false,
        .workingColorSpace: CGColorSpace(name: CGColorSpace.extendedLinearSRGB) as Any
    ])

    // MARK: 1. Apple CIRAWFilter Native Sensor Demosaic & Tone Pipeline

    static func developRawOrPhoto(
        rawData: Data?,
        fileURL: URL?,
        extensionHint: String,
         fallbackImage: UIImage?,
        params: RawDevelopParameters,
        maxDimension: CGFloat = 2200
    ) -> (image: UIImage, histogram: PhotoHistogram, usedNativeRawSensor: Bool)? {
        var ciOutput: CIImage? = nil
        var usedRawSensor = false
        let cleanExt = extensionHint.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". "))
        let utiHint = UTType(filenameExtension: cleanExt)?.identifier

        if let url = fileURL, CameraRawFormatDetector.isCameraRawExtension(cleanExt),
           let rawFilter = CIRAWFilter(imageURL: url) {
            configureCIRAWFilter(rawFilter, params: params)
            ciOutput = rawFilter.outputImage
            usedRawSensor = (ciOutput != nil)
        }
        if ciOutput == nil, let data = rawData, !data.isEmpty,
           let rawFilter = CIRAWFilter(imageData: data, identifierHint: utiHint ?? cleanExt) {
            configureCIRAWFilter(rawFilter, params: params)
            ciOutput = rawFilter.outputImage
            usedRawSensor = (ciOutput != nil)
        }

        // Fallback CoreImage linear tone & WB pipeline for non-RAW images or unsupported vendor variants
        if ciOutput == nil {
            if let data = rawData, let baseCi = CIImage(data: data) {
                ciOutput = applyFallbackCoreImageDevelop(to: baseCi, params: params)
            } else if let fb = fallbackImage, let cg = StudioImageEngine.normalizeOrientation(fb, maxDimension: maxDimension).cgImage {
                ciOutput = applyFallbackCoreImageDevelop(to: CIImage(cgImage: cg), params: params)
            }
        }

        guard var working = ciOutput else { return nil }

        // Secondary Highlight/Shadow & Contrast/Saturation refinement
        if abs(params.highlights) > 0.01 || abs(params.shadows) > 0.01 {
            let hs = CIFilter.highlightShadowAdjust()
            hs.inputImage = working
            hs.highlightAmount = Float(max(0.1, min(1.0, 1.0 + params.highlights)))
            hs.shadowAmount = Float(max(-1.0, min(1.0, params.shadows)))
            if let out = hs.outputImage { working = out }
        }
        if abs(params.contrast) > 0.01 || abs(params.saturation) > 0.01 {
            let cc = CIFilter.colorControls()
            cc.inputImage = working
            cc.contrast = Float(max(0.3, min(2.2, 1.0 + params.contrast)))
            cc.saturation = Float(max(0.0, min(2.2, 1.0 + params.saturation)))
            if let out = cc.outputImage { working = out }
        }

        let extent = working.extent
        guard extent.width >= 2, extent.height >= 2, extent.width.isFinite, extent.height.isFinite else {
            return nil
        }
        let maxSide = max(extent.width, extent.height)
        if maxSide > maxDimension {
            let scale = maxDimension / maxSide
            working = working.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
        }

        let finalExtent = working.extent.integral
        guard let cgImg = rawCiContext.createCGImage(working, from: finalExtent) else { return nil }
        let uiImg = UIImage(cgImage: cgImg, scale: 1.0, orientation: .up)

        let small = StudioImageEngine.normalizeOrientation(uiImg, maxDimension: 360)
        let hist: PhotoHistogram
        if let (rgba, w, h) = StudioImageEngine.rgbaData(from: small) {
            hist = PhotoViewerAlgorithms.computeHistogram(rgba: rgba, width: w, height: h)
        } else {
            hist = PhotoHistogram(
                r: [Int](repeating: 0, count: 256),
                g: [Int](repeating: 0, count: 256),
                b: [Int](repeating: 0, count: 256),
                luma: [Int](repeating: 0, count: 256),
                maxCount: 1
            )
        }
        return (uiImg, hist, usedRawSensor)
    }

    private static func configureCIRAWFilter(_ filter: CIRAWFilter, params: RawDevelopParameters) {
        filter.exposure = Float(params.exposureEv)
        filter.neutralTemperature = Float(max(2000.0, min(12000.0, params.temperatureKelvin)))
        filter.neutralTint = Float(max(-150.0, min(150.0, params.tint)))
        filter.boostAmount = Float(max(0.0, min(1.0, params.boostAmount)))
        filter.sharpnessAmount = Float(max(0.0, min(1.0, params.sharpness)))
        filter.luminanceNoiseReductionAmount = Float(max(0.0, min(1.0, params.luminanceNoiseReduction)))
        filter.colorNoiseReductionAmount = Float(max(0.0, min(1.0, params.colorNoiseReduction)))
    }

    private static func applyFallbackCoreImageDevelop(to input: CIImage, params: RawDevelopParameters) -> CIImage {
        var ci = input
        if abs(params.exposureEv) > 0.01 {
            let expF = CIFilter.exposureAdjust()
            expF.inputImage = ci
            expF.ev = Float(params.exposureEv)
            if let o = expF.outputImage { ci = o }
        }
        if abs(params.temperatureKelvin - 5500.0) > 25.0 || abs(params.tint) > 0.5 {
            let wb = CIFilter.temperatureAndTint()
            wb.inputImage = ci
            wb.neutral = CIVector(x: 5500, y: 0)
            wb.targetNeutral = CIVector(x: CGFloat(params.temperatureKelvin), y: CGFloat(params.tint))
            if let o = wb.outputImage { ci = o }
        }
        if params.sharpness > 0.02 {
            let sh = CIFilter.sharpenLuminance()
            sh.inputImage = ci
            sh.sharpness = Float(params.sharpness * 0.9)
            if let o = sh.outputImage { ci = o }
        }
        if params.luminanceNoiseReduction > 0.02 {
            let nr = CIFilter.noiseReduction()
            nr.inputImage = ci
            nr.noiseLevel = Float(params.luminanceNoiseReduction * 0.05)
            nr.sharpness = Float(max(0.2, params.sharpness))
            if let o = nr.outputImage { ci = o }
        }
        return ci
    }

    // MARK: 2. Multi-Photo Animated GIF Synthesizer (ImageIO CGImageDestination + Pure-Swift GIF89a)

    static func synthesizeAnimatedGifData(
        images: [UIImage],
        fps: Int,
        boomerang: Bool,
        maxEdge: CGFloat = 640
    ) -> Data? {
        guard images.count >= 2 else { return nil }
        var ordered = images
        if boomerang && images.count >= 3 {
            for idx in stride(from: images.count - 2, through: 1, by: -1) {
                ordered.append(images[idx])
            }
        }
        let clampedFps = max(1, min(20, fps))
        let delaySec = 1.0 / Double(clampedFps)

        if let nativeGif = PhotoViewerNativeEngine.encodeAnimatedGIFWithImageIO(
            images: ordered,
            frameDelaySec: delaySec,
            loopCount: 0,
            maxEdge: maxEdge
        ) {
            return nativeGif
        }

        // Pure-Swift GIF89a core fallback
        let rgbaFrames: [(rgba: Data, width: Int, height: Int)] = images.compactMap { img in
            let norm = StudioImageEngine.normalizeOrientation(img, maxDimension: maxEdge)
            guard let (d, w, h) = StudioImageEngine.rgbaData(from: norm) else { return nil }
            return (d, w, h)
        }
        return try? PhotoCreativeStudioCore.synthesizeMultiPhotoGif89a(
            frames: rgbaFrames,
            maxEdge: Int(maxEdge),
            fps: clampedFps,
            boomerang: boomerang
        ).get()
    }

    // MARK: 3. 2x2 / 2x3 / 3x3 Social Grid Slicer

    static func sliceImageForSocialGrid(
        source: UIImage,
        preset: SocialGridSlicerPreset,
        squareTiles: Bool = true
    ) -> [UIImage] {
        let norm = StudioImageEngine.normalizeOrientation(source, maxDimension: 2400)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return [] }
        let tiles = PhotoCreativeStudioCore.sliceRgbaIntoSocialGrid(
            rgba: rgba,
            width: w,
            height: h,
            preset: preset,
            squareTiles: squareTiles
        )
        return tiles.compactMap { tile in
            StudioImageEngine.image(fromRgba: tile.rgba, width: tile.widthPx, height: tile.heightPx)
        }
    }

    // MARK: 4. 6 Editorial Magazine Collage Templates Renderer

    static func renderMagazineCollage(
        images: [UIImage],
        template: MagazineCollageTemplate,
        headline: String,
        deck: String,
        canvasWidth: CGFloat = 1440
    ) -> UIImage? {
        guard !images.isEmpty else { return nil }
        let spec = PhotoCreativeStudioCore.magazineTemplateSpec(template)
        let cw = max(600, min(2400, canvasWidth))
        let ch = max(600, min(3200, cw / CGFloat(spec.aspectWidthOverHeight)))
        let size = CGSize(width: cw, height: ch)
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0

        return UIGraphicsImageRenderer(size: size, format: fmt).image { ctx in
            let cg = ctx.cgContext
            let bgColor = UIColor(pinHex: spec.backgroundHex, fallback: .white)
            let accentColor = UIColor(pinHex: spec.accentHex, fallback: .black)

            bgColor.setFill()
            cg.fill(CGRect(origin: .zero, size: size))

            // Cinema sprocket accents for film strip template
            if template == .filmCinemaStrip {
                UIColor(white: 1.0, alpha: 0.14).setFill()
                let holeW: CGFloat = cw * 0.022
                let holeH: CGFloat = ch * 0.016
                var hy: CGFloat = ch * 0.12
                while hy < ch * 0.94 {
                    UIBezierPath(roundedRect: CGRect(x: cw * 0.022, y: hy, width: holeW, height: holeH), cornerRadius: 3).fill()
                    UIBezierPath(roundedRect: CGRect(x: cw - cw * 0.022 - holeW, y: hy, width: holeW, height: holeH), cornerRadius: 3).fill()
                    hy += holeH * 2.1
                }
            }

            // Editorial Masthead Title & Subtitle
            let titleText = (headline.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? spec.defaultHeadline : headline) as NSString
            let deckText = (deck.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? spec.defaultDeck : deck) as NSString
            let titleFont = UIFont.systemFont(ofSize: cw * 0.044, weight: .heavy)
            let deckFont = UIFont.systemFont(ofSize: cw * 0.020, weight: .medium)

            titleText.draw(
                at: CGPoint(x: cw * 0.055, y: ch * 0.036),
                withAttributes: [.font: titleFont, .foregroundColor: accentColor]
            )
            deckText.draw(
                at: CGPoint(x: cw * 0.056, y: ch * 0.088),
                withAttributes: [.font: deckFont, .foregroundColor: accentColor.withAlphaComponent(0.72)]
            )

            // Draw photo slots
            for slot in spec.slots {
                let srcImg = StudioImageEngine.normalizeOrientation(images[slot.index % images.count], maxDimension: 1600)
                let rect = CGRect(
                    x: CGFloat(slot.normX) * cw,
                    y: CGFloat(slot.normY) * ch,
                    width: CGFloat(slot.normW) * cw,
                    height: CGFloat(slot.normH) * ch
                )
                let radius = CGFloat(slot.cornerRadiusNorm) * min(cw, ch)

                // Floating card frame for overlapping editorial inset or polaroid
                if (template == .editorialCover && slot.index == 1) || template == .polaroidStory {
                    cg.saveGState()
                    cg.setShadow(offset: CGSize(width: 0, height: 8), blur: 18, color: UIColor.black.withAlphaComponent(0.22).cgColor)
                    UIColor.white.setFill()
                    UIBezierPath(roundedRect: rect.insetBy(dx: -8, dy: -8), cornerRadius: radius + 4).fill()
                    cg.restoreGState()
                }

                cg.saveGState()
                UIBezierPath(roundedRect: rect, cornerRadius: radius).addClip()
                let scale = max(rect.width / max(1, srcImg.size.width), rect.height / max(1, srcImg.size.height))
                let dw = srcImg.size.width * scale
                let dh = srcImg.size.height * scale
                srcImg.draw(in: CGRect(x: rect.midX - dw * 0.5, y: rect.midY - dh * 0.5, width: dw, height: dh))
                cg.restoreGState()
            }
        }
    }

    // MARK: 5. PSD Layer Compositor & Single-Layer Transparent PNG Exporter

    static func renderPsdComposite(document: PsdDecodedDocument, visibleIndices: Set<Int>) -> UIImage? {
        let comp = PsdDocumentDecoder.compositeVisibleLayers(document: document, visibleIndices: visibleIndices)
        return StudioImageEngine.image(fromRgba: comp.rgba, width: comp.width, height: comp.height)
    }

    static func exportPsdSingleLayerPng(
        document: PsdDecodedDocument,
        layerIndex: Int,
        fullCanvasSize: Bool = false
    ) -> (pngData: Data, image: UIImage)? {
        guard let extracted = PsdDocumentDecoder.extractSingleLayerTransparentRgba(
            document: document,
            layerIndex: layerIndex,
            fullCanvasSize: fullCanvasSize
        ),
        let uiImg = StudioImageEngine.image(fromRgba: extracted.rgba, width: extracted.width, height: extracted.height),
        let png = uiImg.pngData() else {
            return nil
        }
        return (png, uiImg)
    }
}

// MARK: - 1. Direct .zip / .cbz Comic & Photo Archive Reader Sheet (Zero Disk Extraction)

struct IosArchiveDirectReaderSheet: View {
    @Environment(\.dismiss) private var dismiss

    let archiveURL: URL
    let onNotify: (String) -> Void

    @State private var archiveIndex: ZipDirectArchiveIndex? = nil
    @State private var currentIndex: Int = 0
    @State private var currentImage: UIImage? = nil
    @State private var pageCache: [Int: UIImage] = [:]
    @State private var rightToLeftMangaMode: Bool = false
    @State private var showThumbDrawer: Bool = false
    @State private var zoomScale: CGFloat = 1.0
    @State private var errorText: String = ""
    @State private var loading: Bool = true

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if loading {
                    Spacer()
                    ProgressView("正在流式读取压缩包目录索引…")
                        .foregroundStyle(StudioTheme.textMuted)
                    Spacer()
                } else if !errorText.isEmpty {
                    Spacer()
                    Text(errorText)
                        .font(.callout)
                        .foregroundStyle(StudioTheme.danger)
                        .multilineTextAlignment(.center)
                        .padding(24)
                    Spacer()
                } else if let index = archiveIndex {
                    stageView(index: index)
                    if showThumbDrawer {
                        entryJumpStrip(index: index)
                    }
                    bottomControlBar(index: index)
                }
            }
            .background(StudioTheme.stage)
            .navigationTitle(archiveIndex?.archiveName ?? "压缩包直读看图")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(rightToLeftMangaMode ? "日漫右翻左" : "标准左翻右") {
                        rightToLeftMangaMode.toggle()
                    }
                    .font(.caption)
                }
            }
            .task {
                openArchiveIndex()
            }
        }
        .preferredColorScheme(.dark)
    }

    private func stageView(index: ZipDirectArchiveIndex) -> some View {
        GeometryReader { geo in
            ZStack {
                StudioTheme.stage

                if let img = currentImage {
                    Image(uiImage: img)
                        .resizable()
                        .scaledToFit()
                        .scaleEffect(zoomScale)
                        .frame(width: geo.size.width, height: geo.size.height)
                        .gesture(
                            MagnificationGesture()
                                .onChanged { val in
                                    zoomScale = max(1.0, min(6.0, val))
                                }
                                .onEnded { _ in
                                    if zoomScale < 1.05 { zoomScale = 1.0 }
                                }
                        )
                        .simultaneousGesture(
                            DragGesture(minimumDistance: 35)
                                .onEnded { g in
                                    guard zoomScale <= 1.08 else { return }
                                    if abs(g.translation.width) > 48 {
                                        let swipeLeft = g.translation.width < 0
                                        let delta: Int
                                        if rightToLeftMangaMode {
                                            delta = swipeLeft ? -1 : 1
                                        } else {
                                            delta = swipeLeft ? 1 : -1
                                        }
                                        jumpToPage(currentIndex + delta, in: index)
                                    }
                                }
                        )
                        .onTapGesture(count: 2) {
                            zoomScale = zoomScale > 1.2 ? 1.0 : 2.4
                        }
                } else {
                    ProgressView("正在内存流式解码本页…")
                        .foregroundStyle(StudioTheme.textMuted)
                }

                // Entry title pill
                if currentIndex < index.entries.count {
                    let entry = index.entries[currentIndex]
                    VStack {
                        HStack {
                            Text("\(currentIndex + 1) / \(index.entries.count) · \(entry.displayName) · 免解压直读")
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.white)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(Color.black.opacity(0.72))
                                .clipShape(Capsule())
                            Spacer()
                        }
                        .padding(10)
                        Spacer()
                    }
                }
            }
        }
    }

    private func entryJumpStrip(index: ZipDirectArchiveIndex) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(index.entries.prefix(200)) { entry in
                    let isCur = entry.index == currentIndex
                    Button {
                        jumpToPage(entry.index, in: index)
                    } label: {
                        VStack(spacing: 2) {
                            Text("P\(entry.index + 1)")
                                .font(.caption2.bold())
                                .foregroundStyle(isCur ? .white : StudioTheme.brandText)
                            Text(entry.displayName)
                                .font(.system(size: 9))
                                .foregroundStyle(isCur ? Color.white.opacity(0.9) : StudioTheme.textMuted)
                                .lineLimit(1)
                                .frame(width: 68)
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 6)
                        .background(isCur ? StudioTheme.brandPrimary : StudioTheme.elevated)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                    }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
        }
        .background(StudioTheme.card)
    }

    private func bottomControlBar(index: ZipDirectArchiveIndex) -> some View {
        VStack(spacing: 6) {
            if index.entries.count > 1 {
                Slider(
                    value: Binding(
                        get: { Double(currentIndex) },
                        set: { jumpToPage(Int($0.rounded()), in: index) }
                    ),
                    in: 0...Double(max(1, index.entries.count - 1)),
                    step: 1
                )
                .padding(.horizontal, 14)
            }

            HStack(spacing: 10) {
                Button("上一页") {
                    jumpToPage(currentIndex - 1, in: index)
                }
                .disabled(currentIndex <= 0)
                .buttonStyle(.bordered)
                .controlSize(.small)

                Button(showThumbDrawer ? "收起目录" : "选页目录(\(index.entries.count))") {
                    showThumbDrawer.toggle()
                }
                .buttonStyle(.bordered)
                .controlSize(.small)

                Button("存本页到相册") {
                    guard let img = currentImage else { return }
                    Task {
                        let res = await StudioImageEngine.saveImageToPhotos(img)
                        onNotify((try? res.get()) != nil ? "已保存压缩包第 \(currentIndex + 1) 页至相册" : "保存相册失败")
                    }
                }
                .disabled(currentImage == nil)
                .buttonStyle(.borderedProminent)
                .controlSize(.small)

                Button("下一页") {
                    jumpToPage(currentIndex + 1, in: index)
                }
                .disabled(currentIndex >= index.entries.count - 1)
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
            .padding(.bottom, 8)
        }
        .padding(.top, 6)
        .background(StudioTheme.card)
    }

    private func openArchiveIndex() {
        let url = archiveURL
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                ZipDirectArchiveReader.inspectArchive(at: url)
            }.value
            loading = false
            switch res {
            case .success(let idx):
                archiveIndex = idx
                jumpToPage(0, in: idx)
            case .failure(let err):
                errorText = err.localizedDescription
            }
        }
    }

    private func jumpToPage(_ target: Int, in index: ZipDirectArchiveIndex) {
        guard !index.entries.isEmpty else { return }
        let clamped = max(0, min(index.entries.count - 1, target))
        currentIndex = clamped
        zoomScale = 1.0

        if let cached = pageCache[clamped] {
            currentImage = cached
            prefetchNeighbor(clamped + 1, in: index)
            return
        }

        currentImage = nil
        let entry = index.entries[clamped]
        let url = archiveURL
        Task {
            let decoded: UIImage? = await Task.detached(priority: .userInitiated) {
                guard case .success(let bytes) = ZipDirectArchiveReader.readEntryData(at: url, entry: entry) else {
                    return nil
                }
                return PhotoViewerNativeEngine.decodeDownsampledImage(data: bytes, maxPixel: 2400)
            }.value
            if let decoded {
                // Bounded 6-page in-memory cache so RAM stays lean even on 500-page comic books
                if pageCache.count >= 6 {
                    let keysToRemove = pageCache.keys.filter { abs($0 - clamped) > 2 }
                    for k in keysToRemove { pageCache.removeValue(forKey: k) }
                }
                pageCache[clamped] = decoded
                if currentIndex == clamped {
                    currentImage = decoded
                }
                prefetchNeighbor(clamped + 1, in: index)
            }
        }
    }

    private func prefetchNeighbor(_ neighborIdx: Int, in index: ZipDirectArchiveIndex) {
        guard neighborIdx >= 0, neighborIdx < index.entries.count, pageCache[neighborIdx] == nil else { return }
        let entry = index.entries[neighborIdx]
        let url = archiveURL
        Task {
            let img: UIImage? = await Task.detached(priority: .utility) {
                guard case .success(let bytes) = ZipDirectArchiveReader.readEntryData(at: url, entry: entry) else {
                    return nil
                }
                return PhotoViewerNativeEngine.decodeDownsampledImage(data: bytes, maxPixel: 2200)
            }.value
            if let img {
                pageCache[neighborIdx] = img
            }
        }
    }
}

// MARK: - 2. Multi-Photo Animated GIF + 2x2/2x3/3x3 Social Grid Slicer + 6 Magazine Collages Sheet

struct IosCreativeGifGridCollageSheet: View {
    private enum CreativeTab: Int, CaseIterable {
        case gifMaker = 0
        case socialGridSlicer = 1
        case magazineCollage = 2

        var label: String {
            switch self {
            case .gifMaker: return "多图合GIF"
            case .socialGridSlicer: return "九宫格切图"
            case .magazineCollage: return "杂志拼图"
            }
        }
    }

    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore

    let initialImages: [UIImage]
    let onShareURL: (URL) -> Void
    let onNotify: (String) -> Void

    @State private var tab: CreativeTab = .magazineCollage
    @State private var photos: [UIImage] = []
    @State private var showPicker: Bool = false
    @State private var pickerItems: [PhotosPickerItem] = []

    // GIF state
    @State private var gifFps: Double = 4
    @State private var gifBoomerang: Bool = false
    @State private var gifPreviewIdx: Int = 0

    // Social Grid Slicer state
    @State private var slicePreset: SocialGridSlicerPreset = .grid3x3
    @State private var squareCropTiles: Bool = true
    @State private var slicedTiles: [UIImage] = []
    @State private var useCustomGridV18: Bool = false
    @State private var customGridRows: Int = 3
    @State private var customGridCols: Int = 3
    @State private var customCornerRadius: Double = 12
    @State private var customGapPx: Double = 8
    @State private var customPosterPreview: UIImage? = nil
    @State private var longImageAspect: LongImagePageAspectV18 = .ratio3x4
    @State private var smartLongPages: [UIImage] = []

    // Magazine Collage state
    @State private var magTemplate: MagazineCollageTemplate = .editorialCover
    @State private var magHeadline: String = ""
    @State private var magDeck: String = ""
    @State private var magPreview: UIImage? = nil
    @State private var working: Bool = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                Picker("创意模式", selection: $tab) {
                    ForEach(CreativeTab.allCases, id: \.rawValue) { t in
                        Text(t.label).tag(t)
                    }
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 12)
                .onChange(of: tab) { _ in refreshPreviews() }

                ScrollView(.vertical, showsIndicators: true) {
                    VStack(spacing: 12) {
                        selectedPhotosStrip

                        switch tab {
                        case .gifMaker:
                            gifMakerPanel
                        case .socialGridSlicer:
                            socialGridSlicerPanel
                        case .magazineCollage:
                            magazineCollagePanel
                        }
                    }
                    .padding(12)
                }
            }
            .padding(.top, 8)
            .background(StudioTheme.canvas)
            .navigationTitle("动态 GIF · 宫格切图 · 杂志拼图")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .photosPicker(isPresented: $showPicker, selection: $pickerItems, maxSelectionCount: 16, matching: .images)
            .onChange(of: pickerItems) { items in
                guard !items.isEmpty else { return }
                let snap = items
                pickerItems = []
                Task {
                    var added: [UIImage] = []
                    for it in snap {
                        if let d = try? await it.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                            added.append(StudioImageEngine.normalizeOrientation(img, maxDimension: 1800))
                        }
                    }
                    if !added.isEmpty {
                        photos.append(contentsOf: added)
                        refreshPreviews()
                    }
                }
            }
            .task(id: "\(tab.rawValue)-\(Int(gifFps))-\(photos.count)") {
                guard tab == .gifMaker, photos.count >= 2 else { return }
                while !Task.isCancelled {
                    let ns = UInt64((1.0 / max(1.0, gifFps)) * 1_000_000_000)
                    try? await Task.sleep(nanoseconds: ns)
                    guard !Task.isCancelled else { break }
                    gifPreviewIdx = (gifPreviewIdx + 1) % max(1, photos.count)
                }
            }
            .onAppear {
                photos = initialImages
                refreshPreviews()
            }
        }
        .preferredColorScheme(.dark)
    }

    private var selectedPhotosStrip: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("素材队列（已选 \(photos.count) 张）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Spacer()
                Button("+ 添加相册图片") { showPicker = true }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.mini)
                if !photos.isEmpty {
                    Button("清空", role: .destructive) {
                        photos.removeAll()
                        slicedTiles.removeAll()
                        magPreview = nil
                    }
                    .font(.caption2)
                }
            }

            if photos.isEmpty {
                Text("点击右上角「添加相册图片」导入素材。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(Array(photos.enumerated()), id: \.offset) { idx, img in
                            ZStack(alignment: .topTrailing) {
                                Image(uiImage: img)
                                    .resizable()
                                    .scaledToFill()
                                    .frame(width: 56, height: 56)
                                    .clipped()
                                    .clipShape(RoundedRectangle(cornerRadius: 7))
                                Button {
                                    photos.remove(at: idx)
                                    refreshPreviews()
                                } label: {
                                    Image(systemName: "xmark.circle.fill")
                                        .font(.caption2)
                                        .foregroundStyle(.white)
                                        .background(Color.black.opacity(0.6))
                                        .clipShape(Circle())
                                }
                                .padding(2)
                            }
                        }
                    }
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private var gifMakerPanel: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !photos.isEmpty {
                let safeIdx = max(0, min(photos.count - 1, gifPreviewIdx))
                Image(uiImage: photos[safeIdx])
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: 240)
                    .background(StudioTheme.stage)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
            }

            Text("播放帧率：\(Int(gifFps)) 帧/秒")
                .font(.caption)
            Slider(value: $gifFps, in: 1...15, step: 1)

            Toggle("往返循环动效（正序播放后平滑倒放）", isOn: $gifBoomerang)
                .font(.caption)

            Button {
                exportSynthesizedGif()
            } label: {
                Label(working ? "正在合成高清 GIF…" : "一键合成并导出动态 GIF", systemImage: "sparkles.tv")
                    .font(.callout.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(photos.count < 2 || working)
            .buttonStyle(.borderedProminent)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private var socialGridSlicerPanel: some View {
        VStack(alignment: .leading, spacing: 10) {
            Picker("切图规格", selection: $slicePreset) {
                ForEach(SocialGridSlicerPreset.allCases, id: \.rawValue) { p in
                    Text(p.label).tag(p)
                }
            }
            .pickerStyle(.segmented)
            .onChange(of: slicePreset) { _ in recomputeSocialSlices() }

            Toggle("居中裁切为标准正方形单格（社交动态零错位）", isOn: $squareCropTiles)
                .font(.caption)
                .onChange(of: squareCropTiles) { _ in recomputeSocialSlices() }

            if !slicedTiles.isEmpty {
                let cols = Array(repeating: GridItem(.flexible(), spacing: 4), count: slicePreset.cols)
                LazyVGrid(columns: cols, spacing: 4) {
                    ForEach(Array(slicedTiles.enumerated()), id: \.offset) { idx, tile in
                        ZStack(alignment: .topLeading) {
                            Image(uiImage: tile)
                                .resizable()
                                .scaledToFit()
                                .clipShape(RoundedRectangle(cornerRadius: 4))
                            Text("#\(idx + 1)")
                                .font(.system(size: 10, weight: .bold))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 2)
                                .background(Color.black.opacity(0.65))
                                .clipShape(Capsule())
                                .padding(4)
                        }
                    }
                }
                .padding(6)
                .background(StudioTheme.stage)
                .clipShape(RoundedRectangle(cornerRadius: 10))
            }

            Button {
                saveAllSlicesToPhotos()
            } label: {
                Label(working ? "正在按序写入相册…" : "按 1~\(slicedTiles.count) 顺序批量保存到相册", systemImage: "square.grid.3x3.fill")
                    .font(.callout.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(slicedTiles.isEmpty || working)
            .buttonStyle(.borderedProminent)

            Divider()

            customGridAndSmartLongCutterSection
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private var customGridAndSmartLongCutterSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("自由 N×M 宫格切图 (1~12) & 圆角海报相框")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            HStack {
                Stepper("行数：\(customGridRows)", value: $customGridRows, in: 1...12)
                    .font(.caption)
                Stepper("列数：\(customGridCols)", value: $customGridCols, in: 1...12)
                    .font(.caption)
            }

            HStack {
                Text("圆角 \(Int(customCornerRadius))px").font(.caption2)
                Slider(value: $customCornerRadius, in: 0...48, step: 2)
                Text("间距 \(Int(customGapPx))px").font(.caption2)
                Slider(value: $customGapPx, in: 0...32, step: 2)
            }

            Button {
                runCustomGridSliceV18()
            } label: {
                Label("生成 \(customGridRows)×\(customGridCols) 自由宫格与圆角海报", systemImage: "rectangle.split.3x3")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(photos.isEmpty || working)
            .buttonStyle(.bordered)

            if let poster = customPosterPreview {
                Image(uiImage: poster)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: 200)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                Button("保存圆角宫格海报到相册") {
                    Task {
                        _ = await StudioImageEngine.saveImageToPhotos(poster)
                        onNotify("已保存圆角宫格海报到相册")
                    }
                }
                .font(.caption.bold())
                .buttonStyle(.borderedProminent)
            }

            Divider()

            Text("长图防断字智能分页切割（自动避开文字行）")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            Picker("目标分页比例", selection: $longImageAspect) {
                ForEach(LongImagePageAspectV18.allCases, id: \.rawValue) { asp in
                    Text(asp.rawValue).tag(asp)
                }
            }
            .pickerStyle(.segmented)

            Button {
                runSmartLongImageCutV18()
            } label: {
                Label("智能寻缝切分长图 (\(longImageAspect.rawValue))", systemImage: "scissors")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(photos.isEmpty || working)
            .buttonStyle(.borderedProminent)

            if !smartLongPages.isEmpty {
                Text("已防断字切分为 \(smartLongPages.count) 页").font(.caption2).foregroundStyle(StudioTheme.success)
                Button("将 \(smartLongPages.count) 页长图切片全部存入相册") {
                    Task {
                        var ok = 0
                        for pg in smartLongPages {
                            if (try? await StudioImageEngine.saveImageToPhotos(pg).get()) != nil { ok += 1 }
                        }
                        onNotify("已保存 \(ok)/\(smartLongPages.count) 页智能切片到相册")
                    }
                }
                .font(.caption.bold())
                .buttonStyle(.bordered)
            }
        }
    }

    private func runCustomGridSliceV18() {
        guard let src = photos.first else { return }
        let cfg = CustomGridSliceConfigV18(
            rows: customGridRows,
            cols: customGridCols,
            cornerRadiusPx: Int(customCornerRadius),
            outerPaddingPx: 16,
            gapPx: Int(customGapPx),
            backgroundHex: "#FFFFFF"
        )
        if let res = PhotoViewerNativeEngine.sliceCustomGridImages(image: src, config: cfg) {
            slicedTiles = res.tiles
            customPosterPreview = res.poster
            onNotify("已切分为 \(customGridRows)×\(customGridCols) 共 \(res.tiles.count) 格并生成圆角海报")
        }
    }

    private func runSmartLongImageCutV18() {
        guard let src = photos.first else { return }
        if let res = PhotoViewerNativeEngine.sliceLongImageSmartPages(image: src, aspect: longImageAspect) {
            smartLongPages = res.pages
            onNotify("长图智能避字切割完成：共 \(res.pages.count) 页")
        }
    }

    private var magazineCollagePanel: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("选择 6 款杂志级画册版式")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(MagazineCollageTemplate.allCases, id: \.rawValue) { tpl in
                        let active = magTemplate == tpl
                        Button {
                            magTemplate = tpl
                            recomputeMagazinePreview()
                        } label: {
                            Text("\(tpl.label)(\(tpl.slotCount)图)")
                                .font(.caption.weight(active ? .bold : .medium))
                                .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                                .padding(.horizontal, 11)
                                .padding(.vertical, 7)
                                .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                                .clipShape(Capsule())
                        }
                    }
                }
            }

            HStack(spacing: 8) {
                TextField("自定义刊头主标题（留空用默认）", text: $magHeadline)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                    .onChange(of: magHeadline) { _ in recomputeMagazinePreview() }

                TextField("副标题手记", text: $magDeck)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                    .onChange(of: magDeck) { _ in recomputeMagazinePreview() }
            }

            if let preview = magPreview {
                Image(uiImage: preview)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: 300)
                    .background(StudioTheme.stage)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
            }

            HStack(spacing: 8) {
                Button {
                    guard let out = magPreview else { return }
                    Task {
                        let res = await StudioImageEngine.saveImageToPhotos(out)
                        onNotify((try? res.get()) != nil ? "杂志海报拼图已保存至系统相册" : "保存失败")
                        dismiss()
                    }
                } label: {
                    Label("保存相册", systemImage: "photo.badge.arrow.down")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .disabled(magPreview == nil)
                .buttonStyle(.borderedProminent)

                Button {
                    guard let out = magPreview, let url = studio.writeImageFile(out, prefix: "mag_collage") else { return }
                    dismiss()
                    onShareURL(url)
                } label: {
                    Label("分享高清原图", systemImage: "square.and.arrow.up")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .disabled(magPreview == nil)
                .buttonStyle(.bordered)
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private func refreshPreviews() {
        if tab == .socialGridSlicer {
            recomputeSocialSlices()
        } else if tab == .magazineCollage {
            recomputeMagazinePreview()
        }
    }

    private func recomputeSocialSlices() {
        guard let first = photos.first else {
            slicedTiles = []
            return
        }
        let p = slicePreset
        let sq = squareCropTiles
        Task.detached(priority: .userInitiated) {
            let tiles = PhotoViewerUltimateNativeEngine.sliceImageForSocialGrid(source: first, preset: p, squareTiles: sq)
            await MainActor.run { slicedTiles = tiles }
        }
    }

    private func recomputeMagazinePreview() {
        guard !photos.isEmpty else {
            magPreview = nil
            return
        }
        let imgs = photos
        let tpl = magTemplate
        let h = magHeadline
        let d = magDeck
        Task.detached(priority: .userInitiated) {
            let rendered = PhotoViewerUltimateNativeEngine.renderMagazineCollage(
                images: imgs,
                template: tpl,
                headline: h,
                deck: d
            )
            await MainActor.run { magPreview = rendered }
        }
    }

    private func exportSynthesizedGif() {
        guard photos.count >= 2 else { return }
        working = true
        let imgs = photos
        let fps = Int(gifFps)
        let boom = gifBoomerang
        Task {
            let gifData = await Task.detached(priority: .userInitiated) {
                PhotoViewerUltimateNativeEngine.synthesizeAnimatedGifData(images: imgs, fps: fps, boomerang: boom)
            }.value
            working = false
            guard let gifData else {
                onNotify("合成动态 GIF 失败")
                return
            }
            let fname = "PinShot_Animated_\(Int(Date().timeIntervalSince1970)).gif"
            let url = studio.writeExportFile(gifData, fileName: fname)
            onNotify("动态 GIF 已生成：\(fname)")
            dismiss()
            onShareURL(url)
        }
    }

    private func saveAllSlicesToPhotos() {
        guard !slicedTiles.isEmpty else { return }
        working = true
        let tiles = slicedTiles
        Task {
            var ok = 0
            for tile in tiles {
                if (try? await StudioImageEngine.saveImageToPhotos(tile).get()) != nil {
                    ok += 1
                }
            }
            working = false
            onNotify("已按九宫格发布顺序保存 \(ok)/\(tiles.count) 张切图至系统相册")
            dismiss()
        }
    }
}

// MARK: - 3. 2 / 3 / 4-Up Synchronized Pinch-Zoom & Pan Photo Compare Sheet

struct IosMultiPhotoSyncCompareSheet: View {
    @Environment(\.dismiss) private var dismiss

    let initialImages: [UIImage]
    let onNotify: (String) -> Void

    @State private var images: [UIImage] = []
    @State private var layout: MultiCompareLayoutPreset = .twoHorizontal
    @State private var viewport = SynchronizedCompareViewport()
    @State private var baseViewport = SynchronizedCompareViewport()
    @State private var showPicker: Bool = false
    @State private var pickerItems: [PhotosPickerItem] = []

    private var availableLayouts: [MultiCompareLayoutPreset] {
        switch images.count {
        case 3: return [.threeColumns, .threeHeroTop]
        case 4: return [.fourQuad]
        default: return [.twoHorizontal, .twoVertical]
        }
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 8) {
                HStack(spacing: 8) {
                    Picker("对比布局", selection: $layout) {
                        ForEach(availableLayouts, id: \.rawValue) { l in
                            Text(l.label).tag(l)
                        }
                    }
                    .pickerStyle(.segmented)

                    Button("选图(2~4)") { showPicker = true }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                }
                .padding(.horizontal, 12)

                if images.count < 2 {
                    Spacer()
                    VStack(spacing: 12) {
                        Image(systemName: "rectangle.split.2x2")
                            .font(.system(size: 38))
                            .foregroundStyle(StudioTheme.brandText)
                        Text("请选择 2 ~ 4 张照片开启同步缩放平移选片")
                            .font(.subheadline)
                            .foregroundStyle(StudioTheme.textMuted)
                        Button("从相册选择对比照片") { showPicker = true }
                            .buttonStyle(.borderedProminent)
                    }
                    Spacer()
                } else {
                    compareStage
                    compareFooterBar
                }
            }
            .padding(.top, 8)
            .background(StudioTheme.canvas)
            .navigationTitle("\(min(4, images.count)) 图同步缩放对比")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .photosPicker(isPresented: $showPicker, selection: $pickerItems, maxSelectionCount: 4, matching: .images)
            .onChange(of: pickerItems) { items in
                guard !items.isEmpty else { return }
                let snap = items
                pickerItems = []
                Task {
                    var loaded: [UIImage] = []
                    for it in snap.prefix(4) {
                        if let d = try? await it.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                            loaded.append(StudioImageEngine.normalizeOrientation(img, maxDimension: 2000))
                        }
                    }
                    if loaded.count >= 2 {
                        images = loaded
                        syncDefaultLayout(count: loaded.count)
                        resetSyncViewport()
                    } else if loaded.count == 1 && !images.isEmpty {
                        images = Array((images + loaded).suffix(4))
                        syncDefaultLayout(count: images.count)
                    }
                }
            }
            .onAppear {
                images = Array(initialImages.prefix(4))
                syncDefaultLayout(count: images.count)
            }
        }
        .preferredColorScheme(.dark)
    }

    private var compareStage: some View {
        GeometryReader { geo in
            let activeImgs = Array(images.prefix(4))
            let panes = SynchronizedCompareViewport.computePanes(photoCount: activeImgs.count, layout: layout)

            ZStack(alignment: .topLeading) {
                StudioTheme.stage

                ForEach(panes, id: \.index) { pane in
                    if pane.index < activeImgs.count {
                        let pw = max(20, CGFloat(pane.normW) * geo.size.width - 4)
                        let ph = max(20, CGFloat(pane.normH) * geo.size.height - 4)
                        let px = CGFloat(pane.normX) * geo.size.width + pw * 0.5 + 2
                        let py = CGFloat(pane.normY) * geo.size.height + ph * 0.5 + 2

                        ZStack(alignment: .topLeading) {
                            Color.black
                            Image(uiImage: activeImgs[pane.index])
                                .resizable()
                                .scaledToFit()
                                .scaleEffect(CGFloat(viewport.zoomScale))
                                .offset(
                                    x: CGFloat(viewport.normPanX) * pw,
                                    y: CGFloat(viewport.normPanY) * ph
                                )
                                .frame(width: pw, height: ph)

                            Text("图 \(pane.index + 1) · \(String(format: "%.1fx", viewport.zoomScale))")
                                .font(.system(size: 10, weight: .bold, design: .monospaced))
                                .foregroundStyle(.white)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 3)
                                .background(Color.black.opacity(0.68))
                                .clipShape(Capsule())
                                .padding(6)
                        }
                        .frame(width: pw, height: ph)
                        .clipped()
                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(StudioTheme.border, lineWidth: 1))
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                        .position(x: px, y: py)
                    }
                }
            }
            .contentShape(Rectangle())
            .gesture(
                MagnificationGesture()
                    .onChanged { scale in
                        viewport = baseViewport.applyingGesture(
                            zoomMultiplier: Double(scale),
                            deltaNormX: 0,
                            deltaNormY: 0
                        )
                    }
                    .onEnded { _ in
                        baseViewport = viewport
                    }
            )
            .simultaneousGesture(
                DragGesture(minimumDistance: 4)
                    .onChanged { g in
                        guard viewport.zoomScale > 1.02 else { return }
                        let dx = Double(g.translation.width / max(80, geo.size.width * 0.5))
                        let dy = Double(g.translation.height / max(80, geo.size.height * 0.5))
                        viewport = SynchronizedCompareViewport(
                            zoomScale: baseViewport.zoomScale,
                            normPanX: baseViewport.normPanX + dx,
                            normPanY: baseViewport.normPanY + dy
                        )
                    }
                    .onEnded { _ in
                        baseViewport = viewport
                    }
            )
            .onTapGesture(count: 2) {
                if viewport.zoomScale > 1.15 {
                    resetSyncViewport()
                } else {
                    viewport = SynchronizedCompareViewport(zoomScale: 3.0, normPanX: 0, normPanY: 0)
                    baseViewport = viewport
                }
            }
        }
        .padding(.horizontal, 10)
    }

    private var compareFooterBar: some View {
        HStack(spacing: 10) {
            Text("双指捏合或拖动任意画面，全部窗口同步对焦细节")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)
            Spacer()
            Button("1x 复位") { resetSyncViewport() }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            Button("3x 查焦") {
                viewport = SynchronizedCompareViewport(zoomScale: 3.0, normPanX: 0, normPanY: 0)
                baseViewport = viewport
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.mini)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(StudioTheme.card)
    }

    private func syncDefaultLayout(count: Int) {
        if count == 3 { layout = .threeColumns }
        else if count >= 4 { layout = .fourQuad }
        else { layout = .twoHorizontal }
    }

    private func resetSyncViewport() {
        viewport = SynchronizedCompareViewport()
        baseViewport = viewport
    }
}

// MARK: - 4. Slideshow Theater with AVAudioPlayer BGM & 5 Transition Styles

@MainActor
private final class SlideshowBgmAudioController: ObservableObject {
    private var player: AVAudioPlayer?

    func play(preset: SlideshowBgmPreset, customURL: URL?) {
        stop()
        guard preset != .muted else { return }
        do {
            try AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, options: [.mixWithOthers])
            try AVAudioSession.sharedInstance().setActive(true)
            if preset == .customAudioFile, let url = customURL {
                let accessed = url.startAccessingSecurityScopedResource()
                let data = try Data(contentsOf: url)
                if accessed { url.stopAccessingSecurityScopedResource() }
                player = try AVAudioPlayer(data: data)
            } else {
                let wavData = SlideshowAmbientWavSynthesizer.synthesizeLoopWav(preset: preset, durationSec: 6.0)
                player = try AVAudioPlayer(data: wavData)
            }
            player?.numberOfLoops = -1
            player?.volume = 0.65
            player?.prepareToPlay()
            player?.play()
        } catch {
            player = nil
        }
    }

    func stop() {
        player?.stop()
        player = nil
    }
}

struct IosSlideshowTheaterSheet: View {
    @Environment(\.dismiss) private var dismiss
    @StateObject private var audioCtrl = SlideshowBgmAudioController()

    let items: [PhotoViewerAlbumItem]
    let startIndex: Int

    @State private var currentIdx: Int = 0
    @State private var currentImage: UIImage? = nil
    @State private var playing: Bool = true
    @State private var intervalSec: Int = 3
    @State private var transitionStyle: SlideshowTransitionStyle = .crossDissolve
    @State private var bgmPreset: SlideshowBgmPreset = .morningPiano
    @State private var customAudioURL: URL? = nil
    @State private var showAudioImporter: Bool = false
    @State private var kenBurnsExpanded: Bool = false
    @State private var showControls: Bool = true

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()

            if let img = currentImage {
                slideImageView(img)
                    .id("slide_\(currentIdx)_\(transitionStyle.rawValue)")
                    .transition(activeSlideTransition)
            } else {
                ProgressView("正在载入幻灯片…")
                    .tint(.white)
            }

            if showControls {
                VStack {
                    HStack {
                        Button("退出演示") {
                            audioCtrl.stop()
                            dismiss()
                        }
                        .buttonStyle(.bordered)
                        .tint(.white)

                        Spacer()

                        Text("\(currentIdx + 1) / \(max(1, items.count))")
                            .font(.caption.monospacedDigit().bold())
                            .foregroundStyle(.white)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(Color.black.opacity(0.65))
                            .clipShape(Capsule())
                    }
                    .padding()

                    Spacer()

                    VStack(spacing: 10) {
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(SlideshowTransitionStyle.allCases, id: \.rawValue) { st in
                                    let active = transitionStyle == st
                                    Button(st.label) {
                                        transitionStyle = st
                                    }
                                    .font(.caption2.weight(active ? .bold : .regular))
                                    .foregroundStyle(.white)
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 5)
                                    .background(active ? StudioTheme.brandPrimary : Color.white.opacity(0.16))
                                    .clipShape(Capsule())
                                }
                            }
                        }

                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(SlideshowBgmPreset.allCases, id: \.rawValue) { bgm in
                                    let active = bgmPreset == bgm
                                    Button(bgm.label) {
                                        if bgm == .customAudioFile {
                                            showAudioImporter = true
                                        } else {
                                            bgmPreset = bgm
                                            if playing { audioCtrl.play(preset: bgm, customURL: customAudioURL) }
                                        }
                                    }
                                    .font(.caption2.weight(active ? .bold : .regular))
                                    .foregroundStyle(.white)
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 5)
                                    .background(active ? Color.teal : Color.white.opacity(0.16))
                                    .clipShape(Capsule())
                                }
                            }
                        }

                        HStack(spacing: 14) {
                            Button(playing ? "暂停放映" : "继续放映") {
                                playing.toggle()
                                if playing {
                                    audioCtrl.play(preset: bgmPreset, customURL: customAudioURL)
                                } else {
                                    audioCtrl.stop()
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)

                            Button("间隔 \(intervalSec)s") {
                                intervalSec = intervalSec >= 8 ? 2 : (intervalSec + 2)
                            }
                            .buttonStyle(.bordered)
                            .tint(.white)
                            .controlSize(.small)

                            Button("上一张") { advance(-1) }
                                .buttonStyle(.bordered)
                                .tint(.white)
                                .controlSize(.small)

                            Button("下一张") { advance(1) }
                                .buttonStyle(.bordered)
                                .tint(.white)
                                .controlSize(.small)
                        }
                    }
                    .padding(14)
                    .background(Color.black.opacity(0.76))
                    .clipShape(RoundedRectangle(cornerRadius: 16))
                    .padding()
                }
            }
        }
        .onTapGesture {
            withAnimation(.easeInOut(duration: 0.2)) {
                showControls.toggle()
            }
        }
        .fileImporter(isPresented: $showAudioImporter, allowedContentTypes: [.audio], allowsMultipleSelection: false) { res in
            if case .success(let urls) = res, let url = urls.first {
                customAudioURL = url
                bgmPreset = .customAudioFile
                if playing { audioCtrl.play(preset: .customAudioFile, customURL: url) }
            }
        }
        .onAppear {
            currentIdx = max(0, min(max(0, items.count - 1), startIndex))
            loadSlide(at: currentIdx)
            audioCtrl.play(preset: bgmPreset, customURL: customAudioURL)
        }
        .onDisappear {
            audioCtrl.stop()
        }
        .task(id: "\(playing)-\(intervalSec)-\(currentIdx)") {
            guard playing, items.count > 1 else { return }
            try? await Task.sleep(nanoseconds: UInt64(max(2, intervalSec)) * 1_000_000_000)
            guard !Task.isCancelled, playing else { return }
            advance(1)
        }
    }

    @ViewBuilder
    private func slideImageView(_ img: UIImage) -> some View {
        Image(uiImage: img)
            .resizable()
            .scaledToFit()
            .scaleEffect(transitionStyle == .kenBurnsZoom && kenBurnsExpanded ? 1.12 : 1.0)
            .rotation3DEffect(
                .degrees(transitionStyle == .flipCard3D && !kenBurnsExpanded ? 0.0 : 0.0),
                axis: (x: 0, y: 1, z: 0)
            )
            .onAppear {
                if transitionStyle == .kenBurnsZoom {
                    kenBurnsExpanded = false
                    withAnimation(.easeInOut(duration: Double(max(2, intervalSec)))) {
                        kenBurnsExpanded = true
                    }
                }
            }
    }

    private var activeSlideTransition: AnyTransition {
        switch transitionStyle {
        case .crossDissolve, .kenBurnsZoom:
            return .opacity
        case .slidePush:
            return .asymmetric(insertion: .move(edge: .trailing), removal: .move(edge: .leading))
        case .flipCard3D:
            return .scale(scale: 0.86).combined(with: .opacity)
        case .irisReveal:
            return .scale(scale: 0.25).combined(with: .opacity)
        }
    }

    private func advance(_ delta: Int) {
        guard !items.isEmpty else { return }
        let next = ((currentIdx + delta) % items.count + items.count) % items.count
        loadSlide(at: next)
    }

    private func loadSlide(at index: Int) {
        guard items.indices.contains(index) else { return }
        let targetItem = items[index]
        Task {
            if let raw = await PhotoViewerNativeEngine.loadRawData(for: targetItem),
               let decoded = PhotoViewerNativeEngine.decodeDownsampledImage(data: raw, maxPixel: 2200) {
                withAnimation(.easeInOut(duration: 0.55)) {
                    currentIdx = index
                    currentImage = decoded
                }
            }
        }
    }
}

// MARK: - 5. CIRAWFilter Native Camera RAW Develop Bench Sheet

struct IosRawDevelopBenchSheet: View {
    @Environment(\.dismiss) private var dismiss

    let rawData: Data?
    let fileURL: URL?
    let extensionHint: String
    let fallbackImage: UIImage
    let onApply: (UIImage) -> Void
    let onSaveToPhotos: (UIImage) -> Void

    @State private var params = RawDevelopParameters()
    @State private var previewImage: UIImage
    @State private var histogram: PhotoHistogram? = nil
    @State private var usedNativeSensor: Bool = false
    @State private var showBefore: Bool = false
    @State private var rendering: Bool = false

    init(
        rawData: Data?,
        fileURL: URL?,
        extensionHint: String,
        fallbackImage: UIImage,
        onApply: @escaping (UIImage) -> Void,
        onSaveToPhotos: @escaping (UIImage) -> Void
    ) {
        self.rawData = rawData
        self.fileURL = fileURL
        self.extensionHint = extensionHint
        self.fallbackImage = fallbackImage
        self.onApply = onApply
        self.onSaveToPhotos = onSaveToPhotos
        self._previewImage = State(initialValue: fallbackImage)
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 8) {
                ZStack(alignment: .topLeading) {
                    Image(uiImage: showBefore ? fallbackImage : previewImage)
                        .resizable()
                        .scaledToFit()
                        .frame(maxWidth: .infinity, maxHeight: 260)
                        .background(StudioTheme.stage)
                        .clipShape(RoundedRectangle(cornerRadius: 12))

                    HStack(spacing: 6) {
                        Text(usedNativeSensor ? "原生传感器线性解码" : "线性光显影暗房")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(StudioTheme.brandPrimary.opacity(0.85))
                            .clipShape(Capsule())
                        if rendering {
                            ProgressView().scaleEffect(0.7).tint(.white)
                        }
                    }
                    .padding(8)
                }
                .padding(.horizontal, 12)

                if let h = histogram {
                    rawHistogramBar(h)
                        .padding(.horizontal, 12)
                }

                ScrollView(.vertical, showsIndicators: true) {
                    VStack(alignment: .leading, spacing: 10) {
                        rawSlider("曝光补偿 EV", value: $params.exposureEv, range: -3.0...3.0, step: 0.1, fmt: "%+.1f EV")
                        rawSlider("色温平衡 K", value: $params.temperatureKelvin, range: 2500...10000, step: 100, fmt: "%.0f K")
                        rawSlider("色调偏向", value: $params.tint, range: -100...100, step: 2, fmt: "%+.0f")
                        rawSlider("动态影调增益", value: $params.boostAmount, range: 0.0...1.0, step: 0.05, fmt: "%.2f")
                        rawSlider("高光追回", value: $params.highlights, range: -0.8...0.5, step: 0.05, fmt: "%+.2f")
                        rawSlider("暗部提亮", value: $params.shadows, range: -0.5...0.9, step: 0.05, fmt: "%+.2f")
                        rawSlider("反差对比", value: $params.contrast, range: -0.5...0.8, step: 0.05, fmt: "%+.2f")
                        rawSlider("自然饱和度", value: $params.saturation, range: -0.8...0.8, step: 0.05, fmt: "%+.2f")
                        rawSlider("光学锐度", value: $params.sharpness, range: 0.0...1.0, step: 0.05, fmt: "%.2f")
                        rawSlider("明度降噪", value: $params.luminanceNoiseReduction, range: 0.0...1.0, step: 0.05, fmt: "%.2f")
                        rawSlider("彩噪抑制", value: $params.colorNoiseReduction, range: 0.0...1.0, step: 0.05, fmt: "%.2f")
                    }
                    .padding(12)
                    .background(StudioTheme.card)
                    .clipShape(RoundedRectangle(cornerRadius: 12))
                    .padding(.horizontal, 12)
                }

                HStack(spacing: 8) {
                    Button(showBefore ? "看显影后" : "对比原片") { showBefore.toggle() }
                        .buttonStyle(.bordered)
                    Button("复位参数") {
                        params = RawDevelopParameters()
                        triggerRender()
                    }
                    .buttonStyle(.bordered)
                    Button("应用画布") { onApply(previewImage) }
                        .buttonStyle(.bordered)
                    Button("导出相册") { onSaveToPhotos(previewImage) }
                        .buttonStyle(.borderedProminent)
                }
                .font(.caption.bold())
                .padding(.horizontal, 12)
                .padding(.bottom, 8)
            }
            .padding(.top, 6)
            .background(StudioTheme.canvas)
            .navigationTitle("RAW 传感器显影暗房")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .onAppear {
                triggerRender()
            }
        }
        .preferredColorScheme(.dark)
    }

    private func rawHistogramBar(_ h: PhotoHistogram) -> some View {
        Canvas { ctx, sz in
            let bw = sz.width / 256.0
            let denom = CGFloat(max(1, h.maxCount))
            for i in 0..<256 {
                let x = CGFloat(i) * bw
                let rh = (CGFloat(h.r[i]) / denom) * sz.height
                let gh = (CGFloat(h.g[i]) / denom) * sz.height
                let bh = (CGFloat(h.b[i]) / denom) * sz.height
                ctx.fill(Path(CGRect(x: x, y: sz.height - rh, width: max(1, bw), height: rh)), with: .color(.red.opacity(0.45)))
                ctx.fill(Path(CGRect(x: x, y: sz.height - gh, width: max(1, bw), height: gh)), with: .color(.green.opacity(0.45)))
                ctx.fill(Path(CGRect(x: x, y: sz.height - bh, width: max(1, bw), height: bh)), with: .color(.blue.opacity(0.45)))
            }
        }
        .frame(height: 54)
        .background(StudioTheme.stage)
        .clipShape(RoundedRectangle(cornerRadius: 8))
    }

    private func rawSlider(
        _ title: String,
        value: Binding<Double>,
        range: ClosedRange<Double>,
        step: Double,
        fmt: String
    ) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(title).font(.caption2).foregroundStyle(StudioTheme.textPrimary)
                Spacer()
                Text(String(format: fmt, value.wrappedValue))
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(StudioTheme.brandText)
            }
            Slider(value: value, in: range, step: step) { editing in
                if !editing { triggerRender() }
            }
        }
    }

    private func triggerRender() {
        rendering = true
        let d = rawData
        let u = fileURL
        let ext = extensionHint
        let fb = fallbackImage
        let p = params
        Task.detached(priority: .userInitiated) {
            let res = PhotoViewerUltimateNativeEngine.developRawOrPhoto(
                rawData: d,
                fileURL: u,
                extensionHint: ext,
                fallbackImage: fb,
                params: p
            )
            await MainActor.run {
                if let res {
                    previewImage = res.image
                    histogram = res.histogram
                    usedNativeSensor = res.usedNativeRawSensor
                }
                rendering = false
            }
        }
    }
}

// MARK: - 6. PSD Per-Layer Inspector, Layer Visibility Toggle & Single-Layer Transparent PNG Export Sheet

struct IosPsdLayerInspectorSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore

    let psdData: Data
    let fileName: String
    let onShareURL: (URL) -> Void
    let onNotify: (String) -> Void

    @State private var document: PsdDecodedDocument? = nil
    @State private var visibleIndices: Set<Int> = []
    @State private var compositeImage: UIImage? = nil
    @State private var parseError: String = ""

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                if !parseError.isEmpty {
                    Spacer()
                    Text(parseError)
                        .font(.callout)
                        .foregroundStyle(StudioTheme.danger)
                        .padding()
                    Spacer()
                } else if let doc = document {
                    ZStack {
                        StudioTheme.stage
                        if let img = compositeImage {
                            Image(uiImage: img)
                                .resizable()
                                .scaledToFit()
                                .padding(8)
                        }
                    }
                    .frame(maxHeight: 260)
                    .clipShape(RoundedRectangle(cornerRadius: 12))
                    .padding(.horizontal, 12)

                    HStack {
                        Text("图层列表（共 \(doc.layers.count) 层 · \(doc.canvasWidth)×\(doc.canvasHeight)）")
                            .font(.caption.bold())
                            .foregroundStyle(StudioTheme.brandText)
                        Spacer()
                        Button("全部显示") {
                            visibleIndices = Set(doc.layers.map(\.index))
                            recomposite(doc)
                        }
                        .font(.caption2)
                        Button("导出当前合成PNG") {
                            guard let img = compositeImage, let png = img.pngData() else { return }
                            let url = studio.writeExportFile(png, fileName: "PSD_Composite_\(Int(Date().timeIntervalSince1970)).png")
                            dismiss()
                            onShareURL(url)
                        }
                        .font(.caption2.bold())
                        .buttonStyle(.borderedProminent)
                        .controlSize(.mini)
                    }
                    .padding(.horizontal, 14)

                    List {
                        ForEach(doc.layers.reversed()) { layer in
                            let isVis = visibleIndices.contains(layer.index)
                            HStack(spacing: 10) {
                                Button {
                                    if isVis { visibleIndices.remove(layer.index) }
                                    else { visibleIndices.insert(layer.index) }
                                    recomposite(doc)
                                } label: {
                                    Image(systemName: isVis ? "eye.fill" : "eye.slash")
                                        .foregroundStyle(isVis ? StudioTheme.brandText : StudioTheme.textMuted)
                                }
                                .buttonStyle(.plain)

                                VStack(alignment: .leading, spacing: 2) {
                                    Text(layer.name)
                                        .font(.caption.bold())
                                        .foregroundStyle(StudioTheme.textPrimary)
                                    Text("\(layer.width)×\(layer.height) px · 不透明度 \(Int((Double(layer.opacity) / 255.0 * 100.0).rounded()))%")
                                        .font(.caption2)
                                        .foregroundStyle(StudioTheme.textMuted)
                                }

                                Spacer()

                                Button("透明PNG") {
                                    exportSingleLayer(doc: doc, layer: layer)
                                }
                                .disabled(layer.width == 0 || layer.height == 0)
                                .buttonStyle(.bordered)
                                .controlSize(.mini)
                            }
                        }
                    }
                    .listStyle(.plain)
                } else {
                    Spacer()
                    ProgressView("正在解码 PSD 图层通道…")
                    Spacer()
                }
            }
            .padding(.top, 8)
            .background(StudioTheme.canvas)
            .navigationTitle(fileName.isEmpty ? "PSD 图层透视与拆解" : fileName)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .task {
                decodePsdDocument()
            }
        }
        .preferredColorScheme(.dark)
    }

    private func decodePsdDocument() {
        let raw = psdData
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                PsdDocumentDecoder.decodePsd(data: raw)
            }.value
            switch res {
            case .success(let doc):
                document = doc
                visibleIndices = Set(doc.layers.filter(\.visibleByDefault).map(\.index))
                if visibleIndices.isEmpty {
                    visibleIndices = Set(doc.layers.map(\.index))
                }
                recomposite(doc)
            case .failure(let err):
                parseError = err.localizedDescription
            }
        }
    }

    private func recomposite(_ doc: PsdDecodedDocument) {
        let vis = visibleIndices
        Task.detached(priority: .userInitiated) {
            let img = PhotoViewerUltimateNativeEngine.renderPsdComposite(document: doc, visibleIndices: vis)
            await MainActor.run { compositeImage = img }
        }
    }

    private func exportSingleLayer(doc: PsdDecodedDocument, layer: PsdDecodedLayer) {
        guard let res = PhotoViewerUltimateNativeEngine.exportPsdSingleLayerPng(
            document: doc,
            layerIndex: layer.index,
            fullCanvasSize: false
        ) else {
            onNotify("该图层不包含可导出的像素内容")
            return
        }
        let safeLayer = layer.name.replacingOccurrences(of: "/", with: "_")
        let fname = "Layer_\(layer.index + 1)_\(safeLayer).png"
        let url = studio.writeExportFile(res.pngData, fileName: fname)
        onNotify("已导出单层透明 PNG：\(fname)")
        dismiss()
        onShareURL(url)
    }
}

// MARK: - 7. Binary .dwg (AC1012–AC1015) & .dxf Interactive CAD Blueprint Layer & Measurement Viewer

struct IosCadDwgDxfViewerSheet: View {
    @Environment(\.dismiss) private var dismiss

    let cadData: Data
    let fileName: String
    let onNotify: (String) -> Void

    @State private var scene: CadParsedScene? = nil
    @State private var enhancedScene: CadEnhancedSceneV18? = nil
    @State private var activeLayoutName: String = "Model"
    @State private var visibleLayers: Set<String> = []
    @State private var zoomScale: CGFloat = 1.0
    @State private var lastZoom: CGFloat = 1.0
    @State private var panOffset: CGSize = .zero
    @State private var lastPan: CGSize = .zero
    @State private var measureMode: Bool = false
    @State private var measureStart: CGPoint? = nil
    @State private var measureEnd: CGPoint? = nil
    @State private var measuredCadDistance: Double? = nil
    @State private var errorMsg: String = ""

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if !errorMsg.isEmpty {
                    Spacer()
                    Text(errorMsg)
                        .foregroundStyle(StudioTheme.danger)
                        .padding()
                    Spacer()
                } else if let sc = scene {
                    cadCanvasStage(scene: sc)
                    cadLayerAndToolStrip(scene: sc)
                } else {
                    Spacer()
                    ProgressView("正在解析 CAD 二进制与矢量图元…")
                    Spacer()
                }
            }
            .background(Color(red: 11/255, green: 18/255, blue: 32/255))
            .navigationTitle(fileName.isEmpty ? "CAD 图纸图层与测量" : fileName)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .task {
                let raw = cadData
                let res = await Task.detached(priority: .userInitiated) {
                    PhotoUltimateV18Core.parseCadWithLayoutsV18(raw)
                }.value
                switch res {
                case .success(let enhanced):
                    enhancedScene = enhanced
                    scene = enhanced.baseScene
                    activeLayoutName = enhanced.layouts.first?.name ?? "Model"
                    visibleLayers = Set(enhanced.baseScene.layers.filter(\.visible).map(\.name))
                case .failure(let err):
                    errorMsg = err.localizedDescription
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private func cadCanvasStage(scene: CadParsedScene) -> some View {
        GeometryReader { geo in
            let spanX = max(1e-3, scene.maxX - scene.minX)
            let spanY = max(1e-3, scene.maxY - scene.minY)
            let pad: CGFloat = 24.0
            let fitScale = min((geo.size.width - pad * 2) / CGFloat(spanX), (geo.size.height - pad * 2) / CGFloat(spanY))
            cadInteractiveStageBody(scene: scene, spanX: spanX, spanY: spanY, fitScale: fitScale)
        }
    }

    private func cadInteractiveStageBody(
        scene: CadParsedScene,
        spanX: Double,
        spanY: Double,
        fitScale: CGFloat
    ) -> some View {
        ZStack {
            Color(red: 11 / 255, green: 18 / 255, blue: 32 / 255)
            cadPrimarySurface(scene: scene, spanX: spanX, spanY: spanY, fitScale: fitScale)
            cadMeasureOverlayPath
            cadStageTopBadgeBar(scene: scene)
        }
        .contentShape(Rectangle())
        .gesture(
            MagnificationGesture()
                .onChanged { val in
                    guard !measureMode else { return }
                    zoomScale = max(0.5, min(16.0, lastZoom * val))
                }
                .onEnded { _ in lastZoom = zoomScale }
        )
        .simultaneousGesture(
            DragGesture(minimumDistance: 4)
                .onChanged { g in
                    if measureMode {
                        measureStart = g.startLocation
                        measureEnd = g.location
                        let pxDist = Foundation.hypot(
                            Double(g.location.x - g.startLocation.x),
                            Double(g.location.y - g.startLocation.y)
                        )
                        let unitScale = max(1e-5, Double(fitScale * zoomScale))
                        measuredCadDistance = pxDist / unitScale
                    } else {
                        panOffset = CGSize(
                            width: lastPan.width + g.translation.width,
                            height: lastPan.height + g.translation.height
                        )
                    }
                }
                .onEnded { _ in
                    if !measureMode { lastPan = panOffset }
                }
        )
    }

    @ViewBuilder
    private func cadPrimarySurface(
        scene: CadParsedScene,
        spanX: Double,
        spanY: Double,
        fitScale: CGFloat
    ) -> some View {
        if scene.entities.isEmpty,
           let previewBytes = scene.embeddedPreviewData,
           let img = UIImage(data: previewBytes) {
            Image(uiImage: img)
                .resizable()
                .scaledToFit()
                .scaleEffect(zoomScale)
                .offset(panOffset)
        } else {
            Canvas { ctx, size in
                drawCadSceneEntities(
                    ctx: ctx,
                    size: size,
                    scene: scene,
                    spanX: spanX,
                    spanY: spanY,
                    fitScale: fitScale
                )
            }
        }
    }

    private func drawCadSceneEntities(
        ctx: GraphicsContext,
        size: CGSize,
        scene: CadParsedScene,
        spanX: Double,
        spanY: Double,
        fitScale: CGFloat
    ) {
        let drawW = CGFloat(spanX) * fitScale
        let drawH = CGFloat(spanY) * fitScale
        let ox = (size.width - drawW) * 0.5
        let oy = (size.height - drawH) * 0.5
        let cx = size.width * 0.5
        let cy = size.height * 0.5

        func mapPt(_ x: Double, _ y: Double) -> CGPoint {
            let bx = ox + CGFloat(x - scene.minX) * fitScale
            let by = oy + CGFloat(scene.maxY - y) * fitScale
            return CGPoint(
                x: cx + (bx - cx) * zoomScale + panOffset.width,
                y: cy + (by - cy) * zoomScale + panOffset.height
            )
        }

        for (idx, ent) in scene.entities.enumerated() where visibleLayers.contains(ent.layerName) {
            if let enh = enhancedScene,
               enh.layouts.count > 1,
               idx < enh.entityLayoutNames.count,
               enh.entityLayoutNames[idx].caseInsensitiveCompare(activeLayoutName) != .orderedSame {
                continue
            }
            let strokeColor = Color(uiColor: UIColor(pinHex: ent.colorHex, fallback: .cyan))
            switch ent {
            case .line(_, _, let x1, let y1, let x2, let y2):
                var p = Path()
                p.move(to: mapPt(x1, y1))
                p.addLine(to: mapPt(x2, y2))
                ctx.stroke(p, with: .color(strokeColor), lineWidth: 1.4)

            case .polyline(_, _, let pts, let closed):
                guard pts.count >= 2 else { continue }
                var p = Path()
                p.move(to: mapPt(pts[0].0, pts[0].1))
                for pt in pts.dropFirst() {
                    p.addLine(to: mapPt(pt.0, pt.1))
                }
                if closed { p.closeSubpath() }
                ctx.stroke(p, with: .color(strokeColor), lineWidth: 1.4)

            case .circle(_, _, let centerX, let centerY, let r):
                let c = mapPt(centerX, centerY)
                let rad = CGFloat(r) * fitScale * zoomScale
                let rect = CGRect(x: c.x - rad, y: c.y - rad, width: rad * 2, height: rad * 2)
                ctx.stroke(Path(ellipseIn: rect), with: .color(strokeColor), lineWidth: 1.4)

            case .arc(_, _, let centerX, let centerY, let r, let sDeg, let eDeg):
                var p = Path()
                var sweep = eDeg - sDeg
                if sweep <= 0 { sweep += 360.0 }
                let steps = 28
                for s in 0...steps {
                    let deg = sDeg + sweep * Double(s) / Double(steps)
                    let rad = deg * Double.pi / 180.0
                    let pt = mapPt(centerX + r * Foundation.cos(rad), centerY + r * Foundation.sin(rad))
                    if s == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
                }
                ctx.stroke(p, with: .color(strokeColor), lineWidth: 1.4)
            }
        }
    }

    @ViewBuilder
    private var cadMeasureOverlayPath: some View {
        if measureMode, let s = measureStart, let e = measureEnd {
            Path { p in
                p.move(to: s)
                p.addLine(to: e)
            }
            .stroke(Color.yellow, style: StrokeStyle(lineWidth: 2, dash: [5, 3]))
        }
    }

    private func cadStageTopBadgeBar(scene: CadParsedScene) -> some View {
        VStack {
            HStack {
                Text("\(scene.formatLabel) · 图元 \(scene.entities.count) · 图层 \(scene.layers.count)")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.cyan)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(Color.black.opacity(0.72))
                    .clipShape(Capsule())
                if let dist = measuredCadDistance {
                    Text(String(format: "测距：%.2f 图纸单位", dist))
                        .font(.caption2.bold().monospacedDigit())
                        .foregroundStyle(.yellow)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(Color.black.opacity(0.80))
                        .clipShape(Capsule())
                }
                Spacer()
            }
            .padding(10)
            Spacer()
        }
    }

    private func cadLayerAndToolStrip(scene: CadParsedScene) -> some View {
        VStack(spacing: 8) {
            if let enh = enhancedScene, !enh.layouts.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(enh.layouts) { lay in
                            let active = lay.name.caseInsensitiveCompare(activeLayoutName) == .orderedSame
                            Button("\(lay.isPaperSpace ? "布局" : "模型")：\(lay.name)(\(lay.entityCount))") {
                                activeLayoutName = lay.name
                            }
                            .font(.caption2.bold())
                            .foregroundStyle(active ? .white : StudioTheme.textMuted)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                            .clipShape(Capsule())
                        }
                        Divider().frame(height: 16)
                        Button("导出矢量 SVG") {
                            let svg = PhotoUltimateV18Core.exportCadToSvgV18(
                                scene: enh,
                                activeLayout: enh.layouts.count > 1 ? activeLayoutName : nil,
                                visibleLayers: visibleLayers
                            )
                            let dest = FileManager.default.temporaryDirectory.appendingPathComponent("PinShot_CAD_\(Int(Date().timeIntervalSince1970)).svg")
                            try? Data(svg.utf8).write(to: dest, options: .atomic)
                            UIPasteboard.general.string = svg
                            onNotify("已导出无损矢量 SVG（\(svg.utf8.count) B，已复制到剪贴板）")
                        }
                        .font(.caption2.bold())
                        .buttonStyle(.borderedProminent)
                        .controlSize(.mini)

                        Button("导出矢量 PDF") {
                            let pdf = PhotoUltimateV18Core.exportCadToVectorPdfV18(
                                scene: enh,
                                activeLayout: enh.layouts.count > 1 ? activeLayoutName : nil,
                                visibleLayers: visibleLayers
                            )
                            let dest = FileManager.default.temporaryDirectory.appendingPathComponent("PinShot_CAD_\(Int(Date().timeIntervalSince1970)).pdf")
                            try? pdf.write(to: dest, options: .atomic)
                            onNotify("已生成无损矢量 PDF 图纸（\(max(1, pdf.count / 1024)) KB）")
                        }
                        .font(.caption2.bold())
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                    .padding(.horizontal, 12)
                }
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    Button(measureMode ? "✓ 测距标尺中" : "两点测距") {
                        measureMode.toggle()
                        if !measureMode {
                            measureStart = nil; measureEnd = nil; measuredCadDistance = nil
                        } else {
                            onNotify("在图纸上拖动两点即可测量真实工程坐标距离")
                        }
                    }
                    .font(.caption2.bold())
                    .foregroundStyle(.white)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(measureMode ? Color.orange : StudioTheme.brandPrimary)
                    .clipShape(Capsule())

                    Button("复位视图") {
                        zoomScale = 1.0; lastZoom = 1.0
                        panOffset = .zero; lastPan = .zero
                    }
                    .font(.caption2)
                    .buttonStyle(.bordered)
                    .controlSize(.mini)

                    Divider().frame(height: 16)

                    ForEach(scene.layers) { layer in
                        let on = visibleLayers.contains(layer.name)
                        Button {
                            if on { visibleLayers.remove(layer.name) }
                            else { visibleLayers.insert(layer.name) }
                        } label: {
                            HStack(spacing: 4) {
                                Circle()
                                    .fill(Color(uiColor: UIColor(pinHex: layer.colorHex, fallback: .cyan)))
                                    .frame(width: 8, height: 8)
                                Text("\(layer.name)(\(layer.entityCount))")
                                    .font(.caption2)
                            }
                            .foregroundStyle(on ? .white : StudioTheme.textMuted)
                            .padding(.horizontal, 9)
                            .padding(.vertical, 5)
                            .background(on ? StudioTheme.elevated : Color.black.opacity(0.3))
                            .clipShape(Capsule())
                        }
                    }
                }
                .padding(.horizontal, 12)
            }
        }
        .padding(.vertical, 10)
        .background(StudioTheme.card)
    }
}
