import AVFoundation
import CoreImage
import CoreImage.CIFilterBuiltins
import Foundation
import Photos
import PinShotCore
import ReplayKit
import UIKit
import Vision

extension UIColor {
    convenience init(pinHex: String, fallback: UIColor = .systemRed) {
        let clean = pinHex.trimmingCharacters(in: .whitespacesAndNewlines)
        if clean.lowercased() == "transparent" || clean.isEmpty {
            self.init(white: 0, alpha: 0)
            return
        }
        let hex = clean.hasPrefix("#") ? String(clean.dropFirst()) : clean
        var val: UInt64 = 0
        guard Scanner(string: hex).scanHexInt64(&val) else {
            self.init(cgColor: fallback.cgColor)
            return
        }
        if hex.count == 8 {
            let a = CGFloat((val >> 24) & 0xFF) / 255.0
            let r = CGFloat((val >> 16) & 0xFF) / 255.0
            let g = CGFloat((val >> 8) & 0xFF) / 255.0
            let b = CGFloat(val & 0xFF) / 255.0
            self.init(red: r, green: g, blue: b, alpha: a)
        } else if hex.count == 6 {
            let r = CGFloat((val >> 16) & 0xFF) / 255.0
            let g = CGFloat((val >> 8) & 0xFF) / 255.0
            let b = CGFloat(val & 0xFF) / 255.0
            self.init(red: r, green: g, blue: b, alpha: 1.0)
        } else {
            self.init(cgColor: fallback.cgColor)
        }
    }
}

enum StudioImageEngine {
    private static let ciContext = CIContext(options: [.useSoftwareRenderer: false])

    static func normalizeOrientation(_ image: UIImage, maxDimension: CGFloat = 2600) -> UIImage {
        let sz = image.size
        let maxSide = max(sz.width, sz.height)
        let scaleFactor = maxSide > maxDimension ? (maxDimension / maxSide) : 1.0
        let targetSize = CGSize(width: max(2, floor(sz.width * scaleFactor)), height: max(2, floor(sz.height * scaleFactor)))
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = false
        return UIGraphicsImageRenderer(size: targetSize, format: fmt).image { _ in
            image.draw(in: CGRect(origin: .zero, size: targetSize))
        }
    }

    static func rgbaData(from image: UIImage) -> (data: Data, width: Int, height: Int)? {
        guard let cg = image.cgImage else { return nil }
        let w = cg.width
        let h = cg.height
        var buf = Data(count: w * h * 4)
        let ok = buf.withUnsafeMutableBytes { raw -> Bool in
            guard let ptr = raw.baseAddress,
                  let ctx = CGContext(
                    data: ptr,
                    width: w,
                    height: h,
                    bitsPerComponent: 8,
                    bytesPerRow: w * 4,
                    space: CGColorSpaceCreateDeviceRGB(),
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                  ) else { return false }
            ctx.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
            return true
        }
        return ok ? (buf, w, h) : nil
    }

    static func image(fromRgba data: Data, width: Int, height: Int) -> UIImage? {
        guard width > 0, height > 0, data.count >= width * height * 4 else { return nil }
        guard let provider = CGDataProvider(data: data as CFData),
              let cg = CGImage(
                width: width,
                height: height,
                bitsPerComponent: 8,
                bitsPerPixel: 32,
                bytesPerRow: width * 4,
                space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                provider: provider,
                decode: nil,
                shouldInterpolate: true,
                intent: .defaultIntent
              ) else { return nil }
        return UIImage(cgImage: cg, scale: 1.0, orientation: .up)
    }

    // MARK: - 1. 15-Tool Non-Destructive Annotation Engine (Mosaic & Blur always FREE)

