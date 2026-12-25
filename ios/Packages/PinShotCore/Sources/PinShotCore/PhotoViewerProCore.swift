import Foundation

// MARK: - 1. 300 DPI Multi-Size Photo Print A4 Layout Models

public enum PhotoPrintLayoutPreset: String, CaseIterable, Codable, Sendable {
    case oneInch = "print_1_inch"
    case twoInch = "print_2_inch"
    case fiveInch = "print_5_inch"
    case sixInch = "print_6_inch"
    case nineGrid = "print_9_grid"
    case fullA4 = "print_full_a4"

    public var label: String {
        switch self {
        case .oneInch: return "1 寸证件照"
        case .twoInch: return "2 寸证件照"
        case .fiveInch: return "5 寸生活照"
        case .sixInch: return "6 寸相片"
        case .nineGrid: return "九宫格拼版"
        case .fullA4: return "A4 单页大图"
        }
    }

    public var physicalSpecLabel: String {
        switch self {
        case .oneInch: return "25×35 mm · 295×413 px · 单页最多 20 张"
        case .twoInch: return "35×49 mm · 413×579 px · 单页最多 12 张"
        case .fiveInch: return "89×127 mm · 1051×1500 px · 单页最多 4 张"
        case .sixInch: return "102×152 mm · 1205×1795 px · 单页最多 2 张"
        case .nineGrid: return "A4 3×3 九宫格均衡排版 · 单页 9 张"
        case .fullA4: return "210×297 mm · 300 DPI 高清满幅单页"
        }
    }

    public var maxSlotsPerPage: Int {
        switch self {
        case .oneInch: return 20
        case .twoInch: return 12
        case .fiveInch: return 4
        case .sixInch: return 2
        case .nineGrid: return 9
        case .fullA4: return 1
        }
    }
}

public struct PrintPhotoSlotRect: Equatable, Sendable {
    public let index: Int
    public let xPx: Double
    public let yPx: Double
    public let widthPx: Double
    public let heightPx: Double
    public let xPt: Double
    public let yPt: Double
    public let widthPt: Double
    public let heightPt: Double
    public let rotateLandscape: Bool

    public init(
        index: Int,
        xPx: Double,
        yPx: Double,
        widthPx: Double,
        heightPx: Double,
        xPt: Double,
        yPt: Double,
        widthPt: Double,
        heightPt: Double,
        rotateLandscape: Bool = false
    ) {
        self.index = index
        self.xPx = xPx
        self.yPx = yPx
        self.widthPx = widthPx
        self.heightPx = heightPx
        self.xPt = xPt
        self.yPt = yPt
        self.widthPt = widthPt
        self.heightPt = heightPt
        self.rotateLandscape = rotateLandscape
    }
}

public struct PrintCropMarkSegment: Equatable, Sendable {
    public let x1Pt: Double
    public let y1Pt: Double
    public let x2Pt: Double
    public let y2Pt: Double
    public let x1Px: Double
    public let y1Px: Double
    public let x2Px: Double
    public let y2Px: Double

    public init(
        x1Pt: Double, y1Pt: Double, x2Pt: Double, y2Pt: Double,
        x1Px: Double, y1Px: Double, x2Px: Double, y2Px: Double
    ) {
        self.x1Pt = x1Pt; self.y1Pt = y1Pt; self.x2Pt = x2Pt; self.y2Pt = y2Pt
        self.x1Px = x1Px; self.y1Px = y1Px; self.x2Px = x2Px; self.y2Px = y2Px
    }
}

public struct A4PrintSheetLayout: Equatable, Sendable {
    public static let a4WidthMm: Double = 210.0
    public static let a4HeightMm: Double = 297.0
    public static let dpi: Int = 300
    public static let a4WidthPx: Int = 2480
    public static let a4HeightPx: Int = 3508
    public static let a4WidthPt: Double = 595.28
    public static let a4HeightPt: Double = 841.89

    public let preset: PhotoPrintLayoutPreset
    public let slots: [PrintPhotoSlotRect]
    public let cropMarks: [PrintCropMarkSegment]

    public init(preset: PhotoPrintLayoutPreset, slots: [PrintPhotoSlotRect], cropMarks: [PrintCropMarkSegment]) {
        self.preset = preset
        self.slots = slots
        self.cropMarks = cropMarks
    }
}

// MARK: - 2. Mobile Offline Vision AI Studio, 300 DPI Print Composer & GPS Clusterer

extension PhotoViewerAlgorithms {

    // MARK: 2A. 2x / 4x Edge-Preserving Super-Resolution Detail Recovery

