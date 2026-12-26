import AVFoundation
import CoreLocation
import CoreVideo
import CryptoKit
import ImageIO
import PDFKit
import Photos
import PinShotCore
import UIKit
import UniformTypeIdentifiers
import Vision

struct IosAnimatedSequence {
    let frames: [UIImage]
    let delaysSec: [Double]
}

enum IosBatchMode: String, CaseIterable {
    case convertCompress = "批量转格式/压体积/水印"
    case collageGrid = "创意宫格拼图"
    case stitchVertical = "纵向长拼图"
    case stitchHorizontal = "横向拼图"
    case mergePdf = "合并多页PDF"
    case makeGif = "多图合成GIF"
}

enum PhotoViewerNativeEngine {

    // MARK: - 1. Photos Library Album Scanner & Asset Loader

    static func fetchPhotosLibraryItems(limit: Int = 300) async -> [PhotoViewerAlbumItem] {
        let status = await PHPhotoLibrary.requestAuthorization(for: .readWrite)
        guard status == .authorized || status == .limited else { return [] }
        return await Task.detached(priority: .userInitiated) {
            let opts = PHFetchOptions()
            opts.sortDescriptors = [NSSortDescriptor(key: "modificationDate", ascending: false)]
            opts.fetchLimit = limit
            let assets = PHAsset.fetchAssets(with: .image, options: opts)
            var out: [PhotoViewerAlbumItem] = []
            assets.enumerateObjects { asset, _, _ in
                let resources = PHAssetResource.assetResources(for: asset)
                let fname = resources.first?.originalFilename ?? "IMG_\(asset.localIdentifier.prefix(8)).jpg"
                let ext = (fname as NSString).pathExtension.uppercased()
                let fmt = ext.isEmpty ? "IMG" : ext
                let sizeVal = (resources.first?.value(forKey: "fileSize") as? Int64) ?? 0
                let modSec = Int64(asset.modificationDate?.timeIntervalSince1970 ?? asset.creationDate?.timeIntervalSince1970 ?? 0)
                let coord = asset.location?.coordinate
                let validGps = coord.map { abs($0.latitude) <= 90 && abs($0.longitude) <= 180 && !(abs($0.latitude) < 0.0001 && abs($0.longitude) < 0.0001) } ?? false
                out.append(
                    PhotoViewerAlbumItem(
                        id: "ph_\(asset.localIdentifier)",
                        sourceKey: asset.localIdentifier,
                        displayName: fname,
                        albumName: asset.mediaSubtypes.contains(.photoScreenshot) ? "截屏" : "系统相册",
                        formatLabel: fmt,
                        sizeBytes: sizeVal,
                        modifiedSec: modSec,
                        width: asset.pixelWidth,
                        height: asset.pixelHeight,
                        isPdf: false,
                        isPhotosAsset: true,
                        gpsLat: validGps ? coord?.latitude : nil,
                        gpsLon: validGps ? coord?.longitude : nil
                    )
                )
            }
            return out
        }.value
    }

    static func loadRawData(for item: PhotoViewerAlbumItem) async -> Data? {
        if item.isPhotosAsset {
            let res = PHAsset.fetchAssets(withLocalIdentifiers: [item.sourceKey], options: nil)
            guard let asset = res.firstObject else { return nil }
            return await withCheckedContinuation { cont in
                let opts = PHImageRequestOptions()
                opts.isNetworkAccessAllowed = true
                opts.deliveryMode = .highQualityFormat
                let lock = NSLock()
                var resumed = false
                PHImageManager.default().requestImageDataAndOrientation(for: asset, options: opts) { data, _, _, _ in
                    lock.lock()
                    let shouldResume = !resumed
                    resumed = true
                    lock.unlock()
                    if shouldResume {
                        cont.resume(returning: data)
                    }
                }
            }
        }
        let url = URL(fileURLWithPath: item.sourceKey)
        return try? Data(contentsOf: url)
    }

    static func loadThumbnail(for item: PhotoViewerAlbumItem, targetSize: CGSize = CGSize(width: 240, height: 240)) async -> UIImage? {
        if item.isPhotosAsset {
            let res = PHAsset.fetchAssets(withLocalIdentifiers: [item.sourceKey], options: nil)
            guard let asset = res.firstObject else { return nil }
            return await withCheckedContinuation { cont in
                let opts = PHImageRequestOptions()
                opts.deliveryMode = .fastFormat
                opts.resizeMode = .fast
                opts.isNetworkAccessAllowed = true
                let lock = NSLock()
                var resumed = false
                PHImageManager.default().requestImage(for: asset, targetSize: targetSize, contentMode: .aspectFill, options: opts) { img, _ in
                    lock.lock()
                    let shouldResume = !resumed
                    resumed = true
                    lock.unlock()
                    if shouldResume {
                        cont.resume(returning: img)
                    }
                }
            }
        }
        guard let data = try? Data(contentsOf: URL(fileURLWithPath: item.sourceKey)) else { return nil }
        return decodeDownsampledImage(data: data, maxPixel: 260)
    }