    static func renderAnnotations(base: UIImage, annotations: [AnnotationItem]) -> UIImage {
        let normalized = normalizeOrientation(base)
        guard !annotations.isEmpty else { return normalized }
        let sz = normalized.size
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        return UIGraphicsImageRenderer(size: sz, format: fmt).image { rendererCtx in
            let cg = rendererCtx.cgContext
            normalized.draw(in: CGRect(origin: .zero, size: sz))

            // Pass 1: Spotlights
            let spotlights = annotations.filter { $0.tool == .spotlight }
            if !spotlights.isEmpty {
                cg.saveGState()
                let path = UIBezierPath(rect: CGRect(origin: .zero, size: sz))
                for sp in spotlights {
                    let r = rectFrom(sp)
                    path.append(UIBezierPath(roundedRect: r, cornerRadius: 10))
                }
                path.usesEvenOddFillRule = true
                UIColor(red: 8/255, green: 12/255, blue: 20/255, alpha: 0.6).setFill()
                path.fill()
                UIColor.white.withAlphaComponent(0.85).setStroke()
                for sp in spotlights {
                    let border = UIBezierPath(roundedRect: rectFrom(sp), cornerRadius: 10)
                    border.lineWidth = 3
                    border.stroke()
                }
                cg.restoreGState()
            }

            // Pass 2: All tools
            for ann in annotations where ann.tool != .spotlight && ann.tool != .select {
                let col = UIColor(pinHex: ann.colorHex)
                switch ann.tool {
                case .mosaic:
                    drawPixellateRegion(cg: cg, base: normalized, rect: rectFrom(ann), blockSize: CGFloat(max(8, ann.mosaicBlockSize)))
                case .blur:
                    drawBlurRegion(cg: cg, base: normalized, rect: rectFrom(ann), radius: CGFloat(max(6, ann.blurRadius)))
                case .eraser:
                    let r = rectFrom(ann)
                    let sample = samplePixelColor(in: normalized, normX: Double(max(0, r.minX - 2) / max(1, sz.width)), normY: Double(r.midY / max(1, sz.height)))
                    UIColor(red: CGFloat(sample.r)/255, green: CGFloat(sample.g)/255, blue: CGFloat(sample.b)/255, alpha: 1).setFill()
                    UIBezierPath(rect: r).fill()
                case .rect:
                    let p = UIBezierPath(roundedRect: rectFrom(ann), cornerRadius: 6)
                    p.lineWidth = CGFloat(max(2, ann.strokeWidth))
                    if ann.filled { col.setFill(); p.fill() } else { col.setStroke(); p.stroke() }
                case .ellipse:
                    let p = UIBezierPath(ovalIn: rectFrom(ann))
                    p.lineWidth = CGFloat(max(2, ann.strokeWidth))
                    if ann.filled { col.setFill(); p.fill() } else { col.setStroke(); p.stroke() }
                case .line:
                    let p = UIBezierPath()
                    p.move(to: CGPoint(x: ann.startX, y: ann.startY))
                    p.addLine(to: CGPoint(x: ann.endX, y: ann.endY))
                    p.lineWidth = CGFloat(max(2, ann.strokeWidth))
                    p.lineCapStyle = .round
                    col.setStroke(); p.stroke()
                case .arrow:
                    drawArrow(cg: cg, from: CGPoint(x: ann.startX, y: ann.startY), to: CGPoint(x: ann.endX, y: ann.endY), color: col, width: CGFloat(max(3, ann.strokeWidth)))
                case .pen:
                    drawFreehand(points: ann.points, color: col, width: CGFloat(max(2, ann.strokeWidth)), alpha: 1.0)
                case .highlight:
                    drawFreehand(points: ann.points, color: col, width: CGFloat(max(14, ann.strokeWidth * 3.2)), alpha: 0.42)
                case .stepNumber:
                    drawStepBadge(center: CGPoint(x: ann.startX, y: ann.startY), number: ann.stepNumber, color: col, radius: CGFloat(max(16, ann.strokeWidth * 3.4)))
                case .text:
                    drawText(ann: ann, color: col)
                case .ruler:
                    drawRuler(from: CGPoint(x: ann.startX, y: ann.startY), to: CGPoint(x: ann.endX, y: ann.endY), color: col)
                case .loupe:
                    drawLoupe(cg: cg, base: normalized, rect: rectFrom(ann), color: col)
                default: break
                }
            }
        }
    }

    private static func rectFrom(_ ann: AnnotationItem) -> CGRect {
        CGRect(x: min(ann.startX, ann.endX), y: min(ann.startY, ann.endY), width: max(4, abs(ann.endX - ann.startX)), height: max(4, abs(ann.endY - ann.startY)))
    }

    private static func drawPixellateRegion(cg: CGContext, base: UIImage, rect: CGRect, blockSize: CGFloat) {
        guard let baseCg = base.cgImage else { return }
        let clamped = rect.intersection(CGRect(origin: .zero, size: base.size))
        guard clamped.width >= 4, clamped.height >= 4, let cropped = baseCg.cropping(to: clamped) else { return }
        let ci = CIImage(cgImage: cropped)
        let filter = CIFilter.pixellate()
        filter.inputImage = ci
        filter.scale = Float(blockSize)
        if let outCi = filter.outputImage?.cropped(to: ci.extent),
           let outCg = ciContext.createCGImage(outCi, from: ci.extent) {
            UIImage(cgImage: outCg).draw(in: clamped)
        }
    }