    public static func applySuperResolutionRgba(
        rgba: Data,
        width: Int,
        height: Int,
        scaleFactor: Int = 2,
        detailStrength: Double = 0.58
    ) -> (data: Data, width: Int, height: Int) {
        let safeScale = scaleFactor >= 4 ? 4 : 2
        guard width >= 2, height >= 2, rgba.count >= width * height * 4 else {
            return (rgba, width, height)
        }
        // Protect mobile RAM budget (~16 MP output cap)
        let maxOutEdge = 4096
        let rawOutW = width * safeScale
        let rawOutH = height * safeScale
        let capRatio = min(1.0, Double(maxOutEdge) / Double(max(rawOutW, rawOutH)))
        let outW = max(width + 1, Int((Double(rawOutW) * capRatio).rounded()))
        let outH = max(height + 1, Int((Double(rawOutH) * capRatio).rounded()))

        let src = [UInt8](rgba)
        var upscaled = [UInt8](repeating: 255, count: outW * outH * 4)

        @inline(__always)
        func cubicWeight(_ x: Double) -> Double {
            let a = -0.5 // Catmull-Rom
            let ax = abs(x)
            if ax <= 1.0 {
                return (a + 2.0) * ax * ax * ax - (a + 3.0) * ax * ax + 1.0
            } else if ax < 2.0 {
                return a * ax * ax * ax - 5.0 * a * ax * ax + 8.0 * a * ax - 4.0 * a
            }
            return 0.0
        }

        // Pass 1: Catmull-Rom bicubic upscale with local min/max anti-ringing clamp
        for oy in 0..<outH {
            let sy = (Double(oy) + 0.5) * Double(height) / Double(outH) - 0.5
            let iy = Int(floor(sy))
            let fy = sy - Double(iy)
            let wy = (
                cubicWeight(-1.0 - fy),
                cubicWeight(-fy),
                cubicWeight(1.0 - fy),
                cubicWeight(2.0 - fy)
            )
            let ys = (
                max(0, min(height - 1, iy - 1)),
                max(0, min(height - 1, iy)),
                max(0, min(height - 1, iy + 1)),
                max(0, min(height - 1, iy + 2))
            )

            for ox in 0..<outW {
                let sx = (Double(ox) + 0.5) * Double(width) / Double(outW) - 0.5
                let ix = Int(floor(sx))
                let fx = sx - Double(ix)
                let wx = (
                    cubicWeight(-1.0 - fx),
                    cubicWeight(-fx),
                    cubicWeight(1.0 - fx),
                    cubicWeight(2.0 - fx)
                )
                let xs = (
                    max(0, min(width - 1, ix - 1)),
                    max(0, min(width - 1, ix)),
                    max(0, min(width - 1, ix + 1)),
                    max(0, min(width - 1, ix + 2))
                )

                let yArr = [ys.0, ys.1, ys.2, ys.3]
                let xArr = [xs.0, xs.1, xs.2, xs.3]
                let wyArr = [wy.0, wy.1, wy.2, wy.3]
                let wxArr = [wx.0, wx.1, wx.2, wx.3]

                let dstOff = (oy * outW + ox) * 4
                for c in 0..<4 {
                    var sum = 0.0
                    var lo = 255.0
                    var hi = 0.0
                    for r in 0..<4 {
                        let rowBase = yArr[r] * width
                        for k in 0..<4 {
                            let v = Double(src[(rowBase + xArr[k]) * 4 + c])
                            sum += v * wyArr[r] * wxArr[k]
                            if (r == 1 || r == 2) && (k == 1 || k == 2) {
                                if v < lo { lo = v }
                                if v > hi { hi = v }
                            }
                        }
                    }
                    // Soft overshoot allowance (4%) preserves crisp edge slope without halo ringing
                    let clamped = max(max(0.0, lo - 6.0), min(min(255.0, hi + 6.0), sum))
                    upscaled[dstOff + c] = clampU8(clamped)
                }
            }
        }

        let strength = max(0.0, min(1.2, detailStrength))
        guard strength > 0.02 else {
            return (Data(upscaled), outW, outH)
        }

        // Pass 2: Edge-preserving bilateral/guided micro-detail recovery
        var out = upscaled
        for y in 1..<(outH - 1) {
            for x in 1..<(outW - 1) {
                let cOff = (y * outW + x) * 4
                let cr = Double(upscaled[cOff])
                let cg = Double(upscaled[cOff + 1])
                let cb = Double(upscaled[cOff + 2])
                let cLuma = cr * 0.299 + cg * 0.587 + cb * 0.114

                let uOff = ((y - 1) * outW + x) * 4
                let dOff = ((y + 1) * outW + x) * 4
                let lOff = (y * outW + (x - 1)) * 4
                let rOff = (y * outW + (x + 1)) * 4

                let gx = abs(Double(upscaled[rOff]) - Double(upscaled[lOff]))
                    + abs(Double(upscaled[rOff + 1]) - Double(upscaled[lOff + 1]))
                let gy = abs(Double(upscaled[dOff]) - Double(upscaled[uOff]))
                    + abs(Double(upscaled[dOff + 1]) - Double(upscaled[uOff + 1]))
                let gradMag = (gx + gy) * 0.25

                // Suppress noise amplification in flat regions (< 5 luma delta) while sharpening real structure edges
                let edgeGate = min(1.0, max(0.0, (gradMag - 4.0) / 32.0))
                guard edgeGate > 0.01 else { continue }
                let gain = strength * edgeGate * (0.4 + 0.6 * (1.0 - abs(cLuma - 128.0) / 145.0))

                for ch in 0..<3 {
                    let center = Double(upscaled[cOff + ch])
                    let blur = (
                        Double(upscaled[uOff + ch]) +
                        Double(upscaled[dOff + ch]) +
                        Double(upscaled[lOff + ch]) +
                        Double(upscaled[rOff + ch])
                    ) * 0.25
                    out[cOff + ch] = clampU8(center + (center - blur) * gain)
                }
            }
        }
        return (Data(out), outW, outH)
    }

    // MARK: 2B. Guided-Filter Hair & Subject Alpha Matting