    static func decodeDownsampledImage(data: Data, maxPixel: Int = 2400) -> UIImage? {
        let cfData = data as CFData
        guard let src = CGImageSourceCreateWithData(cfData, nil) else {
            return UIImage(data: data)
        }
        let opts: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceThumbnailMaxPixelSize: max(64, maxPixel),
            kCGImageSourceCreateThumbnailWithTransform: true
        ]
        if let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary) {
            return UIImage(cgImage: cg)
        }
        if let cg = CGImageSourceCreateImageAtIndex(src, 0, nil) {
            return UIImage(cgImage: cg)
        }
        return UIImage(data: data)
    }

    // MARK: - 2. ImageIO Full EXIF Reader & Multi-Frame GIF/APNG/WebP/TIFF/ICO Inspector

    static func readExifMetadata(from data: Data) -> PhotoExifInfo {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let props = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any] else {
            return PhotoExifInfo()
        }
        let tiff = props[kCGImagePropertyTIFFDictionary] as? [CFString: Any]
        let exif = props[kCGImagePropertyExifDictionary] as? [CFString: Any]
        let gps = props[kCGImagePropertyGPSDictionary] as? [CFString: Any]

        let make = (tiff?[kCGImagePropertyTIFFMake] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let model = (tiff?[kCGImagePropertyTIFFModel] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let lens = (exif?[kCGImagePropertyExifLensModel] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let date = (exif?[kCGImagePropertyExifDateTimeOriginal] as? String)
            ?? (tiff?[kCGImagePropertyTIFFDateTime] as? String) ?? ""

        var expText = ""
        if let exp = exif?[kCGImagePropertyExifExposureTime] as? Double, exp > 0 {
            expText = exp >= 1.0 ? String(format: "%.1f s", exp) : "1/\(max(1, Int((1.0 / exp).rounded()))) s"
        }
        var fText = ""
        if let f = exif?[kCGImagePropertyExifFNumber] as? Double, f > 0 {
            fText = String(format: "f/%.1f", f)
        }
        var isoText = ""
        if let isos = exif?[kCGImagePropertyExifISOSpeedRatings] as? [Int], let first = isos.first {
            isoText = "\(first)"
        }
        var focalText = ""
        if let fl = exif?[kCGImagePropertyExifFocalLength] as? Double, fl > 0 {
            focalText = "\(Int(fl.rounded())) mm"
        }

        var lat: Double? = nil
        var lon: Double? = nil
        if let rawLat = gps?[kCGImagePropertyGPSLatitude] as? Double,
           let rawLon = gps?[kCGImagePropertyGPSLongitude] as? Double {
            let latRef = (gps?[kCGImagePropertyGPSLatitudeRef] as? String) ?? "N"
            let lonRef = (gps?[kCGImagePropertyGPSLongitudeRef] as? String) ?? "E"
            lat = latRef == "S" ? -abs(rawLat) : abs(rawLat)
            lon = lonRef == "W" ? -abs(rawLon) : abs(rawLon)
        }
        let hasAny = ![make, model, lens, date, expText, fText, isoText, focalText].allSatisfy(\.isEmpty) || lat != nil
        return PhotoExifInfo(
            hasExif: hasAny,
            cameraMake: make,
            cameraModel: model,
            lensModel: lens,
            dateTaken: date,
            exposureTime: expText,
            fNumber: fText,
            iso: isoText,
            focalLength: focalText,
            gpsLat: lat,
            gpsLon: lon
        )
    }

    static func inspectImageFrameCount(from data: Data) -> Int {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil) else { return 0 }
        return CGImageSourceGetCount(src)
    }

    static func extractFramePNGData(from data: Data, frameIndex: Int) -> Data? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        let count = CGImageSourceGetCount(src)
        guard count > 0 else { return nil }
        let safeIdx = max(0, min(count - 1, frameIndex))
        guard let cg = CGImageSourceCreateImageAtIndex(src, safeIdx, nil) else { return nil }
        return UIImage(cgImage: cg).pngData()
    }

    static func extractAllAnimationFramesToPhotos(sequence: IosAnimatedSequence) async -> Int {
        var saved = 0
        for frame in sequence.frames {
            if (try? await StudioImageEngine.saveImageToPhotos(frame).get()) != nil {
                saved += 1
            }
        }
        return saved
    }

    /// Encodes a multi-frame animated GIF via ImageIO `CGImageDestination` with `UTType.gif`
    /// and per-frame `kCGImagePropertyGIFDictionary` timing properties.
    static func encodeAnimatedGIFWithImageIO(
        images: [UIImage],
        frameDelaySec: Double = 0.33,
        loopCount: Int = 0,
        maxEdge: CGFloat = 640
    ) -> Data? {
        guard images.count >= 2 else { return nil }
        let safeDelay = max(0.04, min(5.0, frameDelaySec))
        let firstNorm = StudioImageEngine.normalizeOrientation(images[0], maxDimension: maxEdge)
        let targetW = max(64, min(maxEdge, firstNorm.size.width))
        let targetH = max(64, min(maxEdge, firstNorm.size.height))
        let canvasSize = CGSize(width: targetW, height: targetH)
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0

        var cgFrames: [CGImage] = []
        cgFrames.reserveCapacity(images.count)
        for img in images {
            let norm = StudioImageEngine.normalizeOrientation(img, maxDimension: maxEdge)
            let rendered = UIGraphicsImageRenderer(size: canvasSize, format: fmt).image { _ in
                norm.draw(in: CGRect(origin: .zero, size: canvasSize))
            }
            if let cg = rendered.cgImage {
                cgFrames.append(cg)
            }
        }
        guard cgFrames.count >= 2 else { return nil }

        guard let mutableData = CFDataCreateMutable(nil, 0),
              let dest = CGImageDestinationCreateWithData(
                mutableData,
                UTType.gif.identifier as CFString,
                cgFrames.count,
                nil
              ) else {
            return nil
        }

        let fileProps: [CFString: Any] = [
            kCGImagePropertyGIFDictionary: [
                kCGImagePropertyGIFLoopCount: max(0, loopCount)
            ]
        ]
        CGImageDestinationSetProperties(dest, fileProps as CFDictionary)

        let frameProps: [CFString: Any] = [
            kCGImagePropertyGIFDictionary: [
                kCGImagePropertyGIFDelayTime: safeDelay,
                kCGImagePropertyGIFUnclampedDelayTime: safeDelay
            ]
        ]
        for cg in cgFrames {
            CGImageDestinationAddImage(dest, cg, frameProps as CFDictionary)
        }
        guard CGImageDestinationFinalize(dest) else { return nil }
        return mutableData as Data
    }

    /// Exports a privacy-clean photo stripped of EXIF/GPS/XMP/IPTC/Comment tags into Photos.
    /// Uses lossless JPEG marker filtering (`stripJpegExifLossless`) when the source is JPEG.
    static func exportLosslessExifStrippedToPhotos(
        item: PhotoViewerAlbumItem?,
        fallbackImage: UIImage?
    ) async -> (saved: Bool, lossless: Bool) {
        if let item, let raw = await loadRawData(for: item), raw.count >= 4 {
            let isJpeg = raw[raw.startIndex] == 0xFF && raw[raw.index(after: raw.startIndex)] == 0xD8
            if isJpeg {
                let cleanJpeg = PhotoViewerAlgorithms.stripJpegExifLossless(raw)
                let savedOk = await saveRawPhotoDataToPhotos(cleanJpeg)
                if savedOk {
                    return (true, true)
                }
            }
        }
        guard let img = fallbackImage,
              let cleanData = img.jpegData(compressionQuality: 0.94),
              let cleanImg = UIImage(data: cleanData) else {
            return (false, false)
        }
        let savedOk = (try? await StudioImageEngine.saveImageToPhotos(cleanImg).get()) != nil
        return (savedOk, false)
    }

    private static func saveRawPhotoDataToPhotos(_ data: Data) async -> Bool {
        let status = await PHPhotoLibrary.requestAuthorization(for: .addOnly)
        guard status == .authorized || status == .limited else { return false }
        do {
            try await PHPhotoLibrary.shared().performChanges {
                let req = PHAssetCreationRequest.forAsset()
                req.addResource(with: .photo, data: data, options: nil)
            }
            return true
        } catch {
            return false
        }
    }

    /// Deletes selected duplicate photos from Photos library or local viewer sandbox.
    static func deleteDuplicateProbes(
        _ probes: [DuplicateProbe],
        itemsByKey: [String: PhotoViewerAlbumItem]
    ) async -> Int {
        var photoIds: [String] = []
        var localPaths: [String] = []
        for probe in probes {
            if itemsByKey[probe.sourceKey]?.isPhotosAsset == true {
                photoIds.append(probe.sourceKey)
            } else {
                localPaths.append(probe.sourceKey)
            }
        }
        var deletedCount = 0
        if !photoIds.isEmpty {
            let idsToDelete = photoIds
            let assets = PHAsset.fetchAssets(withLocalIdentifiers: idsToDelete, options: nil)
            if assets.count > 0 {
                do {
                    try await PHPhotoLibrary.shared().performChanges {
                        let fetchToDelete = PHAsset.fetchAssets(withLocalIdentifiers: idsToDelete, options: nil)
                        PHAssetChangeRequest.deleteAssets(fetchToDelete)
                    }
                    deletedCount += assets.count
                } catch {
                    // User cancelled system deletion sheet
                }
            }
        }
        for path in localPaths {
            if (try? FileManager.default.removeItem(atPath: path)) != nil {
                deletedCount += 1
            }
        }
        return deletedCount
    }

    static func decodeAnimatedOrMultiPageFrames(from data: Data, maxFrames: Int = 60) -> IosAnimatedSequence? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        let count = CGImageSourceGetCount(src)
        guard count > 1 else { return nil }
        let limit = min(count, maxFrames)
        var frames: [UIImage] = []
        var delays: [Double] = []
        for i in 0..<limit {
            guard let cg = CGImageSourceCreateImageAtIndex(src, i, nil) else { continue }
            frames.append(UIImage(cgImage: cg))
            var delay = 0.1
            if let props = CGImageSourceCopyPropertiesAtIndex(src, i, nil) as? [CFString: Any] {
                if let gif = props[kCGImagePropertyGIFDictionary] as? [CFString: Any] {
                    delay = (gif[kCGImagePropertyGIFUnclampedDelayTime] as? Double)
                        ?? (gif[kCGImagePropertyGIFDelayTime] as? Double) ?? 0.1
                } else if let png = props[kCGImagePropertyPNGDictionary] as? [CFString: Any] {
                    delay = (png[kCGImagePropertyAPNGUnclampedDelayTime] as? Double)
                        ?? (png[kCGImagePropertyAPNGDelayTime] as? Double) ?? 0.1
                } else if let webp = props[kCGImagePropertyWebPDictionary] as? [CFString: Any] {
                    delay = (webp[kCGImagePropertyWebPUnclampedDelayTime] as? Double)
                        ?? (webp[kCGImagePropertyWebPDelayTime] as? Double) ?? 0.1
                }
            }
            delays.append(max(0.03, delay))
        }
        return frames.count > 1 ? IosAnimatedSequence(frames: frames, delaysSec: delays) : nil
    }

    // MARK: - 3. PDFKit Multi-Page Document Reader

    static func getPdfPageCount(url: URL) -> Int {
        PDFDocument(url: url)?.pageCount ?? 0
    }

    static func renderPdfPage(url: URL, pageIndex: Int, maxEdge: CGFloat = 1600) -> UIImage? {
        guard let doc = PDFDocument(url: url), doc.pageCount > 0 else { return nil }
        let idx = max(0, min(doc.pageCount - 1, pageIndex))
        guard let page = doc.page(at: idx) else { return nil }
        let bounds = page.bounds(for: .mediaBox)
        let longest = max(1, max(bounds.width, bounds.height))
        let scale = min(3.0, maxEdge / longest)
        let targetSize = CGSize(width: max(200, bounds.width * scale), height: max(200, bounds.height * scale))
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        return UIGraphicsImageRenderer(size: targetSize, format: fmt).image { ctx in
            UIColor.white.setFill()
            ctx.fill(CGRect(origin: .zero, size: targetSize))
            ctx.cgContext.translateBy(x: 0, y: targetSize.height)
            ctx.cgContext.scaleBy(x: scale, y: -scale)
            page.draw(with: .mediaBox, to: ctx.cgContext)
        }
    }

    // MARK: - 4. Smart Foreground Cutout & ID Photo Studio (Vision iOS 17+ / BFS Fallback)

    static func applySmartCutout(
        image: UIImage,
        tolerance: Int,
        feather: Int,
        backdrop: CutoutBackdropPreset,
        idPreset: IdPhotoPreset? = nil
    ) -> UIImage {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1400)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return norm }
        let processed = PhotoViewerAlgorithms.applySmartCutoutRgba(
            rgba: rgba,
            width: w,
            height: h,
            tolerance: tolerance,
            feather: feather,
            replaceRgb: backdrop.rgb
        )
        let cutImg = StudioImageEngine.image(fromRgba: processed, width: w, height: h) ?? norm
        guard let preset = idPreset else { return cutImg }

        let targetSize = CGSize(width: preset.widthPx, height: preset.heightPx)
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        return UIGraphicsImageRenderer(size: targetSize, format: fmt).image { _ in
            let scale = max(targetSize.width / max(1, cutImg.size.width), targetSize.height / max(1, cutImg.size.height))
            let dw = cutImg.size.width * scale
            let dh = cutImg.size.height * scale
            cutImg.draw(in: CGRect(x: (targetSize.width - dw) * 0.5, y: (targetSize.height - dh) * 0.5, width: dw, height: dh))
        }
    }

    static func applyMagicEraser(image: UIImage, normRect: CGRect) -> UIImage {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1600)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return norm }
        let rx = Int((max(0, min(1, normRect.minX)) * CGFloat(w)).rounded())
        let ry = Int((max(0, min(1, normRect.minY)) * CGFloat(h)).rounded())
        let rw = max(4, Int((normRect.width * CGFloat(w)).rounded()))
        let rh = max(4, Int((normRect.height * CGFloat(h)).rounded()))
        let healed = PhotoViewerAlgorithms.applyExemplarSmartEraserRgba(rgba: rgba, width: w, height: h, rx: rx, ry: ry, rw: rw, rh: rh)
        return StudioImageEngine.image(fromRgba: healed, width: w, height: h) ?? norm
    }

    // MARK: - 4B. Mobile Offline Vision AI Studio (2x/4x Super-Res, Hair Matting, Exemplar Eraser, Old-Photo Restore)

    static func applySuperResolution(
        image: UIImage,
        scaleFactor: Int = 2,
        detailStrength: Double = 0.62
    ) -> UIImage {
        let safeScale = scaleFactor >= 4 ? 4 : 2
        let baseCap: CGFloat = safeScale == 4 ? 960 : 1600
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: baseCap)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return norm }
        let sr = PhotoViewerAlgorithms.applySuperResolutionRgba(
            rgba: rgba,
            width: w,
            height: h,
            scaleFactor: safeScale,
            detailStrength: detailStrength
        )
        return StudioImageEngine.image(fromRgba: sr.data, width: sr.width, height: sr.height) ?? norm
    }

    static func applyVisionGuidedHairCutout(
        image: UIImage,
        backdrop: CutoutBackdropPreset,
        idPreset: IdPhotoPreset? = nil
    ) -> UIImage {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1400)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return norm }

        var coarseMask: [UInt8]? = nil
        if let cg = norm.cgImage {
            let req = VNGeneratePersonSegmentationRequest()
            req.qualityLevel = .accurate
            req.outputPixelFormat = kCVPixelFormatType_OneComponent8
            let handler = VNImageRequestHandler(cgImage: cg, options: [:])
            if (try? handler.perform([req])) != nil,
               let obs = req.results?.first {
                coarseMask = resampleOneComponentPixelBuffer(obs.pixelBuffer, targetWidth: w, targetHeight: h)
            }
        }

        let matted = PhotoViewerAlgorithms.applyGuidedFilterMattingRgba(
            rgba: rgba,
            width: w,
            height: h,
            coarseMask: coarseMask,
            radius: 5,
            epsilon: 0.0022,
            replaceRgb: backdrop.rgb
        )
        let cutImg = StudioImageEngine.image(fromRgba: matted, width: w, height: h) ?? norm
        guard let preset = idPreset else { return cutImg }

        let targetSize = CGSize(width: preset.widthPx, height: preset.heightPx)
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        return UIGraphicsImageRenderer(size: targetSize, format: fmt).image { _ in
            let scale = max(targetSize.width / max(1, cutImg.size.width), targetSize.height / max(1, cutImg.size.height))
            let dw = cutImg.size.width * scale
            let dh = cutImg.size.height * scale
            cutImg.draw(in: CGRect(x: (targetSize.width - dw) * 0.5, y: (targetSize.height - dh) * 0.5, width: dw, height: dh))
        }
    }

    private static func resampleOneComponentPixelBuffer(
        _ pixelBuffer: CVPixelBuffer,
        targetWidth: Int,
        targetHeight: Int
    ) -> [UInt8]? {
        CVPixelBufferLockBaseAddress(pixelBuffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixelBuffer, .readOnly) }
        let mw = CVPixelBufferGetWidth(pixelBuffer)
        let mh = CVPixelBufferGetHeight(pixelBuffer)
        let bpr = CVPixelBufferGetBytesPerRow(pixelBuffer)
        guard mw > 1, mh > 1, let base = CVPixelBufferGetBaseAddress(pixelBuffer)?.assumingMemoryBound(to: UInt8.self) else {
            return nil
        }

        var fgPixels = 0
        var out = [UInt8](repeating: 0, count: targetWidth * targetHeight)
        for ty in 0..<targetHeight {
            let sy = min(mh - 1, (ty * mh) / targetHeight)
            let rowPtr = base + sy * bpr
            for tx in 0..<targetWidth {
                let sx = min(mw - 1, (tx * mw) / targetWidth)
                let v = rowPtr[sx]
                if v > 64 { fgPixels += 1 }
                out[ty * targetWidth + tx] = v
            }
        }
        // If person segmentation detected < 2% foreground (e.g. non-human product photo), fall back to automatic border matting
        guard Double(fgPixels) >= Double(targetWidth * targetHeight) * 0.02 else {
            return nil
        }
        return out
    }

    static func restoreAndColorizeOldPhoto(
        image: UIImage,
        repairScratches: Bool = true,
        colorize: Bool = true,
        warmth: Double = 0.15
    ) -> UIImage {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1800)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return norm }
        let restored = PhotoViewerAlgorithms.restoreAndColorizeOldPhotoRgba(
            rgba: rgba,
            width: w,
            height: h,
            repairScratches: repairScratches,
            colorize: colorize,
            warmth: warmth
        )
        return StudioImageEngine.image(fromRgba: restored, width: w, height: h) ?? norm
    }

    // MARK: - 5. Target-KB Compression, Creative Collage, Watermark & Multi-Up AirPrint

    static func encodeToTargetKB(
        image: UIImage,
        format: ExportImageFormat,
        targetMaxKB: Int,
        initialQuality: Int = 90
    ) -> Data? {
        func encodeOnce(_ img: UIImage, _ q: Int) -> Data? {
            if format == .png { return img.pngData() }
            return img.jpegData(compressionQuality: CGFloat(max(25, min(100, q))) / 100.0)
        }
        guard let first = encodeOnce(image, initialQuality) else { return nil }
        if targetMaxKB <= 0 { return first }
        let budget = max(10, min(50_000, targetMaxKB)) * 1024
        if first.count <= budget { return first }

        if format != .png {
            var lo = 25
            var hi = max(30, min(98, initialQuality))
            var best: Data? = nil
            while lo <= hi {
                let mid = lo + (hi - lo) / 2
                if let cand = encodeOnce(image, mid), cand.count <= budget {
                    best = cand
                    lo = mid + 1
                } else {
                    hi = mid - 1
                }
            }
            if let best { return best }
        }

        var cur = image
        var last = first
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        for _ in 0..<7 {
            let nw = max(64, Int((cur.size.width * 0.82).rounded()))
            let nh = max(64, Int((cur.size.height * 0.82).rounded()))
            if nw == Int(cur.size.width) && nh == Int(cur.size.height) { break }
            cur = UIGraphicsImageRenderer(size: CGSize(width: nw, height: nh), format: fmt).image { _ in
                cur.draw(in: CGRect(x: 0, y: 0, width: nw, height: nh))
            }
            if let cand = encodeOnce(cur, 55) {
                last = cand
                if cand.count <= budget { break }
            }
        }
        return last
    }

    static func composeCollage(
        images: [UIImage],
        template: CollageTemplateId,
        canvasWidth: CGFloat = 1440,
        gapPx: CGFloat = 14,
        cornerRadius: CGFloat = 16,
        bgColor: UIColor = .white
    ) -> UIImage? {
        guard !images.isEmpty else { return nil }
        let (slots, aspect) = PhotoViewerAlgorithms.computeCollageCells(template: template)
        let cw = max(480, min(2400, canvasWidth))
        let ch = max(480, min(2400, cw / CGFloat(aspect)))
        let pad: CGFloat = 20
        let halfGap = max(0, min(48, gapPx)) * 0.5
        let innerW = max(32, cw - pad * 2)
        let innerH = max(32, ch - pad * 2)
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        return UIGraphicsImageRenderer(size: CGSize(width: cw, height: ch), format: fmt).image { ctx in
            bgColor.setFill()
            ctx.fill(CGRect(x: 0, y: 0, width: cw, height: ch))
            for (idx, slot) in slots.enumerated() {
                guard idx < images.count else { break }
                let img = StudioImageEngine.normalizeOrientation(images[idx], maxDimension: 1200)
                let x0 = pad + CGFloat(slot.x) * innerW + (slot.x > 0.001 ? halfGap : 0)
                let y0 = pad + CGFloat(slot.y) * innerH + (slot.y > 0.001 ? halfGap : 0)
                let x1 = pad + CGFloat(slot.x + slot.w) * innerW - (slot.x + slot.w < 0.999 ? halfGap : 0)
                let y1 = pad + CGFloat(slot.y + slot.h) * innerH - (slot.y + slot.h < 0.999 ? halfGap : 0)
                let dst = CGRect(x: x0, y: y0, width: max(4, x1 - x0), height: max(4, y1 - y0))
                ctx.cgContext.saveGState()
                let clip = UIBezierPath(roundedRect: dst, cornerRadius: cornerRadius)
                clip.addClip()
                let scale = max(dst.width / max(1, img.size.width), dst.height / max(1, img.size.height))
                let dw = img.size.width * scale
                let dh = img.size.height * scale
                img.draw(in: CGRect(x: dst.midX - dw * 0.5, y: dst.midY - dh * 0.5, width: dw, height: dh))
                ctx.cgContext.restoreGState()
            }
        }
    }

    static func stampWatermark(image: UIImage, text: String, tiled: Bool, opacityPct: Int = 42) -> UIImage {
        let label = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !label.isEmpty else { return image }
        let norm = StudioImageEngine.normalizeOrientation(image)
        let alpha = CGFloat(max(10, min(100, opacityPct))) / 100.0
        let fontSize = max(18, min(64, min(norm.size.width, norm.size.height) / 26.0))
        let shadow = NSShadow()
        shadow.shadowColor = UIColor(white: 0.05, alpha: alpha * 0.65)
        shadow.shadowOffset = CGSize(width: 1.5, height: 1.5)
        shadow.shadowBlurRadius = 3
        let attrs: [NSAttributedString.Key: Any] = [
            .font: UIFont.systemFont(ofSize: fontSize, weight: .semibold),
            .foregroundColor: UIColor(white: 1.0, alpha: alpha),
            .shadow: shadow
        ]
        let nsText = label as NSString
        let textSize = nsText.size(withAttributes: attrs)
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        return UIGraphicsImageRenderer(size: norm.size, format: fmt).image { ctx in
            norm.draw(in: CGRect(origin: .zero, size: norm.size))
            if tiled {
                ctx.cgContext.saveGState()
                ctx.cgContext.translateBy(x: norm.size.width * 0.5, y: norm.size.height * 0.5)
                ctx.cgContext.rotate(by: -0.42)
                ctx.cgContext.translateBy(x: -norm.size.width * 0.5, y: -norm.size.height * 0.5)
                let stepX = max(220, textSize.width + 100)
                let stepY = max(140, textSize.height * 4.2)
                var y = -norm.size.height * 0.3
                while y < norm.size.height * 1.3 {
                    var x = -norm.size.width * 0.3
                    while x < norm.size.width * 1.3 {
                        nsText.draw(at: CGPoint(x: x, y: y), withAttributes: attrs)
                        x += stepX
                    }
                    y += stepY
                }
                ctx.cgContext.restoreGState()
            } else {
                let pad = max(20, min(norm.size.width, norm.size.height) * 0.035)
                nsText.draw(
                    at: CGPoint(x: max(12, norm.size.width - textSize.width - pad), y: max(12, norm.size.height - textSize.height - pad)),
                    withAttributes: attrs
                )
            }
        }
    }

    @MainActor
    static func printImagesMultiUp(images: [UIImage], perPage: Int, jobName: String = "瞬贴极速看图打印") {
        guard !images.isEmpty else { return }
        let safePerPage = [1, 2, 4, 9].contains(perPage) ? perPage : 1
        let pageRect = CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
        let renderer = UIGraphicsPDFRenderer(bounds: pageRect)
        let pdfData = renderer.pdfData { ctx in
            let margin: CGFloat = 24
            let (cols, rows): (Int, Int) = safePerPage == 2 ? (1, 2) : (safePerPage == 4 ? (2, 2) : (safePerPage == 9 ? (3, 3) : (1, 1)))
            let cellW = (pageRect.width - margin * CGFloat(cols + 1)) / CGFloat(cols)
            let cellH = (pageRect.height - margin * CGFloat(rows + 1)) / CGFloat(rows)
            let totalPages = Int(ceil(Double(images.count) / Double(safePerPage)))
            for p in 0..<max(1, totalPages) {
                ctx.beginPage()
                let start = p * safePerPage
                for slot in 0..<safePerPage {
                    let idx = start + slot
                    guard idx < images.count else { break }
                    let img = StudioImageEngine.normalizeOrientation(images[idx], maxDimension: 1800)
                    let col = slot % cols
                    let row = slot / cols
                    let left = margin + CGFloat(col) * (cellW + margin)
                    let top = margin + CGFloat(row) * (cellH + margin)
                    let scale = min(cellW / max(1, img.size.width), cellH / max(1, img.size.height))
                    let dw = img.size.width * scale
                    let dh = img.size.height * scale
                    img.draw(in: CGRect(x: left + (cellW - dw) * 0.5, y: top + (cellH - dh) * 0.5, width: dw, height: dh))
                }
            }
        }
        let info = UIPrintInfo(dictionary: nil)
        info.jobName = jobName
        info.outputType = .photo
        let controller = UIPrintInteractionController.shared
        controller.printInfo = info
        controller.printingItem = pdfData
        controller.present(animated: true)
    }

    static func composeA4PrintSheet300DpiPdf(
        images: [UIImage],
        preset: PhotoPrintLayoutPreset,
        copiesCount: Int,
        includeCropMarks: Bool
    ) -> Data {
        let layout = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
            preset: preset,
            copiesCount: copiesCount,
            includeCropMarks: includeCropMarks
        )
        let pageRect = CGRect(x: 0, y: 0, width: A4PrintSheetLayout.a4WidthPt, height: A4PrintSheetLayout.a4HeightPt)
        let prepared: [UIImage] = images.map { StudioImageEngine.normalizeOrientation($0, maxDimension: 2400) }
        let renderer = UIGraphicsPDFRenderer(bounds: pageRect)

        return renderer.pdfData { ctx in
            ctx.beginPage()
            let cg = ctx.cgContext
            UIColor.white.setFill()
            cg.fill(pageRect)

            guard !prepared.isEmpty else { return }

            for slot in layout.slots {
                let srcImg = prepared[slot.index % prepared.count]
                let dst = CGRect(x: slot.xPt, y: slot.yPt, width: slot.widthPt, height: slot.heightPt)
                drawPrintPhotoInSlot(image: srcImg, dst: dst, rotateLandscape: slot.rotateLandscape, cg: cg)
            }

            if !layout.cropMarks.isEmpty {
                UIColor(white: 0.32, alpha: 0.85).setStroke()
                for mk in layout.cropMarks {
                    let p = UIBezierPath()
                    p.lineWidth = 0.45
                    p.move(to: CGPoint(x: mk.x1Pt, y: mk.y1Pt))
                    p.addLine(to: CGPoint(x: mk.x2Pt, y: mk.y2Pt))
                    p.stroke()
                }
            }
        }
    }

    static func composeA4PrintSheet300DpiImage(
        images: [UIImage],
        preset: PhotoPrintLayoutPreset,
        copiesCount: Int,
        includeCropMarks: Bool
    ) -> UIImage {
        let layout = PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
            preset: preset,
            copiesCount: copiesCount,
            includeCropMarks: includeCropMarks
        )
        let canvasSize = CGSize(width: A4PrintSheetLayout.a4WidthPx, height: A4PrintSheetLayout.a4HeightPx)
        let prepared: [UIImage] = images.map { StudioImageEngine.normalizeOrientation($0, maxDimension: 2400) }
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = true

        return UIGraphicsImageRenderer(size: canvasSize, format: fmt).image { ctx in
            let cg = ctx.cgContext
            UIColor.white.setFill()
            cg.fill(CGRect(origin: .zero, size: canvasSize))

            guard !prepared.isEmpty else { return }

            for slot in layout.slots {
                let srcImg = prepared[slot.index % prepared.count]
                let dst = CGRect(x: slot.xPx, y: slot.yPx, width: slot.widthPx, height: slot.heightPx)
                drawPrintPhotoInSlot(image: srcImg, dst: dst, rotateLandscape: slot.rotateLandscape, cg: cg)
            }

            if !layout.cropMarks.isEmpty {
                UIColor(white: 0.28, alpha: 0.90).setStroke()
                for mk in layout.cropMarks {
                    let p = UIBezierPath()
                    p.lineWidth = 1.8
                    p.move(to: CGPoint(x: mk.x1Px, y: mk.y1Px))
                    p.addLine(to: CGPoint(x: mk.x2Px, y: mk.y2Px))
                    p.stroke()
                }
            }
        }
    }

    private static func drawPrintPhotoInSlot(
        image: UIImage,
        dst: CGRect,
        rotateLandscape: Bool,
        cg: CGContext
    ) {
        cg.saveGState()
        UIBezierPath(rect: dst).addClip()
        let isPortraitImg = image.size.height > image.size.width
        if rotateLandscape && isPortraitImg {
            cg.translateBy(x: dst.midX, y: dst.midY)
            cg.rotate(by: -.pi * 0.5)
            let rotDst = CGRect(x: -dst.height * 0.5, y: -dst.width * 0.5, width: dst.height, height: dst.width)
            let scale = max(rotDst.width / max(1, image.size.width), rotDst.height / max(1, image.size.height))
            let dw = image.size.width * scale
            let dh = image.size.height * scale
            image.draw(in: CGRect(x: rotDst.midX - dw * 0.5, y: rotDst.midY - dh * 0.5, width: dw, height: dh))
        } else {
            let scale = max(dst.width / max(1, image.size.width), dst.height / max(1, image.size.height))
            let dw = image.size.width * scale
            let dh = image.size.height * scale
            image.draw(in: CGRect(x: dst.midX - dw * 0.5, y: dst.midY - dh * 0.5, width: dw, height: dh))
        }
        cg.restoreGState()
    }

    @MainActor
    static func presentAirPrintPdfData(_ pdfData: Data, jobName: String = "瞬贴 300 DPI 相片排版打印") {
        guard !pdfData.isEmpty else { return }
        let info = UIPrintInfo(dictionary: nil)
        info.jobName = jobName
        info.outputType = .photo
        let controller = UIPrintInteractionController.shared
        controller.printInfo = info
        controller.printingItem = pdfData
        controller.present(animated: true)
    }

    static func scanDuplicates(items: [PhotoViewerAlbumItem], maxHamming: Int = 6) async -> [DuplicateCluster] {
        var probes: [DuplicateProbe] = []
        for item in items.prefix(70) where !item.isPdf {
            guard let raw = await loadRawData(for: item) else { continue }
            let digest = SHA256.hash(data: raw.prefix(12 * 1024 * 1024))
            let sha = digest.map { String(format: "%02x", $0) }.joined()
            guard let small = decodeDownsampledImage(data: raw, maxPixel: 200),
                  let (rgba, w, h) = StudioImageEngine.rgbaData(from: small) else { continue }
            let dhash = PhotoViewerAlgorithms.computeRgbaDhash(rgba: rgba, width: w, height: h)
            probes.append(
                DuplicateProbe(
                    id: item.id,
                    sourceKey: item.sourceKey,
                    displayName: item.displayName,
                    width: item.width > 0 ? item.width : w,
                    height: item.height > 0 ? item.height : h,
                    sizeBytes: item.sizeBytes > 0 ? item.sizeBytes : Int64(raw.count),
                    sha256: sha,
                    dhash: dhash
                )
            )
        }
        return PhotoViewerAlgorithms.groupDuplicates(probes: probes, maxHamming: maxHamming)
    }

    // MARK: - 6. Photo & Audio Ultimate v1.18 Native Bridges (#5, #6, #7, #8, #9, #10, #21)

    static func exportMultiSizeIco(from image: UIImage, sizes: [Int] = [16, 32, 48, 64, 128, 256]) -> Result<Data, Error> {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1024)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else {
            return .failure(NSError(domain: "PinShotPhotoV18", code: 1, userInfo: [NSLocalizedDescriptionKey: "读取图像像素失败"]))
        }
        return PhotoUltimateV18Core.packMultiSizeIcoV18(
            rgba: RgbaBufferV17(rgba: [UInt8](rgba), width: w, height: h),
            sizes: sizes
        )
    }

    static func unpackMultiFrameVisual(data: Data, fileName: String) -> Result<MultiFrameUnpackResultV18, Error> {
        let ext = (fileName as NSString).pathExtension.lowercased()
        if ext == "ico" || ext == "cur" {
            return PhotoUltimateV18Core.unpackIcoOrCurV18(data)
        }
        if ext == "tif" || ext == "tiff" {
            return PhotoUltimateV18Core.unpackMultiPageTiffV18(data)
        }
        if ext == "heic" || ext == "heif" || ext == "heics" || ext == "avif" || ext == "avifs" {
            return PhotoUltimateV18Core.inspectAnimatedHeicOrAvifV18(data)
        }
        let fmt = PhotoUltimateV18Core.detectLosslessFormatV18(data)
        if fmt == .tiff { return PhotoUltimateV18Core.unpackMultiPageTiffV18(data) }
        if fmt == .heic || fmt == .avif { return PhotoUltimateV18Core.inspectAnimatedHeicOrAvifV18(data) }
        return PhotoUltimateV18Core.unpackIcoOrCurV18(data)
    }

    static func decodeHdr32PsdOrExrToUIImage(data: Data, fileName: String, exposureEv: Double = 0.0) -> Result<(image: UIImage, info: HdrDecodedImageV18), Error> {
        let ext = (fileName as NSString).pathExtension.lowercased()
        let decodedRes: Result<HdrDecodedImageV18, Error>
        if ext == "exr" || (data.count >= 4 && data[data.startIndex] == 0x76 && data[data.index(after: data.startIndex)] == 0x2F) {
            decodedRes = PhotoUltimateV18Core.decodeOpenExrV18(data, exposureEv: exposureEv)
        } else {
            decodedRes = PhotoUltimateV18Core.decodeHdr32BitPsdOrPsbV18(data, exposureEv: exposureEv)
        }
        switch decodedRes {
        case .failure(let err): return .failure(err)
        case .success(let info):
            guard let img = StudioImageEngine.image(
                fromRgba: Data(info.toneMappedSrgb.rgba),
                width: info.toneMappedSrgb.width,
                height: info.toneMappedSrgb.height
            ) else {
                return .failure(NSError(domain: "PinShotPhotoV18", code: 2, userInfo: [NSLocalizedDescriptionKey: "HDR 色调映射结果渲染失败"]))
            }
            return .success((img, info))
        }
    }

    static func sliceCustomGridImages(image: UIImage, config: CustomGridSliceConfigV18) -> (tiles: [UIImage], poster: UIImage)? {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1800)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return nil }
        let res = PhotoUltimateV18Core.sliceCustomGridV18(
            rgba: RgbaBufferV17(rgba: [UInt8](rgba), width: w, height: h),
            config: config
        )
        let tileImgs = res.tiles.compactMap { StudioImageEngine.image(fromRgba: Data($0.rgba), width: $0.width, height: $0.height) }
        guard let poster = StudioImageEngine.image(fromRgba: Data(res.posterFrame.rgba), width: res.posterFrame.width, height: res.posterFrame.height) else {
            return nil
        }
        return (tileImgs, poster)
    }

    static func sliceLongImageSmartPages(image: UIImage, aspect: LongImagePageAspectV18) -> (cutYs: [Int], pages: [UIImage])? {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 2600)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return nil }
        let res = PhotoUltimateV18Core.sliceLongImageSmartPagesV18(
            rgba: RgbaBufferV17(rgba: [UInt8](rgba), width: w, height: h),
            aspect: aspect
        )
        let pageImgs = res.pages.compactMap { StudioImageEngine.image(fromRgba: Data($0.rgba), width: $0.width, height: $0.height) }
        return (res.cutYs, pageImgs)
    }

    static func isSupportedImageArchiveURL(_ url: URL) -> Bool {
        let name = url.lastPathComponent
        if PhotoUltimateV18Core.isSupportedImageArchiveFileNameV18(name) { return true }
        return ZipDirectArchiveReader.isArchiveFileName(name)
    }

    static func readExtendedImageArchiveEntries(
        data: Data,
        fileName: String
    ) -> Result<[ExtendedArchiveImageEntryV18], Error> {
        PhotoUltimateV18Core.readExtendedImageArchiveV18(data, fileName: fileName)
    }

    static func inspectExtendedImageArchive(at url: URL) -> Result<ZipDirectArchiveIndex, Error> {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        return ZipDirectArchiveReader.inspectArchive(at: url)
    }

    static func isolateVocalsFromAudioFileURL(
        _ url: URL,
        mode: VocalIsolationModeV17,
        strength: Double = 0.92
    ) -> Result<Data, Error> {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let ext = url.pathExtension.lowercased()
        if ext == "wav", let raw = try? Data(contentsOf: url) {
            return CloudVaultAndKaraokeV17Core.isolateVocalsFromWavDataV18(raw, mode: mode, strength: strength)
        }
        // Compressed audio (.mp3 / .m4a / .aac / .flac / .caf) -> decode to stereo PCM16 via AVAudioFile
        do {
            let file = try AVAudioFile(forReading: url)
            let sampleRate = Int(file.processingFormat.sampleRate)
            let frameCount = AVAudioFrameCount(min(file.length, 44_100 * 600))
            guard let pcmBuf = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: frameCount) else {
                return .failure(NSError(domain: "PinShotAudioV18", code: 10, userInfo: [NSLocalizedDescriptionKey: "音频缓冲区创建失败"]))
            }
            try file.read(into: pcmBuf)
            let frames = Int(pcmBuf.frameLength)
            guard frames > 0, let floatData = pcmBuf.floatChannelData else {
                return .failure(NSError(domain: "PinShotAudioV18", code: 11, userInfo: [NSLocalizedDescriptionKey: "无法读取压缩音频 PCM 采样"]))
            }
            let chCount = Int(file.processingFormat.channelCount)
            var stereo = [Int16](repeating: 0, count: frames * 2)
            let leftPtr = floatData[0]
            let rightPtr = chCount >= 2 ? floatData[1] : floatData[0]
            for i in 0..<frames {
                let l = max(-1.0, min(1.0, Double(leftPtr[i])))
                let r = max(-1.0, min(1.0, Double(rightPtr[i])))
                stereo[i * 2] = Int16(Int((l * 32767.0).rounded()))
                stereo[i * 2 + 1] = Int16(Int((r * 32767.0).rounded()))
            }
            let processed = CloudVaultAndKaraokeV17Core.processStereoPcm16(
                interleaved: stereo,
                sampleRateHz: max(8000, sampleRate),
                mode: mode,
                strength: strength
            )
            return .success(CloudVaultAndKaraokeV17Core.encodeStereoPcm16WavV18(interleaved: processed, sampleRateHz: max(8000, sampleRate)))
        } catch {
            return .failure(NSError(domain: "PinShotAudioV18", code: 12, userInfo: [NSLocalizedDescriptionKey: "解码压缩音频失败：\(error.localizedDescription)"]))
        }
    }
}