    private static func drawBlurRegion(cg: CGContext, base: UIImage, rect: CGRect, radius: CGFloat) {
        guard let baseCg = base.cgImage else { return }
        let clamped = rect.intersection(CGRect(origin: .zero, size: base.size))
        guard clamped.width >= 4, clamped.height >= 4, let cropped = baseCg.cropping(to: clamped) else { return }
        let ci = CIImage(cgImage: cropped).clampedToExtent()
        let filter = CIFilter.gaussianBlur()
        filter.inputImage = ci
        filter.radius = Float(radius)
        let extent = CGRect(origin: .zero, size: clamped.size)
        if let outCi = filter.outputImage?.cropped(to: extent),
           let outCg = ciContext.createCGImage(outCi, from: extent) {
            UIImage(cgImage: outCg).draw(in: clamped)
        }
    }

    private static func drawArrow(cg: CGContext, from: CGPoint, to: CGPoint, color: UIColor, width: CGFloat) {
        let ang = atan2(to.y - from.y, to.x - from.x)
        let head = max(14, width * 3.5)
        let shaftEnd = CGPoint(x: to.x - head * 0.65 * cos(ang), y: to.y - head * 0.65 * sin(ang))
        let line = UIBezierPath()
        line.move(to: from); line.addLine(to: shaftEnd)
        line.lineWidth = width; line.lineCapStyle = .round
        color.setStroke(); line.stroke()

        let tri = UIBezierPath()
        tri.move(to: to)
        tri.addLine(to: CGPoint(x: to.x - head * cos(ang - .pi / 6.5), y: to.y - head * sin(ang - .pi / 6.5)))
        tri.addLine(to: CGPoint(x: to.x - head * cos(ang + .pi / 6.5), y: to.y - head * sin(ang + .pi / 6.5)))
        tri.close()
        color.setFill(); tri.fill()
    }

    private static func drawFreehand(points: [Vec2D], color: UIColor, width: CGFloat, alpha: CGFloat) {
        guard points.count >= 2 else { return }
        let p = UIBezierPath()
        p.move(to: CGPoint(x: points[0].x, y: points[0].y))
        for pt in points.dropFirst() { p.addLine(to: CGPoint(x: pt.x, y: pt.y)) }
        p.lineWidth = width; p.lineCapStyle = .round; p.lineJoinStyle = .round
        color.withAlphaComponent(alpha).setStroke(); p.stroke()
    }

    private static func drawStepBadge(center: CGPoint, number: Int, color: UIColor, radius: CGFloat) {
        let rect = CGRect(x: center.x - radius, y: center.y - radius, width: radius * 2, height: radius * 2)
        let circle = UIBezierPath(ovalIn: rect)
        color.setFill(); circle.fill()
        UIColor.white.setStroke(); circle.lineWidth = 2.5; circle.stroke()
        let attrs: [NSAttributedString.Key: Any] = [
            .font: UIFont.boldSystemFont(ofSize: radius * 1.1),
            .foregroundColor: UIColor.white
        ]
        let str = "\(number)" as NSString
        let sz = str.size(withAttributes: attrs)
        str.draw(at: CGPoint(x: center.x - sz.width / 2, y: center.y - sz.height / 2), withAttributes: attrs)
    }

    private static func drawText(ann: AnnotationItem, color: UIColor) {
        let txt = ann.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !txt.isEmpty else { return }
        let attrs: [NSAttributedString.Key: Any] = [
            .font: UIFont.boldSystemFont(ofSize: CGFloat(max(14, min(96, ann.fontSize)))),
            .foregroundColor: color
        ]
        let ns = txt as NSString
        let sz = ns.size(withAttributes: attrs)
        let bg = UIColor(pinHex: ann.backgroundColorHex, fallback: .clear)
        if bg.cgColor.alpha > 0.01 {
            let r = CGRect(x: ann.startX - 10, y: ann.startY - 6, width: sz.width + 20, height: sz.height + 12)
            bg.setFill()
            UIBezierPath(roundedRect: r, cornerRadius: 8).fill()
        }
        ns.draw(at: CGPoint(x: ann.startX, y: ann.startY), withAttributes: attrs)
    }