    /// Refines a coarse subject mask (from Vision segmentation or automatic border-background estimation)
    /// via an O(N) He-Sun-Tang edge-preserving Guided Filter + edge color decontamination.
    public static func applyGuidedFilterMattingRgba(
        rgba: Data,
        width: Int,
        height: Int,
        coarseMask: [UInt8]? = nil,
        radius: Int = 5,
        epsilon: Double = 0.0025,
        replaceRgb: (UInt8, UInt8, UInt8)? = nil
    ) -> Data {
        let total = width * height
        guard width >= 4, height >= 4, rgba.count >= total * 4 else { return rgba }
        var bytes = [UInt8](rgba)

        // Step 1: Build guide luminance I in [0, 1] and initial alpha p in [0, 1]
        var guide = [Double](repeating: 0.0, count: total)
        for i in 0..<total {
            let o = i * 4
            guide[i] = (Double(bytes[o]) * 0.299 + Double(bytes[o + 1]) * 0.587 + Double(bytes[o + 2]) * 0.114) / 255.0
        }

        var priorAlpha = [Double](repeating: 1.0, count: total)
        if let mask = coarseMask, mask.count >= total {
            for i in 0..<total {
                priorAlpha[i] = Double(mask[i]) / 255.0
            }
        } else {
            let seeded = applySmartCutoutRgba(rgba: rgba, width: width, height: height, tolerance: 38, feather: 22, replaceRgb: nil)
            let seededBytes = [UInt8](seeded)
            for i in 0..<total {
                priorAlpha[i] = Double(seededBytes[i * 4 + 3]) / 255.0
            }
        }

        // Step 2: O(N) Box-Filtered Linear Guided Image Filter
        let r = max(1, min(16, min(radius, min(width, height) / 3)))
        let eps = max(1e-5, epsilon)

        let meanI = boxMean2D(guide, width: width, height: height, radius: r)
        let meanP = boxMean2D(priorAlpha, width: width, height: height, radius: r)

        var prodII = [Double](repeating: 0.0, count: total)
        var prodIP = [Double](repeating: 0.0, count: total)
        for i in 0..<total {
            prodII[i] = guide[i] * guide[i]
            prodIP[i] = guide[i] * priorAlpha[i]
        }
        let corrI = boxMean2D(prodII, width: width, height: height, radius: r)
        let corrIP = boxMean2D(prodIP, width: width, height: height, radius: r)

        var aCoeff = [Double](repeating: 0.0, count: total)
        var bCoeff = [Double](repeating: 0.0, count: total)
        for i in 0..<total {
            let varI = max(0.0, corrI[i] - meanI[i] * meanI[i])
            let covIP = corrIP[i] - meanI[i] * meanP[i]
            let a = covIP / (varI + eps)
            aCoeff[i] = a
            bCoeff[i] = meanP[i] - a * meanI[i]
        }

        let meanA = boxMean2D(aCoeff, width: width, height: height, radius: r)
        let meanB = boxMean2D(bCoeff, width: width, height: height, radius: r)

        // Estimate mean background RGB from low-alpha pixels for hair edge color decontamination
        var bgR = 255.0; var bgG = 255.0; var bgB = 255.0
        var bgCnt = 0.0; var sr = 0.0; var sg = 0.0; var sb = 0.0
        for i in stride(from: 0, to: total, by: max(1, total / 2048)) where priorAlpha[i] < 0.08 {
            let o = i * 4
            sr += Double(bytes[o]); sg += Double(bytes[o + 1]); sb += Double(bytes[o + 2])
            bgCnt += 1.0
        }
        if bgCnt > 0 {
            bgR = sr / bgCnt; bgG = sg / bgCnt; bgB = sb / bgCnt
        }

        for i in 0..<total {
            var alpha = max(0.0, min(1.0, meanA[i] * guide[i] + meanB[i]))
            // Keep solid interior opaque & pure background clean while preserving hair transition [0.04..0.96]
            if alpha < 0.035 { alpha = 0.0 }
            else if alpha > 0.965 { alpha = 1.0 }

            let o = i * 4
            var fgR = Double(bytes[o])
            var fgG = Double(bytes[o + 1])
            var fgB = Double(bytes[o + 2])

            // Foreground color decontamination on semi-transparent hair wisps
            if alpha > 0.12 && alpha < 0.92 {
                let inv = 1.0 - alpha
                fgR = max(0.0, min(255.0, (fgR - bgR * inv * 0.55) / max(0.35, 1.0 - inv * 0.55)))
                fgG = max(0.0, min(255.0, (fgG - bgG * inv * 0.55) / max(0.35, 1.0 - inv * 0.55)))
                fgB = max(0.0, min(255.0, (fgB - bgB * inv * 0.55) / max(0.35, 1.0 - inv * 0.55)))
            }

            let origA = Double(bytes[o + 3]) / 255.0
            let finalA = origA * alpha
            if let rep = replaceRgb {
                let inv = 1.0 - finalA
                bytes[o] = clampU8(fgR * finalA + Double(rep.0) * inv)
                bytes[o + 1] = clampU8(fgG * finalA + Double(rep.1) * inv)
                bytes[o + 2] = clampU8(fgB * finalA + Double(rep.2) * inv)
                bytes[o + 3] = 255
            } else {
                bytes[o] = clampU8(fgR)
                bytes[o + 1] = clampU8(fgG)
                bytes[o + 2] = clampU8(fgB)
                bytes[o + 3] = clampU8(finalA * 255.0)
            }
        }
        return Data(bytes)
    }

    // MARK: 2C. Exemplar Patch-Matching Smart Eraser

    /// Synthesizes missing texture inside `(rx, ry, rw, rh)` via concentric onion-peel exemplar patch matching.
    public static func applyExemplarSmartEraserRgba(
        rgba: Data,
        width: Int,
        height: Int,
        rx: Int,
        ry: Int,
        rw: Int,
        rh: Int,
        patchRadius: Int = 2
    ) -> Data {
        let total = width * height
        guard width >= 6, height >= 6, rgba.count >= total * 4 else { return rgba }
        let x0 = max(0, min(width - 1, rx))
        let y0 = max(0, min(height - 1, ry))
        let x1 = max(x0 + 1, min(width, rx + rw))
        let y1 = max(y0 + 1, min(height, ry + rh))

        // For huge masks (> 90,000 px), initialize with harmonic boundary fill & blend exemplar texture
        if (x1 - x0) * (y1 - y0) > 90_000 {
            return applyMagicEraserRgba(rgba: rgba, width: width, height: height, rx: rx, ry: ry, rw: rw, rh: rh)
        }

        var out = [UInt8](rgba)
        var unknown = [Bool](repeating: false, count: total)
        var remaining = 0
        for y in y0..<y1 {
            for x in x0..<x1 {
                unknown[y * width + x] = true
                remaining += 1
            }
        }

        let pRad = max(1, min(3, patchRadius))
        let searchSpanX = max(10, min(42, (x1 - x0) + 12))
        let searchSpanY = max(10, min(42, (y1 - y0) + 12))
        let candMinX = max(pRad, x0 - searchSpanX)
        let candMaxX = min(width - 1 - pRad, x1 + searchSpanX - 1)
        let candMinY = max(pRad, y0 - searchSpanY)
        let candMaxY = min(height - 1 - pRad, y1 + searchSpanY - 1)
        let stepX = max(1, (candMaxX - candMinX) / 14)
        let stepY = max(1, (candMaxY - candMinY) / 14)

        var candidates: [(x: Int, y: Int)] = []
        if candMinY <= candMaxY && candMinX <= candMaxX {
            var cy = candMinY
            while cy <= candMaxY {
                var cx = candMinX
                while cx <= candMaxX {
                    let overlapsHole = (cx + pRad >= x0 && cx - pRad < x1 && cy + pRad >= y0 && cy - pRad < y1)
                    if !overlapsHole {
                        candidates.append((cx, cy))
                    }
                    cx += stepX
                }
                cy += stepY
            }
        }

        guard !candidates.isEmpty else {
            return applyMagicEraserRgba(rgba: rgba, width: width, height: height, rx: rx, ry: ry, rw: rw, rh: rh)
        }

        var safetyLayers = 0
        let maxLayers = max(x1 - x0, y1 - y0) + 4
        while remaining > 0 && safetyLayers < maxLayers {
            safetyLayers += 1
            var frontier: [(x: Int, y: Int)] = []
            for y in y0..<y1 {
                for x in x0..<x1 where unknown[y * width + x] {
                    let hasKnownNeighbor = (x > 0 && !unknown[y * width + x - 1])
                        || (x + 1 < width && !unknown[y * width + x + 1])
                        || (y > 0 && !unknown[(y - 1) * width + x])
                        || (y + 1 < height && !unknown[(y + 1) * width + x])
                    if hasKnownNeighbor {
                        frontier.append((x, y))
                    }
                }
            }
            if frontier.isEmpty { break }

            var layerColors: [(idx: Int, r: UInt8, g: UInt8, b: UInt8)] = []
            layerColors.reserveCapacity(frontier.count)

            for pt in frontier {
                var bestCand = candidates[0]
                var bestCost = Double.greatestFiniteMagnitude

                for cand in candidates {
                    var ssd = 0.0
                    var knownCnt = 0
                    for dy in -pRad...pRad {
                        let ty = pt.y + dy
                        if ty < 0 || ty >= height { continue }
                        for dx in -pRad...pRad {
                            let tx = pt.x + dx
                            if tx < 0 || tx >= width { continue }
                            let tIdx = ty * width + tx
                            if !unknown[tIdx] {
                                let tOff = tIdx * 4
                                let sOff = ((cand.y + dy) * width + (cand.x + dx)) * 4
                                let dr = Double(out[tOff]) - Double(out[sOff])
                                let dg = Double(out[tOff + 1]) - Double(out[sOff + 1])
                                let db = Double(out[tOff + 2]) - Double(out[sOff + 2])
                                ssd += dr * dr + dg * dg + db * db
                                knownCnt += 1
                            }
                        }
                    }
                    guard knownCnt > 0 else { continue }
                    let distPenalty = hypot(Double(pt.x - cand.x), Double(pt.y - cand.y)) * 1.8
                    let cost = (ssd / Double(knownCnt)) + distPenalty
                    if cost < bestCost {
                        bestCost = cost
                        bestCand = cand
                    }
                }

                let srcOff = (bestCand.y * width + bestCand.x) * 4
                layerColors.append((pt.y * width + pt.x, out[srcOff], out[srcOff + 1], out[srcOff + 2]))
            }

            for item in layerColors {
                let o = item.idx * 4
                out[o] = item.r
                out[o + 1] = item.g
                out[o + 2] = item.b
                out[o + 3] = 255
                unknown[item.idx] = false
                remaining -= 1
            }
        }
        return Data(out)
    }