    private static func drawRuler(from: CGPoint, to: CGPoint, color: UIColor) {
        let dist = Int(hypot(to.x - from.x, to.y - from.y).rounded())
        let line = UIBezierPath(); line.move(to: from); line.addLine(to: to); line.lineWidth = 3
        color.setStroke(); line.stroke()
        let label = "\(dist) px" as NSString
        let attrs: [NSAttributedString.Key: Any] = [.font: UIFont.boldSystemFont(ofSize: 20), .foregroundColor: UIColor.white]
        let sz = label.size(withAttributes: attrs)
        let mid = CGPoint(x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 - sz.height - 8)
        let pill = CGRect(x: mid.x - sz.width / 2 - 10, y: mid.y - 4, width: sz.width + 20, height: sz.height + 8)
        color.setFill(); UIBezierPath(roundedRect: pill, cornerRadius: 8).fill()
        label.draw(at: CGPoint(x: mid.x - sz.width / 2, y: mid.y), withAttributes: attrs)
    }

    private static func drawLoupe(cg: CGContext, base: UIImage, rect: CGRect, color: UIColor) {
        guard let baseCg = base.cgImage else { return }
        let radius = max(28, min(rect.width, rect.height) / 2)
        let center = CGPoint(x: rect.midX, y: rect.midY)
        let srcHalf = max(8, radius / 2)
        let srcRect = CGRect(x: center.x - srcHalf, y: center.y - srcHalf, width: srcHalf * 2, height: srcHalf * 2)
            .intersection(CGRect(origin: .zero, size: base.size))
        guard let crop = baseCg.cropping(to: srcRect) else { return }
        let dst = CGRect(x: center.x - radius, y: center.y - radius, width: radius * 2, height: radius * 2)
        cg.saveGState()
        UIBezierPath(ovalIn: dst).addClip()
        UIImage(cgImage: crop).draw(in: dst)
        cg.restoreGState()
        let ring = UIBezierPath(ovalIn: dst); ring.lineWidth = 4; color.setStroke(); ring.stroke()
    }

    // MARK: - 2. Beautifier & Watermark