    // MARK: 2D. Old-Photo Smart Colorize & Crease / Scratch Restoration

    public static func restoreAndColorizeOldPhotoRgba(
        rgba: Data,
        width: Int,
        height: Int,
        repairScratches: Bool = true,
        colorize: Bool = true,
        warmth: Double = 0.15
    ) -> Data {
        let total = width * height
        guard width >= 6, height >= 6, rgba.count >= total * 4 else { return rgba }
        var work = [UInt8](rgba)

        // Step 1: Crease & Scratch Detection + Orthogonal Inpainting
        if repairScratches {
            var luma = [Int](repeating: 0, count: total)
            for i in 0..<total {
                let o = i * 4
                luma[i] = (Int(work[o]) * 77 + Int(work[o + 1]) * 150 + Int(work[o + 2]) * 29) >> 8
            }

            var defectMask = [Bool](repeating: false, count: total)
            var neighbors = [Int](repeating: 0, count: 9)
            for y in 2..<(height - 2) {
                for x in 2..<(width - 2) {
                    let idx = y * width + x
                    let cVal = luma[idx]
                    // Sample 3x3 cross/ring at radius 2 to measure background envelope around narrow 1-2px cracks
                    neighbors[0] = luma[(y - 2) * width + x]
                    neighbors[1] = luma[(y + 2) * width + x]
                    neighbors[2] = luma[y * width + (x - 2)]
                    neighbors[3] = luma[y * width + (x + 2)]
                    neighbors[4] = luma[(y - 2) * width + (x - 2)]
                    neighbors[5] = luma[(y - 2) * width + (x + 2)]
                    neighbors[6] = luma[(y + 2) * width + (x - 2)]
                    neighbors[7] = luma[(y + 2) * width + (x + 2)]
                    neighbors[8] = cVal
                    neighbors.sort()
                    let med = neighbors[4]

                    let hContrast = min(abs(cVal - luma[y * width + (x - 2)]), abs(cVal - luma[y * width + (x + 2)]))
                    let vContrast = min(abs(cVal - luma[(y - 2) * width + x]), abs(cVal - luma[(y + 2) * width + x]))
                    let isThinSpike = max(hContrast, vContrast) >= 34

                    // Bright white paper crease or sharp dark emulsion scratch
                    if isThinSpike && (cVal - med >= 34 || med - cVal >= 40) {
                        defectMask[idx] = true
                    }
                }
            }

            let snapshot = work
            for y in 1..<(height - 1) {
                for x in 1..<(width - 1) where defectMask[y * width + x] {
                    var sr = 0.0; var sg = 0.0; var sb = 0.0; var wSum = 0.0
                    for dy in -2...2 {
                        let ny = y + dy
                        if ny < 0 || ny >= height { continue }
                        for dx in -2...2 {
                            let nx = x + dx
                            if nx < 0 || nx >= width || (dx == 0 && dy == 0) { continue }
                            let nIdx = ny * width + nx
                            if !defectMask[nIdx] {
                                let w = 1.0 / Double(abs(dx) + abs(dy))
                                let no = nIdx * 4
                                sr += Double(snapshot[no]) * w
                                sg += Double(snapshot[no + 1]) * w
                                sb += Double(snapshot[no + 2]) * w
                                wSum += w
                            }
                        }
                    }
                    if wSum > 0 {
                        let o = (y * width + x) * 4
                        work[o] = clampU8(sr / wSum)
                        work[o + 1] = clampU8(sg / wSum)
                        work[o + 2] = clampU8(sb / wSum)
                    }
                }
            }
        }

        // Step 2: Faded Tonal Range Normalization (2%..98% percentile stretch)
        var hist = [Int](repeating: 0, count: 256)
        for i in 0..<total {
            let o = i * 4
            let l = min(255, (Int(work[o]) * 77 + Int(work[o + 1]) * 150 + Int(work[o + 2]) * 29) >> 8)
            hist[l] += 1
        }
        var lo = 0; var hi = 255; var acc = 0
        let lowTarget = max(1, total / 50)
        let highTarget = max(1, total * 98 / 100)
        for v in 0..<256 { acc += hist[v]; if acc >= lowTarget { lo = v; break } }
        acc = 0
        for v in 0..<256 { acc += hist[v]; if acc >= highTarget { hi = v; break } }
        let span = Double(max(40, hi - lo))
        let loD = Double(lo)

        var normLuma = [Double](repeating: 0.0, count: total)
        for i in 0..<total {
            let o = i * 4
            let rawL = Double(work[o]) * 0.299 + Double(work[o + 1]) * 0.587 + Double(work[o + 2]) * 0.114
            normLuma[i] = max(0.0, min(255.0, (rawL - loD) * 255.0 / span))
        }

        if !colorize {
            for i in 0..<total {
                let o = i * 4
                let v = clampU8(normLuma[i])
                work[o] = v; work[o + 1] = v; work[o + 2] = v
            }
            return Data(work)
        }

        // Step 3: Offline Spatial-Luminance Semantic Smart Colorization
        let smoothLuma = boxMean2D(normLuma, width: width, height: height, radius: max(2, min(width, height) / 28))
        let clampedWarmth = max(-1.0, min(1.0, warmth))

        for y in 0..<height {
            let yNorm = Double(y) / Double(max(1, height - 1))
            for x in 0..<width {
                let xNorm = Double(x) / Double(max(1, width - 1))
                let idx = y * width + x
                let o = idx * 4
                let yVal = normLuma[idx]
                let localTexture = abs(yVal - smoothLuma[idx])

                // Protect deep shadows & pure highlights from false tinting
                let midtoneBell = sin(max(0.0, min(1.0, yVal / 255.0)) * .pi)
                let satEnvelope = pow(max(0.0, midtoneBell), 0.78)

                // Spatial semantic priors:
                // 1) Upper smooth bright zone -> atmospheric sky azure (Cb > 0, Cr < 0)
                let skyWeight = max(0.0, (0.48 - yNorm) / 0.48)
                    * max(0.0, min(1.0, (yVal - 115.0) / 95.0))
                    * max(0.2, 1.0 - localTexture / 32.0)

                // 2) Central portrait zone + mid-bright smooth luminance -> warm natural skin/sunlight (Cr > 0, Cb < 0)
                let radialDist = hypot(xNorm - 0.5, (yNorm - 0.46) * 1.15)
                let centerWeight = max(0.0, 1.0 - radialDist * 1.55)
                    * max(0.0, 1.0 - abs(yVal - 158.0) / 90.0)

                // 3) Lower-half textured midtones -> natural foliage / earth harmony
                let groundWeight = max(0.0, (yNorm - 0.42) / 0.58)
                    * max(0.0, 1.0 - abs(yVal - 105.0) / 85.0)

                var dCb = skyWeight * 16.0 - centerWeight * 9.0 - groundWeight * 7.0 - clampedWarmth * 6.0
                var dCr = -skyWeight * 10.0 + centerWeight * 16.5 + groundWeight * 4.5 + clampedWarmth * 8.0

                // Preserve subtle existing color if original photo already had residual chroma
                let origR = Double(work[o]); let origG = Double(work[o + 1]); let origB = Double(work[o + 2])
                let origChroma = max(origR, origG, origB) - min(origR, origG, origB)
                if origChroma > 24.0 {
                    let origCb = -0.168736 * origR - 0.331264 * origG + 0.5 * origB
                    let origCr = 0.5 * origR - 0.418688 * origG - 0.081312 * origB
                    let keep = min(0.75, (origChroma - 24.0) / 60.0)
                    dCb = dCb * (1.0 - keep) + origCb * keep
                    dCr = dCr * (1.0 - keep) + origCr * keep
                } else {
                    dCb *= satEnvelope
                    dCr *= satEnvelope
                }

                let outR = yVal + 1.402 * dCr
                let outG = yVal - 0.344136 * dCb - 0.714136 * dCr
                let outB = yVal + 1.772 * dCb

                work[o] = clampU8(outR)
                work[o + 1] = clampU8(outG)
                work[o + 2] = clampU8(outB)
            }
        }
        return Data(work)
    }

    // MARK: 2E. 300 DPI Multi-Size Photo Print A4 Layout Composer + Crop Marks

    public static func computeA4PrintLayout300Dpi(
        preset: PhotoPrintLayoutPreset,
        copiesCount: Int = 0,
        includeCropMarks: Bool = true
    ) -> A4PrintSheetLayout {
        let a4Wmm = A4PrintSheetLayout.a4WidthMm
        let a4Hmm = A4PrintSheetLayout.a4HeightMm
        let mmToPx = Double(A4PrintSheetLayout.a4WidthPx) / a4Wmm
        let mmToPt = A4PrintSheetLayout.a4WidthPt / a4Wmm

        let cellWmm: Double
        let cellHmm: Double
        let cols: Int
        let rows: Int
        let gapMm: Double
        let rotateSlot: Bool

        switch preset {
        case .oneInch:
            cellWmm = 25.0; cellHmm = 35.0; cols = 5; rows = 4; gapMm = 6.0; rotateSlot = false
        case .twoInch:
            cellWmm = 35.0; cellHmm = 49.0; cols = 4; rows = 3; gapMm = 8.0; rotateSlot = false
        case .fiveInch:
            cellWmm = 89.0; cellHmm = 127.0; cols = 2; rows = 2; gapMm = 8.0; rotateSlot = false
        case .sixInch:
            // Landscape 152x102mm fits 2-up cleanly on 210x297mm A4
            cellWmm = 152.0; cellHmm = 102.0; cols = 1; rows = 2; gapMm = 14.0; rotateSlot = true
        case .nineGrid:
            cellWmm = 56.0; cellHmm = 78.0; cols = 3; rows = 3; gapMm = 6.0; rotateSlot = false
        case .fullA4:
            cellWmm = 190.0; cellHmm = 277.0; cols = 1; rows = 1; gapMm = 0.0; rotateSlot = false
        }

        let maxCap = cols * rows
        let activeCount = copiesCount > 0 ? max(1, min(maxCap, copiesCount)) : maxCap

        let gridWmm = Double(cols) * cellWmm + Double(max(0, cols - 1)) * gapMm
        let gridHmm = Double(rows) * cellHmm + Double(max(0, rows - 1)) * gapMm
        let startXmm = max(6.0, (a4Wmm - gridWmm) * 0.5)
        let startYmm = max(6.0, (a4Hmm - gridHmm) * 0.5)

        var slots: [PrintPhotoSlotRect] = []
        var marks: [PrintCropMarkSegment] = []

        let markOffsetMm = 1.2
        let markLenMm = 3.2

        func appendLine(x1Mm: Double, y1Mm: Double, x2Mm: Double, y2Mm: Double) {
            marks.append(PrintCropMarkSegment(
                x1Pt: x1Mm * mmToPt, y1Pt: y1Mm * mmToPt,
                x2Pt: x2Mm * mmToPt, y2Pt: y2Mm * mmToPt,
                x1Px: x1Mm * mmToPx, y1Px: y1Mm * mmToPx,
                x2Px: x2Mm * mmToPx, y2Px: y2Mm * mmToPx
            ))
        }

        for idx in 0..<activeCount {
            let r = idx / cols
            let c = idx % cols
            let xMm = startXmm + Double(c) * (cellWmm + gapMm)
            let yMm = startYmm + Double(r) * (cellHmm + gapMm)
            let rightMm = xMm + cellWmm
            let botMm = yMm + cellHmm

            slots.append(PrintPhotoSlotRect(
                index: idx,
                xPx: xMm * mmToPx,
                yPx: yMm * mmToPx,
                widthPx: cellWmm * mmToPx,
                heightPx: cellHmm * mmToPx,
                xPt: xMm * mmToPt,
                yPt: yMm * mmToPt,
                widthPt: cellWmm * mmToPt,
                heightPt: cellHmm * mmToPt,
                rotateLandscape: rotateSlot
            ))

            if includeCropMarks && preset != .fullA4 {
                // Top-left L mark
                appendLine(x1Mm: xMm - markOffsetMm - markLenMm, y1Mm: yMm, x2Mm: xMm - markOffsetMm, y2Mm: yMm)
                appendLine(x1Mm: xMm, y1Mm: yMm - markOffsetMm - markLenMm, x2Mm: xMm, y2Mm: yMm - markOffsetMm)
                // Top-right L mark
                appendLine(x1Mm: rightMm + markOffsetMm, y1Mm: yMm, x2Mm: rightMm + markOffsetMm + markLenMm, y2Mm: yMm)
                appendLine(x1Mm: rightMm, y1Mm: yMm - markOffsetMm - markLenMm, x2Mm: rightMm, y2Mm: yMm - markOffsetMm)
                // Bottom-left L mark
                appendLine(x1Mm: xMm - markOffsetMm - markLenMm, y1Mm: botMm, x2Mm: xMm - markOffsetMm, y2Mm: botMm)
                appendLine(x1Mm: xMm, y1Mm: botMm + markOffsetMm, x2Mm: xMm, y2Mm: botMm + markOffsetMm + markLenMm)
                // Bottom-right L mark
                appendLine(x1Mm: rightMm + markOffsetMm, y1Mm: botMm, x2Mm: rightMm + markOffsetMm + markLenMm, y2Mm: botMm)
                appendLine(x1Mm: rightMm, y1Mm: botMm + markOffsetMm, x2Mm: rightMm, y2Mm: botMm + markOffsetMm + markLenMm)
            }
        }

        return A4PrintSheetLayout(preset: preset, slots: slots, cropMarks: marks)
    }