    static func renderBeautify(source: UIImage, config: BeautifyConfig) -> UIImage {
        let base = normalizeOrientation(source)
        guard config.enabled || config.watermark.enabled else { return base }
        let pad = config.enabled ? CGFloat(max(0, min(200, config.paddingPx))) : 0
        let chromeH: CGFloat = (config.enabled && config.showWindowChrome) ? 40 : 0
        let cardW = base.size.width
        let cardH = base.size.height + chromeH
        var cW = cardW + pad * 2
        var cH = cardH + pad * 2
        if config.enabled, let ar = config.aspectRatio.ratio, ar > 0 {
            if cW / cH < ar { cW = cH * ar } else { cH = cW / ar }
        }
        let fmt = UIGraphicsImageRendererFormat(); fmt.scale = 1.0
        return UIGraphicsImageRenderer(size: CGSize(width: cW, height: cH), format: fmt).image { ctx in
            let cg = ctx.cgContext
            if config.enabled {
                let c1: UIColor; let c2: UIColor
                if config.autoEdgeGradient {
                    let s1 = samplePixelColor(in: base, normX: 0.02, normY: 0.02)
                    let s2 = samplePixelColor(in: base, normX: 0.98, normY: 0.98)
                    c1 = UIColor(red: CGFloat(s1.r)/255, green: CGFloat(s1.g)/255, blue: CGFloat(s1.b)/255, alpha: 1)
                    c2 = UIColor(red: CGFloat(s2.r)/255, green: CGFloat(s2.g)/255, blue: CGFloat(s2.b)/255, alpha: 1)
                } else {
                    c1 = UIColor(pinHex: config.gradientStart, fallback: .systemBlue)
                    c2 = UIColor(pinHex: config.gradientEnd, fallback: .systemIndigo)
                }
                if let grad = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: [c1.cgColor, c2.cgColor] as CFArray, locations: [0, 1]) {
                    cg.drawLinearGradient(grad, start: .zero, end: CGPoint(x: cW, y: cH), options: [])
                }
            }
            let cardRect = CGRect(x: (cW - cardW) / 2, y: (cH - cardH) / 2, width: cardW, height: cardH)
            let rad = config.enabled ? CGFloat(config.cornerRadiusPx) : 0
            cg.saveGState()
            if config.enabled && config.shadowBlurPx > 0 {
                cg.setShadow(offset: CGSize(width: 0, height: 10), blur: CGFloat(config.shadowBlurPx), color: UIColor.black.withAlphaComponent(0.45).cgColor)
                UIColor.black.setFill()
                UIBezierPath(roundedRect: cardRect, cornerRadius: rad).fill()
            }
            cg.restoreGState()

            cg.saveGState()
            UIBezierPath(roundedRect: cardRect, cornerRadius: rad).addClip()
            if chromeH > 0 {
                UIColor(pinHex: "#1E293B").setFill()
                cg.fill(CGRect(x: cardRect.minX, y: cardRect.minY, width: cardW, height: chromeH))
                for (i, hex) in ["#EF4444", "#F59E0B", "#22C55E"].enumerated() {
                    UIColor(pinHex: hex).setFill()
                    UIBezierPath(ovalIn: CGRect(x: cardRect.minX + 16 + CGFloat(i) * 20, y: cardRect.minY + 13, width: 13, height: 13)).fill()
                }
            }
            base.draw(in: CGRect(x: cardRect.minX, y: cardRect.minY + chromeH, width: base.size.width, height: base.size.height))
            cg.restoreGState()

            if config.watermark.enabled {
                let df = DateFormatter(); df.dateFormat = "yyyy-MM-dd HH:mm"
                let parts = [config.watermark.text.trimmingCharacters(in: .whitespaces), config.watermark.includeTimestamp ? df.string(from: Date()) : ""].filter { !$0.isEmpty }
                let text = parts.joined(separator: " · ")
                if !text.isEmpty {
                    let attrs: [NSAttributedString.Key: Any] = [
                        .font: UIFont.boldSystemFont(ofSize: CGFloat(max(14, config.watermark.fontSizePx))),
                        .foregroundColor: UIColor.white.withAlphaComponent(CGFloat(max(0.06, min(0.9, config.watermark.opacity))))
                    ]
                    let ns = text as NSString
                    let tsz = ns.size(withAttributes: attrs)
                    cg.saveGState()
                    cg.translateBy(x: cW / 2, y: cH / 2)
                    cg.rotate(by: -0.4)
                    var y = -cH
                    while y < cH {
                        var x = -cW
                        while x < cW {
                            ns.draw(at: CGPoint(x: x, y: y), withAttributes: attrs)
                            x += tsz.width + 110
                        }
                        y += tsz.height + 90
                    }
                    cg.restoreGState()
                }
            }
        }
    }

    // MARK: - 3. Non-Destructive CoreImage Photo Editor & Crop/Rotate/Flip

    static func cropRotateFlip(_ source: UIImage, crop: NormalizedCropRect, rotateDeg: Int, flipH: Bool, flipV: Bool) -> UIImage {
        let base = normalizeOrientation(source)
        let rot = ((rotateDeg % 360) + 360) % 360
        let swapDims = rot == 90 || rot == 270
        let newSize = swapDims ? CGSize(width: base.size.height, height: base.size.width) : base.size
        let fmt = UIGraphicsImageRendererFormat(); fmt.scale = 1.0
        let transformed = UIGraphicsImageRenderer(size: newSize, format: fmt).image { ctx in
            let cg = ctx.cgContext
            cg.translateBy(x: newSize.width / 2, y: newSize.height / 2)
            cg.rotate(by: CGFloat(rot) * .pi / 180.0)
            cg.scaleBy(x: flipH ? -1 : 1, y: flipV ? -1 : 1)
            base.draw(in: CGRect(x: -base.size.width / 2, y: -base.size.height / 2, width: base.size.width, height: base.size.height))
        }
        guard let tCg = transformed.cgImage else { return transformed }
        let cx = max(0, min(tCg.width - 2, Int((crop.x * Double(tCg.width)).rounded())))
        let cy = max(0, min(tCg.height - 2, Int((crop.y * Double(tCg.height)).rounded())))
        let cw = max(2, min(tCg.width - cx, Int((crop.w * Double(tCg.width)).rounded())))
        let ch = max(2, min(tCg.height - cy, Int((crop.h * Double(tCg.height)).rounded())))
        guard let cropped = tCg.cropping(to: CGRect(x: cx, y: cy, width: cw, height: ch)) else { return transformed }
        return UIImage(cgImage: cropped, scale: 1.0, orientation: .up)
    }

    static func applyPhotoAdjustments(_ source: UIImage, adj: PhotoAdjustments) -> UIImage {
        let base = normalizeOrientation(source)
        guard let cg = base.cgImage else { return base }
        var ci = CIImage(cgImage: cg)
        let extent = ci.extent

        if abs(adj.exposure) > 0.5 {
            let f = CIFilter.exposureAdjust()
            f.inputImage = ci; f.ev = Float(adj.exposure / 60.0)
            if let o = f.outputImage { ci = o }
        }
        if abs(adj.brightness) > 0.5 || abs(adj.contrast) > 0.5 || abs(adj.saturation) > 0.5 || adj.grayscale > 0.01 {
            let f = CIFilter.colorControls()
            f.inputImage = ci
            f.brightness = Float(adj.brightness / 220.0)
            f.contrast = Float(max(0.2, 1.0 + adj.contrast / 100.0))
            f.saturation = adj.grayscale > 0.01 ? Float(max(0, 1.0 - adj.grayscale)) : Float(max(0, 1.0 + adj.saturation / 100.0))
            if let o = f.outputImage { ci = o }
        }
        if abs(adj.temperature) > 0.5 || abs(adj.tint) > 0.5 {
            let f = CIFilter.temperatureAndTint()
            f.inputImage = ci
            f.neutral = CIVector(x: 6500, y: 0)
            f.targetNeutral = CIVector(x: CGFloat(6500 - adj.temperature * 28), y: CGFloat(adj.tint * 0.8))
            if let o = f.outputImage { ci = o }
        }
        if abs(adj.highlights) > 0.5 || abs(adj.shadows) > 0.5 {
            let f = CIFilter.highlightShadowAdjust()
            f.inputImage = ci
            f.shadowAmount = Float(max(0, min(1, adj.shadows / 100.0)))
            f.highlightAmount = Float(max(0, min(1, 1.0 + adj.highlights / 100.0)))
            if let o = f.outputImage { ci = o }
        }
        if adj.sepia > 0.01 {
            let f = CIFilter.sepiaTone()
            f.inputImage = ci; f.intensity = Float(min(1, adj.sepia))
            if let o = f.outputImage { ci = o }
        }
        if adj.sharpen > 1.0 {
            let f = CIFilter.sharpenLuminance()
            f.inputImage = ci; f.sharpness = Float(adj.sharpen / 70.0)
            if let o = f.outputImage { ci = o }
        }
        if adj.vignette > 1.0 {
            let f = CIFilter.vignette()
            f.inputImage = ci; f.intensity = Float(adj.vignette / 45.0); f.radius = 2.0
            if let o = f.outputImage { ci = o }
        }
        if adj.blur >= 0.5 {
            let f = CIFilter.gaussianBlur()
            f.inputImage = ci.clampedToExtent(); f.radius = Float(adj.blur)
            if let o = f.outputImage?.cropped(to: extent) { ci = o }
        }
        guard let outCg = ciContext.createCGImage(ci, from: extent) else { return base }
        return UIImage(cgImage: outCg, scale: 1.0, orientation: .up)
    }

    // MARK: - 4. Multi-Image Stitch, Scroll Stitch & Pixel Color Sampler

    static func stitchImages(_ images: [UIImage], direction: String = "vertical", gapPx: CGFloat = 12) -> UIImage? {
        guard !images.isEmpty else { return nil }
        let norm = images.map { normalizeOrientation($0, maxDimension: 1500) }
        let fmt = UIGraphicsImageRendererFormat(); fmt.scale = 1.0
        if direction == "horizontal" {
            let h = min(1800, norm.map(\.size.height).max() ?? 800)
            let sizes = norm.map { CGSize(width: max(2, $0.size.width * h / max(1, $0.size.height)), height: h) }
            let w = min(10000, sizes.reduce(0) { $0 + $1.width } + gapPx * CGFloat(max(0, norm.count - 1)))
            return UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: fmt).image { _ in
                UIColor(pinHex: "#0F172A").setFill(); UIBezierPath(rect: CGRect(x: 0, y: 0, width: w, height: h)).fill()
                var x: CGFloat = 0
                for (img, sz) in zip(norm, sizes) { img.draw(in: CGRect(x: x, y: 0, width: sz.width, height: h)); x += sz.width + gapPx }
            }
        }
        let w = min(1500, norm.map(\.size.width).max() ?? 800)
        let sizes = norm.map { CGSize(width: w, height: max(2, $0.size.height * w / max(1, $0.size.width))) }
        let h = min(14000, sizes.reduce(0) { $0 + $1.height } + gapPx * CGFloat(max(0, norm.count - 1)))
        return UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: fmt).image { _ in
            UIColor(pinHex: "#0F172A").setFill(); UIBezierPath(rect: CGRect(x: 0, y: 0, width: w, height: h)).fill()
            var y: CGFloat = 0
            for (img, sz) in zip(norm, sizes) { img.draw(in: CGRect(x: 0, y: y, width: w, height: sz.height)); y += sz.height + gapPx }
        }
    }

    static func stitchScrollImages(_ images: [UIImage]) -> UIImage? {
        guard !images.isEmpty else { return nil }
        if images.count == 1 { return normalizeOrientation(images[0]) }
        let first = normalizeOrientation(images[0], maxDimension: 1080)
        let w = Int(first.size.width); let h = Int(first.size.height)
        let fmt = UIGraphicsImageRendererFormat(); fmt.scale = 1.0
        let rgbas: [Data] = images.compactMap { img in
            let resized = UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: fmt).image { _ in
                img.draw(in: CGRect(x: 0, y: 0, width: w, height: h))
            }
            return rgbaData(from: resized)?.data
        }
        guard !rgbas.isEmpty else { return nil }
        var pairs: [(Data, Int)] = [(rgbas[0], 0)]
        var sh = 0; var sf = 0
        for i in 1..<rgbas.count {
            let m = ScrollStitchCore.analyzeScrollFrame(prevRgba: rgbas[i - 1], currRgba: rgbas[i], width: w, height: h)
            if m.statusCode == ScrollStitchCore.statusMatched && m.deltaY > 0 {
                sh = max(sh, m.stickyHeaderPx); sf = max(sf, m.stickyFooterPx)
                pairs.append((rgbas[i], m.deltaY))
            } else {
                pairs.append((rgbas[i], Int(Double(h) * 0.72)))
            }
        }
        guard let composed = ScrollStitchCore.composeScrollRgba(frames: pairs, width: w, frameHeight: h, stickyHeaderPx: sh, stickyFooterPx: sf) else { return nil }
        return image(fromRgba: composed.0, width: composed.1, height: composed.2)
    }

    static func samplePixelColor(in image: UIImage, normX: Double, normY: Double) -> ColorToolkit.ColorInfo {
        guard let (data, w, h) = rgbaData(from: normalizeOrientation(image, maxDimension: 1024)) else {
            return ColorToolkit.analyze(37, 99, 235)
        }
        let px = max(0, min(w - 1, Int((normX * Double(w - 1)).rounded())))
        let py = max(0, min(h - 1, Int((normY * Double(h - 1)).rounded())))
        let idx = (py * w + px) * 4
        return ColorToolkit.analyze(Int(data[idx]), Int(data[idx + 1]), Int(data[idx + 2]))
    }

    // MARK: - 5. Apple Vision Offline OCR & QR / Barcode Scanner

    static func recognizeTextOffline(image: UIImage) async -> Result<OcrResultData, Error> {
        let start = Date()
        let norm = normalizeOrientation(image, maxDimension: 2200)
        guard let cg = norm.cgImage else {
            return .failure(NSError(domain: "PinShot", code: 40, userInfo: [NSLocalizedDescriptionKey: "无法读取待识别图片"]))
        }
        let w = cg.width; let h = cg.height
        return await Task.detached(priority: .userInitiated) {
            do {
                let req = VNRecognizeTextRequest()
                req.recognitionLevel = .accurate
                req.usesLanguageCorrection = true
                req.recognitionLanguages = ["zh-Hans", "zh-Hant", "en-US"]
                let handler = VNImageRequestHandler(cgImage: cg, options: [:])
                try handler.perform([req])
                let obs = req.results ?? []
                let blocks: [OcrTextBlock] = obs.enumerated().compactMap { idx, o in
                    guard let top = o.topCandidates(1).first else { return nil }
                    let bb = o.boundingBox
                    let x = Int((bb.origin.x * Double(w)).rounded())
                    let y = Int(((1.0 - bb.origin.y - bb.size.height) * Double(h)).rounded())
                    let bw = max(8, Int((bb.size.width * Double(w)).rounded()))
                    let bh = max(8, Int((bb.size.height * Double(h)).rounded()))
                    return OcrTextBlock(id: "vocr_\(idx)", text: top.string, bounds: RectAreaInt(x: max(0, x), y: max(0, y), width: bw, height: bh), confidence: Double(top.confidence))
                }
                let full = blocks.map(\.text).joined(separator: "\n")
                let ms = Int64(Date().timeIntervalSince(start) * 1000)
                return .success(OcrResultData(sourceWidth: w, sourceHeight: h, fullText: full, blocks: blocks, elapsedMs: ms, engineName: "Apple 端侧离线识字引擎"))
            } catch {
                return .failure(error)
            }
        }.value
    }

    static func scanQrCodesOffline(image: UIImage) async -> [QrDecodedItem] {
        guard let cg = normalizeOrientation(image, maxDimension: 1800).cgImage else { return [] }
        return await Task.detached(priority: .userInitiated) {
            let req = VNDetectBarcodesRequest()
            let handler = VNImageRequestHandler(cgImage: cg, options: [:])
            try? handler.perform([req])
            return (req.results ?? []).compactMap { obs in
                guard let payload = obs.payloadStringValue, !payload.isEmpty else { return nil }
                let label = obs.symbology == .qr ? "QR 二维码" : obs.symbology.rawValue
                return QrPayloadParser.parseQrPayload(payload, scanTypeLabel: label)
            }
        }.value
    }

    // MARK: - 6. Video-to-GIF89a & Save to Photos

    static func convertVideoToGif(url: URL, startSec: Double, durationSec: Double, fps: Int = 8) async -> Result<Data, Error> {
        await Task.detached(priority: .userInitiated) {
            let asset = AVURLAsset(url: url)
            let gen = AVAssetImageGenerator(asset: asset)
            gen.appliesPreferredTrackTransform = true
            gen.maximumSize = CGSize(width: 400, height: 400)
            let clampedFps = max(4, min(15, fps))
            let dur = max(0.5, min(10.0, durationSec))
            let count = max(4, min(40, Int((dur * Double(clampedFps)).rounded())))
            var frames: [Data] = []
            var targetW = 0; var targetH = 0
            for i in 0..<count {
                let sec = max(0, startSec) + (dur * Double(i) / Double(max(1, count - 1)))
                let cm = CMTime(seconds: sec, preferredTimescale: 600)
                if let cg = try? gen.copyCGImage(at: cm, actualTime: nil) {
                    let ui = UIImage(cgImage: cg)
                    if targetW == 0 { targetW = cg.width; targetH = cg.height }
                    let fmt = UIGraphicsImageRendererFormat(); fmt.scale = 1.0
                    let norm = UIGraphicsImageRenderer(size: CGSize(width: targetW, height: targetH), format: fmt).image { _ in
                        ui.draw(in: CGRect(x: 0, y: 0, width: targetW, height: targetH))
                    }
                    if let rgba = rgbaData(from: norm)?.data { frames.append(rgba) }
                }
            }
            guard !frames.isEmpty else {
                return .failure(NSError(domain: "PinShot", code: 50, userInfo: [NSLocalizedDescriptionKey: "未能从视频中抽取有效画面帧"]))
            }
            return Gif89aEncoder.encodeGif89a(framesRgba: frames, width: targetW, height: targetH, fps: clampedFps)
        }.value
    }

    static func saveImageToPhotos(_ image: UIImage) async -> Result<Void, Error> {
        let status = await PHPhotoLibrary.requestAuthorization(for: .addOnly)
        guard status == .authorized || status == .limited else {
            return .failure(NSError(domain: "PinShot", code: 60, userInfo: [NSLocalizedDescriptionKey: "未授予相册写入权限，请在系统设置中允许添加照片"]))
        }
        return await withCheckedContinuation { cont in
            PHPhotoLibrary.shared().performChanges({
                PHAssetChangeRequest.creationRequestForAsset(from: image)
            }) { ok, err in
                if ok { cont.resume(returning: .success(())) }
                else { cont.resume(returning: .failure(err ?? NSError(domain: "PinShot", code: 61, userInfo: [NSLocalizedDescriptionKey: "保存相册失败"]))) }
            }
        }
    }
}

/// ReplayKit In-App Screen Recorder controller (iOS 16+).
@MainActor
final class IosScreenRecorderController: ObservableObject {
    @Published private(set) var isRecording: Bool = false
    @Published var statusNote: String = ""

    func toggleRecording(withMicrophone: Bool, outputURL: URL, onFinished: @escaping (Result<URL, Error>) -> Void) {
        let recorder = RPScreenRecorder.shared()
        if isRecording {
            recorder.stopRecording(withOutput: outputURL) { [weak self] error in
                Task { @MainActor in
                    self?.isRecording = false
                    if let error {
                        self?.statusNote = "停止录屏失败：\(error.localizedDescription)"
                        onFinished(.failure(error))
                    } else {
                        self?.statusNote = "录屏已保存到历史图库"
                        onFinished(.success(outputURL))
                    }
                }
            }
        } else {
            recorder.isMicrophoneEnabled = withMicrophone
            recorder.startRecording { [weak self] error in
                Task { @MainActor in
                    if let error {
                        self?.isRecording = false
                        self?.statusNote = "未能启动录屏：\(error.localizedDescription)"
                    } else {
                        self?.isRecording = true
                        self?.statusNote = "正在录制高清屏幕…"
                    }
                }
            }
        }
    }
}