    // MARK: 2F. Offline EXIF GPS Coordinate Clusterer

    private struct OfflineCityAnchor {
        let name: String
        let lat: Double
        let lon: Double
        let radiusDeg: Double
    }

    private static let offlineCityTable: [OfflineCityAnchor] = [
        OfflineCityAnchor(name: "北京", lat: 39.9042, lon: 116.4074, radiusDeg: 0.65),
        OfflineCityAnchor(name: "上海", lat: 31.2304, lon: 121.4737, radiusDeg: 0.60),
        OfflineCityAnchor(name: "广州", lat: 23.1291, lon: 113.2644, radiusDeg: 0.50),
        OfflineCityAnchor(name: "深圳", lat: 22.5431, lon: 114.0579, radiusDeg: 0.45),
        OfflineCityAnchor(name: "杭州", lat: 30.2741, lon: 120.1551, radiusDeg: 0.55),
        OfflineCityAnchor(name: "成都", lat: 30.5728, lon: 104.0668, radiusDeg: 0.60),
        OfflineCityAnchor(name: "重庆", lat: 29.5630, lon: 106.5516, radiusDeg: 0.65),
        OfflineCityAnchor(name: "武汉", lat: 30.5928, lon: 114.3055, radiusDeg: 0.55),
        OfflineCityAnchor(name: "西安", lat: 34.3416, lon: 108.9398, radiusDeg: 0.55),
        OfflineCityAnchor(name: "南京", lat: 32.0603, lon: 118.7969, radiusDeg: 0.50),
        OfflineCityAnchor(name: "苏州", lat: 31.2989, lon: 120.5853, radiusDeg: 0.45),
        OfflineCityAnchor(name: "天津", lat: 39.3434, lon: 117.3616, radiusDeg: 0.55),
        OfflineCityAnchor(name: "长沙", lat: 28.2282, lon: 112.9388, radiusDeg: 0.50),
        OfflineCityAnchor(name: "青岛", lat: 36.0671, lon: 120.3826, radiusDeg: 0.50),
        OfflineCityAnchor(name: "厦门", lat: 24.4798, lon: 118.0894, radiusDeg: 0.40),
        OfflineCityAnchor(name: "香港", lat: 22.3193, lon: 114.1694, radiusDeg: 0.35),
        OfflineCityAnchor(name: "台北", lat: 25.0330, lon: 121.5654, radiusDeg: 0.40),
        OfflineCityAnchor(name: "东京", lat: 35.6762, lon: 139.6503, radiusDeg: 0.55),
        OfflineCityAnchor(name: "新加坡", lat: 1.3521, lon: 103.8198, radiusDeg: 0.35),
        OfflineCityAnchor(name: "伦敦", lat: 51.5074, lon: -0.1278, radiusDeg: 0.55),
        OfflineCityAnchor(name: "纽约", lat: 40.7128, lon: -74.0060, radiusDeg: 0.55)
    ]

    public static func clusterPhotosByGpsLocation(
        items: [PhotoViewerAlbumItem],
        cellDegrees: Double = 0.08
    ) -> [PhotoGpsCluster] {
        let step = max(0.01, min(5.0, cellDegrees))
        var buckets: [String: (sumLat: Double, sumLon: Double, keys: [String])] = [:]

        for item in items {
            guard let lat = item.gpsLat, let lon = item.gpsLon,
                  lat.isFinite, lon.isFinite,
                  abs(lat) <= 90.0, abs(lon) <= 180.0,
                  !(abs(lat) < 0.0001 && abs(lon) < 0.0001) else {
                continue
            }
            let qLat = Int((lat / step).rounded())
            let qLon = Int((lon / step).rounded())
            let key = "\(qLat)_\(qLon)"
            var cur = buckets[key] ?? (0.0, 0.0, [])
            cur.sumLat += lat
            cur.sumLon += lon
            cur.keys.append(item.sourceKey)
            buckets[key] = cur
        }

        var clusters: [PhotoGpsCluster] = []
        for (bKey, val) in buckets where !val.keys.isEmpty {
            let cnt = Double(val.keys.count)
            let cLat = val.sumLat / cnt
            let cLon = val.sumLon / cnt
            let label = resolveOfflinePlaceLabel(lat: cLat, lon: cLon)
            clusters.append(PhotoGpsCluster(
                id: "gps_\(bKey)",
                label: label,
                centerLat: cLat,
                centerLon: cLon,
                itemKeys: val.keys
            ))
        }

        // Merge clusters that resolved to the same city name so the filter bar stays concise
        var mergedByLabel: [String: PhotoGpsCluster] = [:]
        for cl in clusters {
            if var existing = mergedByLabel[cl.label] {
                let totalCnt = Double(existing.itemKeys.count + cl.itemKeys.count)
                existing.centerLat = (existing.centerLat * Double(existing.itemKeys.count) + cl.centerLat * Double(cl.itemKeys.count)) / totalCnt
                existing.centerLon = (existing.centerLon * Double(existing.itemKeys.count) + cl.centerLon * Double(cl.itemKeys.count)) / totalCnt
                existing.itemKeys.append(contentsOf: cl.itemKeys)
                mergedByLabel[cl.label] = existing
            } else {
                mergedByLabel[cl.label] = cl
            }
        }

        return mergedByLabel.values.sorted { a, b in
            a.itemKeys.count != b.itemKeys.count ? a.itemKeys.count > b.itemKeys.count : a.label < b.label
        }
    }

    public static func resolveOfflinePlaceLabel(lat: Double, lon: Double) -> String {
        var bestCity: String? = nil
        var bestDist = Double.greatestFiniteMagnitude
        for city in offlineCityTable {
            let d = hypot(lat - city.lat, lon - city.lon)
            if d <= city.radiusDeg && d < bestDist {
                bestDist = d
                bestCity = city.name
            }
        }
        if let matched = bestCity {
            return matched
        }
        let ns = lat >= 0 ? "北纬" : "南纬"
        let ew = lon >= 0 ? "东经" : "西经"
        return String(format: "%@%.2f°·%@%.2f°", ns, abs(lat), ew, abs(lon))
    }

    // MARK: Fast O(N) Separable Box Mean Helper

    private static func boxMean2D(_ src: [Double], width: Int, height: Int, radius: Int) -> [Double] {
        let total = width * height
        guard radius > 0, width > 1, height > 1, src.count >= total else { return src }
        var horiz = [Double](repeating: 0.0, count: total)
        var rowPrefix = [Double](repeating: 0.0, count: width + 1)

        for y in 0..<height {
            let base = y * width
            rowPrefix[0] = 0.0
            for x in 0..<width {
                rowPrefix[x + 1] = rowPrefix[x] + src[base + x]
            }
            for x in 0..<width {
                let x0 = max(0, x - radius)
                let x1 = min(width - 1, x + radius)
                horiz[base + x] = (rowPrefix[x1 + 1] - rowPrefix[x0]) / Double(x1 - x0 + 1)
            }
        }

        var out = [Double](repeating: 0.0, count: total)
        var colPrefix = [Double](repeating: 0.0, count: height + 1)
        for x in 0..<width {
            colPrefix[0] = 0.0
            for y in 0..<height {
                colPrefix[y + 1] = colPrefix[y] + horiz[y * width + x]
            }
            for y in 0..<height {
                let y0 = max(0, y - radius)
                let y1 = min(height - 1, y + radius)
                out[y * width + x] = (colPrefix[y1 + 1] - colPrefix[y0]) / Double(y1 - y0 + 1)
            }
        }
        return out
    }

    @inline(__always)
    private static func clampU8(_ v: Double) -> UInt8 {
        guard v.isFinite else { return 0 }
        if v <= 0.0 { return 0 }
        if v >= 255.0 { return 255 }
        return UInt8(v.rounded())
    }
}
