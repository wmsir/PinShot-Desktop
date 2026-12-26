import Compression
import Foundation

// MARK: - 1. Exam Question Auto-Segmentation, Mistake Bank (错题本) & Practice Exam A4 Layout Planner

public enum MistakeSubject: String, CaseIterable, Codable, Sendable {
    case all = "all"
    case math = "math"
    case physics = "physics"
    case chemistry = "chemistry"
    case english = "english"
    case chinese = "chinese"
    case biology = "biology"
    case general = "general"

    public var label: String {
        switch self {
        case .all: return "全部学科"
        case .math: return "数学"
        case .physics: return "物理"
        case .chemistry: return "化学"
        case .english: return "英语"
        case .chinese: return "语文"
        case .biology: return "生物"
        case .general: return "综合"
        }
    }

    public static var selectableSubjects: [MistakeSubject] {
        allCases.filter { $0 != .all }
    }

    public static func inferSubject(from text: String) -> MistakeSubject {
        let s = text.lowercased()
        if MathChemFormulaRecognizer.isChemicalEquation(text)
            || ["化学", "溶液", "摩尔", "反应", "离子", "沉淀", "氧化", "h2so4", "naoh", "co2"].contains(where: { s.contains($0) }) {
            return .chemistry
        }
        if ["动能", "电场", "磁场", "加速度", "牛顿", "电阻", "电压", "受力", "匀速", "光滑水平"].contains(where: { s.contains($0) }) {
            return .physics
        }
        if ["细胞", "基因", "染色体", "光合作用", "蛋白质", "生态", "遗传", "酶"].contains(where: { s.contains($0) }) {
            return .biology
        }
        if ["函数", "方程", "椭圆", "抛物线", "三角形", "向量", "导数", "数列", "概率", "sin", "cos", "∫", "√"].contains(where: { s.contains($0) }) {
            return .math
        }
        if ["文言文", "古诗", "阅读下面", "修辞", "赏析", "成语", "病句"].contains(where: { s.contains($0) }) {
            return .chinese
        }
        let asciiLetters = text.filter { $0.isASCII && $0.isLetter }.count
        let cjkChars = text.unicodeScalars.filter { (0x4E00...0x9FFF).contains($0.value) }.count
        if asciiLetters >= 24 && asciiLetters > cjkChars * 2 {
            return .english
        }
        return .general
    }
}

public enum ExamAnswerSpacingPreset: String, CaseIterable, Codable, Sendable {
    case compact = "compact"
    case standard = "standard"
    case generous = "generous"

    public var label: String {
        switch self {
        case .compact: return "紧凑留白"
        case .standard: return "标准答题区"
        case .generous: return "宽裕演算区"
        }
    }

    public var blankHeightPt: Double {
        switch self {
        case .compact: return 54.0
        case .standard: return 106.0
        case .generous: return 172.0
        }
    }
}

public struct SegmentedExamQuestion: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var questionLabel: String
    public var stemText: String
    public var subject: MistakeSubject
    public var normLeft: Double
    public var normTop: Double
    public var normRight: Double
    public var normBottom: Double

    public init(
        id: String = UUID().uuidString,
        questionLabel: String,
        stemText: String,
        subject: MistakeSubject,
        normLeft: Double,
        normTop: Double,
        normRight: Double,
        normBottom: Double
    ) {
        self.id = id
        self.questionLabel = questionLabel
        self.stemText = stemText
        self.subject = subject
        self.normLeft = max(0.0, min(0.99, normLeft))
        self.normTop = max(0.0, min(0.99, normTop))
        self.normRight = max(self.normLeft + 0.01, min(1.0, normRight))
        self.normBottom = max(self.normTop + 0.01, min(1.0, normBottom))
    }
}

public struct MistakeBankItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var subject: MistakeSubject
    public var questionLabel: String
    public var stemText: String
    public var userNote: String
    public var answerKeyText: String
    public var croppedImageFileName: String
    public var sourcePaperTitle: String
    public var masteryLevel: Int
    public var createdAtMs: Int64

    public init(
        id: String = UUID().uuidString,
        subject: MistakeSubject,
        questionLabel: String,
        stemText: String,
        userNote: String = "",
        answerKeyText: String = "",
        croppedImageFileName: String,
        sourcePaperTitle: String = "试卷错题",
        masteryLevel: Int = 0,
        createdAtMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000.0)
    ) {
        self.id = id
        self.subject = subject == .all ? .general : subject
        self.questionLabel = questionLabel
        self.stemText = stemText
        self.userNote = userNote
        self.answerKeyText = answerKeyText
        self.croppedImageFileName = croppedImageFileName
        self.sourcePaperTitle = sourcePaperTitle
        self.masteryLevel = max(0, min(2, masteryLevel))
        self.createdAtMs = createdAtMs
    }
}

public struct MistakePracticePaperConfig: Codable, Equatable, Sendable {
    public var paperTitle: String
    public var subjectSubtitle: String
    public var spacingPreset: ExamAnswerSpacingPreset
    public var includeNotesAndAnswersAtEnd: Bool
    public var showStudentInfoLine: Bool

    public init(
        paperTitle: String = "错题巩固组卷练习",
        subjectSubtitle: String = "专项突破练习卷",
        spacingPreset: ExamAnswerSpacingPreset = .standard,
        includeNotesAndAnswersAtEnd: Bool = true,
        showStudentInfoLine: Bool = true
    ) {
        self.paperTitle = paperTitle
        self.subjectSubtitle = subjectSubtitle
        self.spacingPreset = spacingPreset
        self.includeNotesAndAnswersAtEnd = includeNotesAndAnswersAtEnd
        self.showStudentInfoLine = showStudentInfoLine
    }
}

public struct PlannedExamQuestionPlacement: Equatable, Sendable {
    public let itemIndex: Int
    public let displayNumber: Int
    public let headerYPt: Double
    public let imageXPt: Double
    public let imageYPt: Double
    public let imageWidthPt: Double
    public let imageHeightPt: Double
    public let answerBoxYPt: Double
    public let answerBoxHeightPt: Double

    public init(
        itemIndex: Int,
        displayNumber: Int,
        headerYPt: Double,
        imageXPt: Double,
        imageYPt: Double,
        imageWidthPt: Double,
        imageHeightPt: Double,
        answerBoxYPt: Double,
        answerBoxHeightPt: Double
    ) {
        self.itemIndex = itemIndex
        self.displayNumber = displayNumber
        self.headerYPt = headerYPt
        self.imageXPt = imageXPt
        self.imageYPt = imageYPt
        self.imageWidthPt = imageWidthPt
        self.imageHeightPt = imageHeightPt
        self.answerBoxYPt = answerBoxYPt
        self.answerBoxHeightPt = answerBoxHeightPt
    }
}

public struct PlannedPracticeExamPage: Equatable, Sendable {
    public let pageNumber: Int
    public let isFirstQuestionPage: Bool
    public let placements: [PlannedExamQuestionPlacement]

    public init(pageNumber: Int, isFirstQuestionPage: Bool, placements: [PlannedExamQuestionPlacement]) {
        self.pageNumber = pageNumber
        self.isFirstQuestionPage = isFirstQuestionPage
        self.placements = placements
    }
}

public enum ExamQuestionSegmenter {

    /// Detects individual exam questions from OCR line boxes (`1.` / `2、` / `第1题` / `一、` + horizontal whitespace gaps).
    public static func segmentQuestions(lines: [OcrLineBox]) -> [SegmentedExamQuestion] {
        let valid = lines.filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        guard !valid.isEmpty else { return [] }

        let twoCol = DocScannerAlgorithms.detectTwoColumnLayout(lines: valid)
        if twoCol.isTwoColumn {
            let midX = 0.50
            let leftLines = valid.filter { (($0.left + $0.right) * 0.5) <= midX }
            let rightLines = valid.filter { (($0.left + $0.right) * 0.5) > midX }
            let leftQs = segmentSingleColumnQuestions(leftLines, colMinX: 0.02, colMaxX: 0.495, startIndex: 1)
            let rightQs = segmentSingleColumnQuestions(rightLines, colMinX: 0.505, colMaxX: 0.98, startIndex: leftQs.count + 1)
            return leftQs + rightQs
        }
        return segmentSingleColumnQuestions(valid, colMinX: 0.02, colMaxX: 0.98, startIndex: 1)
    }

    private static func segmentSingleColumnQuestions(
        _ rawLines: [OcrLineBox],
        colMinX: Double,
        colMaxX: Double,
        startIndex: Int
    ) -> [SegmentedExamQuestion] {
        guard !rawLines.isEmpty else { return [] }
        let rows = mergeSameVisualLines(rawLines)
        guard !rows.isEmpty else { return [] }

        let leftMarginAnchorLimit = colMinX + (colMaxX - colMinX) * 0.36
        var groups: [(label: String, boxes: [OcrLineBox])] = []
        var activeSectionPrefix = ""

        for row in rows {
            let rowText = row.map(\.text).joined(separator: " ").trimmingCharacters(in: .whitespacesAndNewlines)
            let rowLeft = row.map(\.left).min() ?? colMinX
            let rowTop = row.map(\.top).min() ?? 0.0
            let anchor = parseQuestionAnchor(rowText)

            if anchor.isSectionHeader {
                activeSectionPrefix = anchor.label
                continue
            }

            let prevBottom = groups.last?.boxes.map(\.bottom).max() ?? rowTop
            let vGap = rowTop - prevBottom
            let avgLineH = max(0.015, (row.map { $0.bottom - $0.top }.max() ?? 0.025))
            let isNearLeft = rowLeft <= leftMarginAnchorLimit
            let isOptionRow = looksLikeChoiceOptionLine(rowText)

            if anchor.matched && isNearLeft && !isOptionRow {
                let qLabel = activeSectionPrefix.isEmpty ? anchor.label : "\(activeSectionPrefix) \(anchor.label)"
                groups.append((label: qLabel, boxes: row))
            } else if !groups.isEmpty && !isOptionRow && isNearLeft && vGap > max(0.085, avgLineH * 3.4) {
                let autoNum = startIndex + groups.count
                groups.append((label: "第 \(autoNum) 题", boxes: row))
            } else if !groups.isEmpty {
                groups[groups.count - 1].boxes.append(contentsOf: row)
            } else {
                groups.append((label: "第 \(startIndex) 题", boxes: row))
            }
        }

        var results: [SegmentedExamQuestion] = []
        for (idx, grp) in groups.enumerated() {
            let stem = grp.boxes.map(\.text).joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !stem.isEmpty else { continue }
            let minL = grp.boxes.map(\.left).min() ?? colMinX
            let maxR = grp.boxes.map(\.right).max() ?? colMaxX
            let minT = grp.boxes.map(\.top).min() ?? 0.0
            let maxB = grp.boxes.map(\.bottom).max() ?? 1.0

            let padX = 0.016
            let padY = 0.010
            let nextTop = (idx + 1 < groups.count) ? (groups[idx + 1].boxes.map(\.top).min() ?? 1.0) : 1.0
            let safeBottom = min(max(minT + 0.02, maxB + padY), max(minT + 0.02, nextTop - 0.003))

            results.append(SegmentedExamQuestion(
                id: "exam_q_\(startIndex + idx)",
                questionLabel: grp.label,
                stemText: stem,
                subject: MistakeSubject.inferSubject(from: stem),
                normLeft: max(colMinX * 0.5, minL - padX),
                normTop: max(0.0, minT - padY),
                normRight: min(min(1.0, colMaxX + padX), maxR + padX),
                normBottom: min(1.0, safeBottom)
            ))
        }
        return results
    }

    private static func mergeSameVisualLines(_ boxes: [OcrLineBox]) -> [[OcrLineBox]] {
        let sorted = boxes.sorted { a, b in
            let ay = (a.top + a.bottom) * 0.5
            let by = (b.top + b.bottom) * 0.5
            return abs(ay - by) < 0.008 ? (a.left < b.left) : (ay < by)
        }
        var rows: [[OcrLineBox]] = []
        for b in sorted {
            let cy = (b.top + b.bottom) * 0.5
            let bh = max(0.008, b.bottom - b.top)
            if let lastIdx = rows.indices.last {
                let prevCy = rows[lastIdx].map { ($0.top + $0.bottom) * 0.5 }.reduce(0.0, +) / Double(rows[lastIdx].count)
                let prevH = rows[lastIdx].map { max(0.008, $0.bottom - $0.top) }.max() ?? bh
                if abs(cy - prevCy) <= max(bh, prevH) * 0.55 {
                    rows[lastIdx].append(b)
                    rows[lastIdx].sort { $0.left < $1.left }
                    continue
                }
            }
            rows.append([b])
        }
        return rows
    }

    public static func parseQuestionAnchor(_ rawLine: String) -> (matched: Bool, label: String, isSectionHeader: Bool) {
        let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return (false, "", false) }
        let ns = trimmed as NSString
        let fullRange = NSRange(location: 0, length: ns.length)

        // Section headers: "一、选择题", "（二）填空题", "二. 解答题"
        if let secRe = try? NSRegularExpression(pattern: #"^(?:[（(]?[一二三四五六七八九十]+[）)]?[、.．\s])\s*\S+"#),
           let m = secRe.firstMatch(in: trimmed, range: fullRange) {
            let prefix = ns.substring(with: m.range).components(separatedBy: .whitespaces).first ?? ""
            let shortLabel = String(prefix.prefix(4))
            return (true, shortLabel, true)
        }

        // Question anchors: "1.", "2、", "12．", "第3题", "第 3 题", "[4]", "Q5."
        let patterns: [(String, Bool)] = [
            (#"^第\s*(\d{1,3})\s*题"#, true),
            (#"^(\d{1,3})\s*[.、．:：]\s*\S+"#, true),
            (#"^[（(\[]\s*(\d{1,2})\s*[）)\]]\s*(?:[（(]\d+\s*分[）)]|\S{2,})"#, true),
            (#"^[Qq]\s*(\d{1,3})\s*[.、:：]\s*\S+"#, true)
        ]
        for (pat, _) in patterns {
            if let re = try? NSRegularExpression(pattern: pat),
               let m = re.firstMatch(in: trimmed, range: fullRange),
               m.numberOfRanges >= 2 {
                let numStr = ns.substring(with: m.range(at: 1))
                // Guard against year numbers like "2026."
                if let n = Int(numStr), n >= 1, n <= 150 {
                    return (true, "第 \(n) 题", false)
                }
            }
        }
        return (false, "", false)
    }

    private static func looksLikeChoiceOptionLine(_ text: String) -> Bool {
        let t = text.trimmingCharacters(in: .whitespaces)
        guard let first = t.first else { return false }
        if "ABCDabcd".contains(first) && t.count >= 2 {
            let second = t[t.index(after: t.startIndex)]
            if ".、．)）:： ".contains(second) { return true }
        }
        return false
    }

    /// Crops an exam question region and erases blue/red teacher marks + pencil handwriting back to clean white paper.
    public static func cropAndCleanQuestionRgba(
        pageRgba: Data,
        pageWidth: Int,
        pageHeight: Int,
        question: SegmentedExamQuestion,
        eraseHandwriting: Bool = true
    ) -> (rgba: Data, width: Int, height: Int) {
        guard pageWidth >= 4, pageHeight >= 4, pageRgba.count >= pageWidth * pageHeight * 4 else {
            return (pageRgba, pageWidth, pageHeight)
        }
        let x0 = max(0, min(pageWidth - 2, Int((question.normLeft * Double(pageWidth)).rounded())))
        let y0 = max(0, min(pageHeight - 2, Int((question.normTop * Double(pageHeight)).rounded())))
        let x1 = max(x0 + 2, min(pageWidth, Int((question.normRight * Double(pageWidth)).rounded())))
        let y1 = max(y0 + 2, min(pageHeight, Int((question.normBottom * Double(pageHeight)).rounded())))
        let cw = x1 - x0
        let ch = y1 - y0

        let src = [UInt8](pageRgba)
        var cropped = [UInt8](repeating: 255, count: cw * ch * 4)
        for y in 0..<ch {
            let sRow = ((y0 + y) * pageWidth + x0) * 4
            let dRow = (y * cw) * 4
            for b in 0..<(cw * 4) {
                cropped[dRow + b] = src[sRow + b]
            }
        }
        let rawData = Data(cropped)
        guard eraseHandwriting else { return (rawData, cw, ch) }

        let colorErased = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
            rgba: rawData,
            width: cw,
            height: ch,
            filter: .eraseBlueRedInk
        )
        let pencilCleaned = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
            rgba: colorErased,
            width: cw,
            height: ch,
            filter: .eraseHandwriting
        )
        return (pencilCleaned, cw, ch)
    }

    public static func filterMistakeBank(
        items: [MistakeBankItem],
        subject: MistakeSubject,
        query: String = ""
    ) -> [MistakeBankItem] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return items.filter { item in
            let subOk = (subject == .all) || (item.subject == subject)
            let qOk = q.isEmpty
                || item.stemText.lowercased().contains(q)
                || item.userNote.lowercased().contains(q)
                || item.questionLabel.lowercased().contains(q)
                || item.sourcePaperTitle.lowercased().contains(q)
            return subOk && qOk
        }
    }

    /// Deterministic A4 (`595.28 × 841.89 pt`) pagination planner for 1-click Re-Composed Practice Exam PDF.
    public static func planPracticeExamA4Pages(
        itemImageSizes: [(widthPx: Int, heightPx: Int)],
        config: MistakePracticePaperConfig
    ) -> [PlannedPracticeExamPage] {
        guard !itemImageSizes.isEmpty else { return [] }
        let pageW = 595.28
        let pageH = 841.89
        let marginX = 40.0
        let topMargin = 42.0
        let bottomLimit = pageH - 44.0
        let contentW = pageW - marginX * 2.0
        let firstPageHeaderHeight = config.showStudentInfoLine ? 74.0 : 50.0

        var pages: [PlannedPracticeExamPage] = []
        var curPlacements: [PlannedExamQuestionPlacement] = []
        var cursorY = topMargin + firstPageHeaderHeight

        for (idx, sz) in itemImageSizes.enumerated() {
            let safeW = Double(max(1, sz.widthPx))
            let safeH = Double(max(1, sz.heightPx))
            let scale = min(contentW / safeW, 240.0 / safeH)
            let drawW = min(contentW, safeW * scale)
            let drawH = max(28.0, min(240.0, safeH * scale))
            let labelH = 18.0
            let ansH = config.spacingPreset.blankHeightPt
            let blockTotalH = labelH + drawH + 8.0 + ansH + 14.0

            if !curPlacements.isEmpty && (cursorY + blockTotalH > bottomLimit) {
                pages.append(PlannedPracticeExamPage(
                    pageNumber: pages.count + 1,
                    isFirstQuestionPage: pages.isEmpty,
                    placements: curPlacements
                ))
                curPlacements = []
                cursorY = topMargin
            }

            let headerY = cursorY
            let imgY = headerY + labelH
            let ansY = imgY + drawH + 6.0
            curPlacements.append(PlannedExamQuestionPlacement(
                itemIndex: idx,
                displayNumber: idx + 1,
                headerYPt: headerY,
                imageXPt: marginX,
                imageYPt: imgY,
                imageWidthPt: drawW,
                imageHeightPt: drawH,
                answerBoxYPt: ansY,
                answerBoxHeightPt: ansH
            ))
            cursorY += blockTotalH
        }

        if !curPlacements.isEmpty {
            pages.append(PlannedPracticeExamPage(
                pageNumber: pages.count + 1,
                isFirstQuestionPage: pages.isEmpty,
                placements: curPlacements
            ))
        }
        return pages
    }
}

// MARK: - 2. Screen Moiré Suppression Filter & Dual-Shot Laminated ID Anti-Glare Fusion

public enum DocUltimateImageFilters {

    /// Suppresses display screen pixel-grid Moiré rainbow fringes and high-frequency aliasing while restoring crisp text edges.
    public static func suppressScreenMoireRgba(
        rgba: Data,
        width: Int,
        height: Int,
        strength: Double = 0.78
    ) -> Data {
        let total = width * height
        guard width >= 5, height >= 5, rgba.count >= total * 4 else { return rgba }
        let s = max(0.1, min(1.0, strength))
        let src = [UInt8](rgba)

        var yPlane = [Double](repeating: 0.0, count: total)
        var cbPlane = [Double](repeating: 0.0, count: total)
        var crPlane = [Double](repeating: 0.0, count: total)

        for i in 0..<total {
            let o = i * 4
            let r = Double(src[o])
            let g = Double(src[o + 1])
            let b = Double(src[o + 2])
            yPlane[i] = 0.299 * r + 0.587 * g + 0.114 * b
            cbPlane[i] = -0.168736 * r - 0.331264 * g + 0.5 * b
            crPlane[i] = 0.5 * r - 0.418688 * g - 0.081312 * b
        }

        // Pass 1: Two-stage separable low-pass filter on Cb/Cr to eliminate rainbow subpixel chroma Moiré
        let cbSmooth1 = separableBoxBlur(cbPlane, width: width, height: height, radius: 2)
        let crSmooth1 = separableBoxBlur(crPlane, width: width, height: height, radius: 2)
        let cbSmooth2 = separableBoxBlur(cbSmooth1, width: width, height: height, radius: 2)
        let crSmooth2 = separableBoxBlur(crSmooth1, width: width, height: height, radius: 2)

        // Pass 2: Directional periodic subpixel mesh notch damper on luminance Y
        var yFiltered = yPlane
        for y in 1..<(height - 1) {
            let row = y * width
            for x in 1..<(width - 1) {
                let idx = row + x
                let c = yPlane[idx]
                let l = yPlane[idx - 1]
                let r = yPlane[idx + 1]
                let u = yPlane[idx - width]
                let d = yPlane[idx + width]

                let hOsc = (c - l) * (c - r)
                let vOsc = (c - u) * (c - d)
                let crossAvg = (l + r + u + d) * 0.25
                if hOsc > 16.0 || vOsc > 16.0 {
                    // Periodic alternating screen pixel mesh peak/trough -> damp toward cross average
                    let mix = min(0.85, s * 0.85)
                    yFiltered[idx] = c * (1.0 - mix) + crossAvg * mix
                } else {
                    // Coherent macro text stroke -> mild contrast recovery
                    let macroDiff = c - crossAvg
                    if abs(macroDiff) > 12.0 {
                        yFiltered[idx] = max(0.0, min(255.0, c + macroDiff * 0.18 * s))
                    }
                }
            }
        }

        var out = src
        let chromaMix = min(0.95, 0.55 + s * 0.40)
        for i in 0..<total {
            let o = i * 4
            let yVal = yFiltered[i]
            let cbVal = cbPlane[i] * (1.0 - chromaMix) + cbSmooth2[i] * chromaMix
            let crVal = crPlane[i] * (1.0 - chromaMix) + crSmooth2[i] * chromaMix

            let rOut = yVal + 1.402 * crVal
            let gOut = yVal - 0.344136 * cbVal - 0.714136 * crVal
            let bOut = yVal + 1.772 * cbVal

            out[o] = clampByte(rOut)
            out[o + 1] = clampByte(gOut)
            out[o + 2] = clampByte(bOut)
        }
        return Data(out)
    }

    /// Aligns two angled/shifted photos of a laminated ID card or glossy certificate and replaces specular glare hotspots
    /// in each shot with diffuse, rich-detail pixels from the complementary shot.
    public static func fuseDualShotAntiGlareRgba(
        shotARgba: Data,
        widthA: Int,
        heightA: Int,
        shotBRgba: Data,
        widthB: Int,
        heightB: Int
    ) -> (rgba: Data, width: Int, height: Int, healedPixelCount: Int) {
        let total = widthA * heightA
        guard widthA >= 4, heightA >= 4,
              shotARgba.count >= total * 4,
              widthB >= 4, heightB >= 4,
              shotBRgba.count >= widthB * heightB * 4 else {
            return (shotARgba, widthA, heightA, 0)
        }

        let alignedBRgba: [UInt8]
        if widthA == widthB && heightA == heightB {
            alignedBRgba = [UInt8](shotBRgba)
        } else {
            alignedBRgba = [UInt8](resampleBilinearRgba(src: shotBRgba, srcW: widthB, srcH: heightB, dstW: widthA, dstH: heightA))
        }
        let arrA = [UInt8](shotARgba)

        // Coarse integer translation alignment (-5...5 px) ignoring bright glare pixels (> 220)
        let (bestDx, bestDy) = estimateAntiGlareTranslation(arrA: arrA, arrB: alignedBRgba, width: widthA, height: heightA)

        @inline(__always)
        func glareScore(r: Double, g: Double, b: Double) -> Double {
            let luma = 0.299 * r + 0.587 * g + 0.114 * b
            let maxC = max(r, max(g, b))
            let minC = min(r, min(g, b))
            let sat = maxC > 1.0 ? ((maxC - minC) / maxC) : 0.0
            let brightFactor = max(0.0, min(1.0, (luma - 196.0) / 52.0))
            return brightFactor * max(0.10, 1.0 - sat * 0.80)
        }

        var out = arrA
        var healedCount = 0

        for y in 0..<heightA {
            let by = max(0, min(heightA - 1, y + bestDy))
            for x in 0..<widthA {
                let bx = max(0, min(widthA - 1, x + bestDx))
                let offA = (y * widthA + x) * 4
                let offB = (by * widthA + bx) * 4

                let rA = Double(arrA[offA]), gA = Double(arrA[offA + 1]), bA = Double(arrA[offA + 2])
                let rB = Double(alignedBRgba[offB]), gB = Double(alignedBRgba[offB + 1]), bB = Double(alignedBRgba[offB + 2])

                let gScoreA = glareScore(r: rA, g: gA, b: bA)
                let gScoreB = glareScore(r: rB, g: gB, b: bB)

                if gScoreA > gScoreB + 0.12 {
                    // Shot A has specular glare here while Shot B has clean diffuse detail
                    let weightB = max(0.0, min(1.0, (gScoreA - gScoreB) * 1.45))
                    let inv = 1.0 - weightB
                    out[offA] = clampByte(rA * inv + rB * weightB)
                    out[offA + 1] = clampByte(gA * inv + gB * weightB)
                    out[offA + 2] = clampByte(bA * inv + bB * weightB)
                    out[offA + 3] = 255
                    if weightB >= 0.35 {
                        healedCount += 1
                    }
                } else if gScoreA > 0.35 && gScoreB > 0.35 {
                    // Both have partial glare: take darker diffuse minimum per channel
                    out[offA] = UInt8(min(arrA[offA], alignedBRgba[offB]))
                    out[offA + 1] = UInt8(min(arrA[offA + 1], alignedBRgba[offB + 1]))
                    out[offA + 2] = UInt8(min(arrA[offA + 2], alignedBRgba[offB + 2]))
                    out[offA + 3] = 255
                }
            }
        }
        return (Data(out), widthA, heightA, healedCount)
    }

    private static func estimateAntiGlareTranslation(
        arrA: [UInt8],
        arrB: [UInt8],
        width: Int,
        height: Int
    ) -> (Int, Int) {
        let maxShift = min(5, min(width, height) / 6)
        guard maxShift >= 1 else { return (0, 0) }
        let stepX = max(1, width / 32)
        let stepY = max(1, height / 32)

        var bestDx = 0
        var bestDy = 0
        var bestErr = Double.greatestFiniteMagnitude

        for dy in -maxShift...maxShift {
            for dx in -maxShift...maxShift {
                var sumDiff = 0.0
                var count = 0
                var y = maxShift
                while y < height - maxShift {
                    var x = maxShift
                    while x < width - maxShift {
                        let oA = (y * width + x) * 4
                        let oB = ((y + dy) * width + (x + dx)) * 4
                        let lA = Int(arrA[oA]) + Int(arrA[oA + 1]) + Int(arrA[oA + 2])
                        let lB = Int(arrB[oB]) + Int(arrB[oB + 1]) + Int(arrB[oB + 2])
                        // Ignore saturated glare highlights during registration
                        if lA < 640 && lB < 640 {
                            sumDiff += Double(abs(lA - lB))
                            count += 1
                        }
                        x += stepX
                    }
                    y += stepY
                }
                if count >= 8 {
                    let avg = sumDiff / Double(count) + Double(abs(dx) + abs(dy)) * 0.25
                    if avg < bestErr {
                        bestErr = avg
                        bestDx = dx
                        bestDy = dy
                    }
                }
            }
        }
        return (bestDx, bestDy)
    }

    private static func separableBoxBlur(_ plane: [Double], width: Int, height: Int, radius: Int) -> [Double] {
        let r = max(1, min(radius, min(width, height) / 2))
        var horiz = [Double](repeating: 0.0, count: width * height)
        for y in 0..<height {
            let row = y * width
            for x in 0..<width {
                let x0 = max(0, x - r)
                let x1 = min(width - 1, x + r)
                var sum = 0.0
                for k in x0...x1 { sum += plane[row + k] }
                horiz[row + x] = sum / Double(x1 - x0 + 1)
            }
        }
        var out = [Double](repeating: 0.0, count: width * height)
        for y in 0..<height {
            let y0 = max(0, y - r)
            let y1 = min(height - 1, y + r)
            let cnt = Double(y1 - y0 + 1)
            for x in 0..<width {
                var sum = 0.0
                for k in y0...y1 { sum += horiz[k * width + x] }
                out[y * width + x] = sum / cnt
            }
        }
        return out
    }

    private static func resampleBilinearRgba(src: Data, srcW: Int, srcH: Int, dstW: Int, dstH: Int) -> Data {
        let s = [UInt8](src)
        var out = [UInt8](repeating: 255, count: dstW * dstH * 4)
        for dy in 0..<dstH {
            let fy = (Double(dy) + 0.5) * Double(srcH) / Double(dstH) - 0.5
            let y0 = max(0, min(srcH - 1, Int(Foundation.floor(fy))))
            let y1 = max(0, min(srcH - 1, y0 + 1))
            let wy = max(0.0, min(1.0, fy - Double(y0)))
            for dx in 0..<dstW {
                let fx = (Double(dx) + 0.5) * Double(srcW) / Double(dstW) - 0.5
                let x0 = max(0, min(srcW - 1, Int(Foundation.floor(fx))))
                let x1 = max(0, min(srcW - 1, x0 + 1))
                let wx = max(0.0, min(1.0, fx - Double(x0)))

                let o00 = (y0 * srcW + x0) * 4
                let o10 = (y0 * srcW + x1) * 4
                let o01 = (y1 * srcW + x0) * 4
                let o11 = (y1 * srcW + x1) * 4
                let dOff = (dy * dstW + dx) * 4

                for c in 0..<4 {
                    let top = Double(s[o00 + c]) * (1.0 - wx) + Double(s[o10 + c]) * wx
                    let bot = Double(s[o01 + c]) * (1.0 - wx) + Double(s[o11 + c]) * wx
                    out[dOff + c] = clampByte(top * (1.0 - wy) + bot * wy)
                }
            }
        }
        return Data(out)
    }

    private static func clampByte(_ v: Double) -> UInt8 {
        UInt8(max(0, min(255, Int(v.rounded()))))
    }
}

// MARK: - 3. Multi-Page PDF Full-Document Translation & Bilingual Side-by-Side Layout Core

public enum PdfBilingualExportMode: String, CaseIterable, Codable, Sendable {
    case inPlaceOverlay = "in_place_overlay"
    case sideBySideBilingual = "side_by_side"

    public var label: String {
        switch self {
        case .inPlaceOverlay: return "原版式译文回填 PDF"
        case .sideBySideBilingual: return "左右双栏双语对照 PDF"
        }
    }
}

public struct PdfTranslatableBlock: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var pageIndex: Int
    public var normX: Double
    public var normY: Double
    public var normW: Double
    public var normH: Double
    public var fontSizePt: Double
    public var sourceText: String
    public var translatedText: String

    public init(
        id: String = UUID().uuidString,
        pageIndex: Int,
        normX: Double,
        normY: Double,
        normW: Double,
        normH: Double,
        fontSizePt: Double = 11.0,
        sourceText: String,
        translatedText: String = ""
    ) {
        self.id = id
        self.pageIndex = pageIndex
        self.normX = max(0.0, min(0.98, normX))
        self.normY = max(0.0, min(0.98, normY))
        self.normW = max(0.02, min(1.0 - self.normX, normW))
        self.normH = max(0.015, min(1.0 - self.normY, normH))
        self.fontSizePt = max(7.0, min(36.0, fontSizePt))
        self.sourceText = sourceText
        self.translatedText = translatedText
    }
}

public enum PdfFullTranslationPlanner {

    public static func buildBatchRanges(blocks: [PdfTranslatableBlock], maxCharsPerBatch: Int = 2600) -> [[Int]] {
        var batches: [[Int]] = []
        var current: [Int] = []
        var currentChars = 0
        let budget = max(400, maxCharsPerBatch)

        for (idx, blk) in blocks.enumerated() {
            let cost = blk.sourceText.count + 16
            if !current.isEmpty && (currentChars + cost > budget || current.count >= 24) {
                batches.append(current)
                current = []
                currentChars = 0
            }
            current.append(idx)
            currentChars += cost
        }
        if !current.isEmpty {
            batches.append(current)
        }
        return batches
    }

    public static func formatBatchPrompt(
        blocks: [PdfTranslatableBlock],
        batchIndices: [Int],
        targetLanguageLabel: String = "简体中文"
    ) -> String {
        var lines: [String] = [
            "请将以下各段文档内容忠实翻译为\(targetLanguageLabel)，严格保留每段开头的编号标记 [[#序号]]，不要合并或遗漏段落："
        ]
        for (localIdx, blkIdx) in batchIndices.enumerated() where blkIdx < blocks.count {
            let cleaned = blocks[blkIdx].sourceText.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespaces)
            lines.append("[[#\(localIdx)]] \(cleaned)")
        }
        return lines.joined(separator: "\n")
    }

    public static func parseBatchResponse(_ response: String, expectedCount: Int) -> [String] {
        guard expectedCount > 0 else { return [] }
        var byIndex: [Int: String] = [:]
        if let re = try? NSRegularExpression(pattern: #"\[\[#(\d+)\]\]\s*([\s\S]*?)(?=\[\[#\d+\]\]|$)"#) {
            let ns = response as NSString
            let matches = re.matches(in: response, range: NSRange(location: 0, length: ns.length))
            for m in matches where m.numberOfRanges >= 3 {
                if let idx = Int(ns.substring(with: m.range(at: 1))), idx >= 0, idx < expectedCount {
                    let body = ns.substring(with: m.range(at: 2)).trimmingCharacters(in: .whitespacesAndNewlines)
                    if !body.isEmpty {
                        byIndex[idx] = body
                    }
                }
            }
        }
        if byIndex.count == expectedCount {
            return (0..<expectedCount).map { byIndex[$0] ?? "" }
        }
        let fallbackLines = response
            .components(separatedBy: .newlines)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        var out: [String] = []
        for i in 0..<expectedCount {
            if let exact = byIndex[i], !exact.isEmpty {
                out.append(exact)
            } else if i < fallbackLines.count {
                let stripped = fallbackLines[i].replacingOccurrences(of: "[[\"#\(i)\"]]", with: "")
                    .replacingOccurrences(of: "[[#\(i)]]", with: "")
                    .trimmingCharacters(in: .whitespaces)
                out.append(stripped)
            } else {
                out.append("")
            }
        }
        return out
    }

    public static func computeSideBySideSpreadSizes(
        pageWidthPt: Double,
        pageHeightPt: Double,
        gutterPt: Double = 18.0
    ) -> (spreadWidthPt: Double, spreadHeightPt: Double, leftOriginX: Double, dividerX: Double, rightOriginX: Double) {
        let pw = max(72.0, pageWidthPt)
        let ph = max(72.0, pageHeightPt)
        let g = max(4.0, gutterPt)
        let totalW = pw * 2.0 + g
        return (totalW, ph, 0.0, pw + g * 0.5, pw + g)
    }
}

// MARK: - 4. Multi-Page Contract Straddle Seal (骑缝章) & PDF AcroForm Field Inspector

public struct StraddleSealPageSlice: Identifiable, Equatable, Sendable {
    public var id: String { "straddle_\(pageIndex)" }
    public let pageIndex: Int
    public let totalPages: Int
    public let normSliceStartX: Double
    public let normSliceEndX: Double
    public let normSliceWidth: Double
    public let stampXPt: Double
    public let stampYPt: Double
    public let stampWidthPt: Double
    public let stampHeightPt: Double

    public init(
        pageIndex: Int,
        totalPages: Int,
        normSliceStartX: Double,
        normSliceEndX: Double,
        normSliceWidth: Double,
        stampXPt: Double,
        stampYPt: Double,
        stampWidthPt: Double,
        stampHeightPt: Double
    ) {
        self.pageIndex = pageIndex
        self.totalPages = totalPages
        self.normSliceStartX = normSliceStartX
        self.normSliceEndX = normSliceEndX
        self.normSliceWidth = normSliceWidth
        self.stampXPt = stampXPt
        self.stampYPt = stampYPt
        self.stampWidthPt = stampWidthPt
        self.stampHeightPt = stampHeightPt
    }
}

public enum ContractStraddleSealCore {

    /// Computes `N` equal vertical seal slices stamped flush to the right margin (`x = pageW - stripW`) of all `N` pages.
    public static func computeStraddleSlices(
        pageSizesPt: [(width: Double, height: Double)],
        sealDiameterPt: Double = 119.05,
        verticalCenterRatio: Double = 0.50
    ) -> [StraddleSealPageSlice] {
        let n = pageSizesPt.count
        guard n >= 1 else { return [] }
        let safeDiameter = max(36.0, min(320.0, sealDiameterPt))
        let clampedYRatio = max(0.12, min(0.88, verticalCenterRatio))
        let stripNormW = 1.0 / Double(n)
        let stripWidthPt = safeDiameter / Double(n)

        return pageSizesPt.enumerated().map { idx, sz in
            let pw = max(72.0, sz.width)
            let ph = max(72.0, sz.height)
            let startNorm = Double(idx) * stripNormW
            let endNorm = (idx == n - 1) ? 1.0 : (Double(idx + 1) * stripNormW)
            let xPt = max(0.0, pw - stripWidthPt)
            let yPt = max(0.0, min(ph - safeDiameter, ph * clampedYRatio - safeDiameter * 0.5))
            return StraddleSealPageSlice(
                pageIndex: idx,
                totalPages: n,
                normSliceStartX: startNorm,
                normSliceEndX: endNorm,
                normSliceWidth: endNorm - startNorm,
                stampXPt: xPt,
                stampYPt: yPt,
                stampWidthPt: min(pw, stripWidthPt),
                stampHeightPt: min(ph, safeDiameter)
            )
        }
    }

    /// Slices a rendered red vector seal RGBA bitmap vertically into `pageCount` contiguous strips whose widths sum to `sealWidth`.
    public static func sliceSealRgbaVertically(
        sealRgba: Data,
        sealWidth: Int,
        sealHeight: Int,
        pageCount: Int
    ) -> [(rgba: Data, width: Int, height: Int)] {
        let n = max(1, min(sealWidth, pageCount))
        guard sealWidth >= 1, sealHeight >= 1, sealRgba.count >= sealWidth * sealHeight * 4 else {
            return []
        }
        let src = [UInt8](sealRgba)
        var strips: [(rgba: Data, width: Int, height: Int)] = []
        strips.reserveCapacity(n)

        for i in 0..<n {
            let x0 = (i * sealWidth) / n
            let x1 = max(x0 + 1, ((i + 1) * sealWidth) / n)
            let sw = min(sealWidth - x0, x1 - x0)
            var buf = [UInt8](repeating: 0, count: sw * sealHeight * 4)
            for y in 0..<sealHeight {
                let sOff = (y * sealWidth + x0) * 4
                let dOff = (y * sw) * 4
                for b in 0..<(sw * 4) {
                    buf[dOff + b] = src[sOff + b]
                }
            }
            strips.append((Data(buf), sw, sealHeight))
        }
        return strips
    }
}

public enum PdfAcroFormFieldKind: String, CaseIterable, Codable, Sendable {
    case text = "tx"
    case checkbox = "btn"
    case choice = "ch"

    public var label: String {
        switch self {
        case .text: return "文本域"
        case .checkbox: return "复选框"
        case .choice: return "下拉选项"
        }
    }
}

public struct PdfAcroFormFieldRecord: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var objectNumber: Int
    public var fieldName: String
    public var kind: PdfAcroFormFieldKind
    public var pageIndex: Int
    public var rectXPt: Double
    public var rectYPt: Double
    public var rectWidthPt: Double
    public var rectHeightPt: Double
    public var textValue: String
    public var isChecked: Bool
    public var options: [String]
    public var isReadOnly: Bool

    public init(
        id: String,
        objectNumber: Int = 0,
        fieldName: String,
        kind: PdfAcroFormFieldKind,
        pageIndex: Int,
        rectXPt: Double,
        rectYPt: Double,
        rectWidthPt: Double,
        rectHeightPt: Double,
        textValue: String = "",
        isChecked: Bool = false,
        options: [String] = [],
        isReadOnly: Bool = false
    ) {
        self.id = id
        self.objectNumber = objectNumber
        self.fieldName = fieldName
        self.kind = kind
        self.pageIndex = max(0, pageIndex)
        self.rectXPt = rectXPt
        self.rectYPt = rectYPt
        self.rectWidthPt = max(1.0, rectWidthPt)
        self.rectHeightPt = max(1.0, rectHeightPt)
        self.textValue = textValue
        self.isChecked = isChecked
        self.options = options
        self.isReadOnly = isReadOnly
    }
}

public enum PdfAcroFormCore {

    /// Pure-Swift PDF `/AcroForm` & `/Subtype /Widget` field inspector supporting literal `(...)` and UTF-16BE `<FEFF...>` strings.
    public static func inspectAcroFormFields(pdfData: Data) -> [PdfAcroFormFieldRecord] {
        guard !pdfData.isEmpty else { return [] }
        let raw = String(data: pdfData, encoding: .isoLatin1) ?? ""
        let objects = parsePdfIndirectObjects(raw)
        guard !objects.isEmpty else { return [] }

        // Map Page Object Number -> 0-based pageIndex
        let pageObjNums = resolveOrderedPageObjectNumbers(objects: objects)
        var pageIndexByObj: [Int: Int] = [:]
        for (pIdx, objNum) in pageObjNums.enumerated() {
            pageIndexByObj[objNum] = pIdx
        }

        // Also map widget object number -> pageIndex from each Page's `/Annots [...]`
        var widgetToPageIndex: [Int: Int] = [:]
        for (pIdx, pObj) in pageObjNums.enumerated() {
            if let body = objects[pObj]?.dictText,
               let annotsRefs = extractIndirectRefList(forKey: "/Annots", in: body, objects: objects) {
                for wObj in annotsRefs {
                    widgetToPageIndex[wObj] = pIdx
                }
            }
        }

        var fields: [PdfAcroFormFieldRecord] = []
        let sortedObjKeys = objects.keys.sorted()

        for objNum in sortedObjKeys {
            guard let dict = objects[objNum]?.dictText else { continue }
            let hasFT = dict.contains("/FT")
            let isWidget = dict.contains("/Widget")
            guard hasFT || (isWidget && dict.contains("/T")) else { continue }

            // Resolve inherited `/FT` and `/T` from `/Parent` if present
            var mergedFT = extractPdfNameValue(forKey: "/FT", in: dict)
            var mergedT = extractPdfStringOrHexValue(forKey: "/T", in: dict)
            var mergedV = extractPdfValueToken(forKey: "/V", in: dict)
            var mergedFf = extractPdfIntValue(forKey: "/Ff", in: dict) ?? 0

            if let parentRef = extractFirstIndirectRef(forKey: "/Parent", in: dict),
               let parentDict = objects[parentRef]?.dictText {
                if mergedFT == nil { mergedFT = extractPdfNameValue(forKey: "/FT", in: parentDict) }
                if let parentT = extractPdfStringOrHexValue(forKey: "/T", in: parentDict), !parentT.isEmpty {
                    mergedT = mergedT.map { "\(parentT).\($0)" } ?? parentT
                }
                if mergedV == nil { mergedV = extractPdfValueToken(forKey: "/V", in: parentDict) }
                if mergedFf == 0 { mergedFf = extractPdfIntValue(forKey: "/Ff", in: parentDict) ?? 0 }
            }

            guard let ft = mergedFT else { continue }
            // Skip non-leaf container field dictionaries that have `/Kids` and no `/Rect`
            if dict.contains("/Kids") && !dict.contains("/Rect") {
                continue
            }

            let kind: PdfAcroFormFieldKind
            switch ft {
            case "/Tx": kind = .text
            case "/Btn": kind = .checkbox
            case "/Ch": kind = .choice
            default: continue
            }

            let rect = extractPdfRect(in: dict) ?? (0.0, 0.0, 120.0, 22.0)
            var pageIdx = widgetToPageIndex[objNum] ?? 0
            if let pRef = extractFirstIndirectRef(forKey: "/P", in: dict),
               let mapped = pageIndexByObj[pRef] {
                pageIdx = mapped
            }

            let name = (mergedT?.trimmingCharacters(in: .whitespacesAndNewlines)).flatMap { $0.isEmpty ? nil : $0 }
                ?? "字段_\(fields.count + 1)"
            let rawVal = mergedV ?? ""
            let isChecked = (kind == .checkbox) && !["", "Off", "/Off", "false", "0"].contains(rawVal)
            let textVal = (kind == .checkbox) ? (isChecked ? "Yes" : "Off") : rawVal
            let isReadOnly = (mergedFf & 1) != 0
            let opts = extractPdfOptionsArray(in: dict)

            fields.append(PdfAcroFormFieldRecord(
                id: "acro_\(objNum)_\(fields.count)",
                objectNumber: objNum,
                fieldName: name,
                kind: kind,
                pageIndex: pageIdx,
                rectXPt: min(rect.0, rect.2),
                rectYPt: min(rect.1, rect.3),
                rectWidthPt: max(4.0, abs(rect.2 - rect.0)),
                rectHeightPt: max(4.0, abs(rect.3 - rect.1)),
                textValue: textVal,
                isChecked: isChecked,
                options: opts,
                isReadOnly: isReadOnly
            ))
        }
        return fields
    }

    /// Computes a FIPS 180-4 SHA-256 tamper-evident seal digest summary for signed/filled contracts.
    public static func computeTamperEvidentSealDigest(
        pdfData: Data,
        signerTitle: String,
        filledFieldCount: Int,
        dateText: String
    ) -> (sha256Hex: String, verificationFooter: String) {
        let digest = CloudOAuthPkceCodec.sha256Data(pdfData)
        let hex = digest.map { String(format: "%02x", $0) }.joined()
        let shortHex = String(hex.prefix(16)).uppercased()
        let cleanSigner = signerTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "瞬贴电子签章" : signerTitle
        let footer = "防篡改校验摘要：SHA256-\(shortHex) · 签章主体：\(cleanSigner) · 表单项：\(filledFieldCount) · 时间：\(dateText)"
        return (hex, footer)
    }

    // MARK: Shared Pure-Swift PDF Object Helpers

    fileprivate struct PdfRawObject {
        let objectNumber: Int
        let dictText: String
        let streamBytes: Data?
    }

    fileprivate static func parsePdfIndirectObjects(_ raw: String) -> [Int: PdfRawObject] {
        guard let re = try? NSRegularExpression(pattern: #"(\d+)\s+\d+\s+obj\b"#) else { return [:] }
        let ns = raw as NSString
        let matches = re.matches(in: raw, range: NSRange(location: 0, length: ns.length))
        var out: [Int: PdfRawObject] = [:]

        for (idx, m) in matches.enumerated() where m.numberOfRanges >= 2 {
            guard let objNum = Int(ns.substring(with: m.range(at: 1))) else { continue }
            let bodyStart = m.range.location + m.range.length
            let searchLimit = (idx + 1 < matches.count) ? matches[idx + 1].range.location : ns.length
            let maxSpan = min(searchLimit - bodyStart, 512 * 1024)
            guard maxSpan > 0 else { continue }
            let sliceRange = NSRange(location: bodyStart, length: maxSpan)
            let endObjRange = ns.range(of: "endobj", options: [], range: sliceRange)
            let effectiveLen = endObjRange.location != NSNotFound ? (endObjRange.location - bodyStart) : maxSpan
            guard effectiveLen > 0 else { continue }
            let objContent = ns.substring(with: NSRange(location: bodyStart, length: effectiveLen))

            var dictPart = objContent
            var streamData: Data? = nil
            if let streamRange = objContent.range(of: "stream") {
                dictPart = String(objContent[..<streamRange.lowerBound])
                var afterStream = objContent[streamRange.upperBound...]
                if afterStream.hasPrefix("\r\n") { afterStream = afterStream.dropFirst(2) }
                else if afterStream.hasPrefix("\n") || afterStream.hasPrefix("\r") { afterStream = afterStream.dropFirst() }
                if let endStream = afterStream.range(of: "endstream") {
                    var payloadSlice = afterStream[..<endStream.lowerBound]
                    if payloadSlice.hasSuffix("\r\n") { payloadSlice = payloadSlice.dropLast(2) }
                    else if payloadSlice.hasSuffix("\n") || payloadSlice.hasSuffix("\r") { payloadSlice = payloadSlice.dropLast() }
                    var bytes = [UInt8]()
                    bytes.reserveCapacity(payloadSlice.unicodeScalars.count)
                    for sc in payloadSlice.unicodeScalars {
                        bytes.append(UInt8(sc.value & 0xFF))
                    }
                    streamData = Data(bytes)
                }
            }
            out[objNum] = PdfRawObject(objectNumber: objNum, dictText: dictPart, streamBytes: streamData)
        }
        return out
    }

    fileprivate static func resolveOrderedPageObjectNumbers(objects: [Int: PdfRawObject]) -> [Int] {
        let sortedObjs = objects.keys.sorted().compactMap { objects[$0] }
        // Walk `/Type /Pages` `/Kids [...]` tree if present to preserve exact document page order
        if let rootPagesObj = sortedObjs.first(where: {
            extractPdfNameValue(forKey: "/Type", in: $0.dictText) == "/Pages"
                && extractFirstIndirectRef(forKey: "/Parent", in: $0.dictText) == nil
        }) ?? sortedObjs.first(where: {
            extractPdfNameValue(forKey: "/Type", in: $0.dictText) == "/Pages"
        }) {
            var ordered: [Int] = []
            var visited = Set<Int>()
            func visit(_ num: Int) {
                guard visited.insert(num).inserted, let obj = objects[num] else { return }
                if let kids = extractIndirectRefList(forKey: "/Kids", in: obj.dictText, objects: objects), !kids.isEmpty {
                    for k in kids { visit(k) }
                } else if extractPdfNameValue(forKey: "/Type", in: obj.dictText) != "/Pages" {
                    ordered.append(num)
                }
            }
            visit(rootPagesObj.objectNumber)
            if !ordered.isEmpty { return ordered }
        }
        return sortedObjs.compactMap { obj in
            extractPdfNameValue(forKey: "/Type", in: obj.dictText) == "/Page" ? obj.objectNumber : nil
        }
    }

    fileprivate static func findPdfKeyTails(forKey key: String, in dict: String) -> [String] {
        guard !key.isEmpty else { return [] }
        var tails: [String] = []
        var searchStart = dict.startIndex
        while searchStart < dict.endIndex,
              let r = dict.range(of: key, range: searchStart..<dict.endIndex) {
            let prevOk: Bool = {
                guard r.lowerBound > dict.startIndex else { return true }
                let prev = dict[dict.index(before: r.lowerBound)]
                return prev.isWhitespace || "[]<>(){}".contains(prev)
            }()
            let nextOk: Bool = {
                guard r.upperBound < dict.endIndex else { return true }
                let next = dict[r.upperBound]
                return next.isWhitespace || "[]<>()/{}%".contains(next)
            }()
            if prevOk && nextOk {
                let tail = String(dict[r.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                tails.append(tail)
            }
            searchStart = r.upperBound
        }
        return tails
    }

    fileprivate static func extractIndirectRefList(
        forKey key: String,
        in dict: String,
        objects: [Int: PdfRawObject]
    ) -> [Int]? {
        guard let re = try? NSRegularExpression(pattern: #"(\d+)\s+\d+\s+R\b"#) else { return nil }
        for tail in findPdfKeyTails(forKey: key, in: dict) {
            let arrayBody: String
            if tail.hasPrefix("["), let close = tail.firstIndex(of: "]") {
                arrayBody = String(tail[tail.index(after: tail.startIndex)..<close])
            } else if let indirectObj = parseLeadingIndirectRef(tail),
                      let resolved = objects[indirectObj]?.dictText,
                      let open = resolved.firstIndex(of: "["),
                      let close = resolved.lastIndex(of: "]"),
                      open < close {
                arrayBody = String(resolved[resolved.index(after: open)..<close])
            } else {
                continue
            }
            let ns = arrayBody as NSString
            return re.matches(in: arrayBody, range: NSRange(location: 0, length: ns.length)).compactMap { m in
                Int(ns.substring(with: m.range(at: 1)))
            }
        }
        return nil
    }

    fileprivate static func extractFirstIndirectRef(forKey key: String, in dict: String) -> Int? {
        for tail in findPdfKeyTails(forKey: key, in: dict) {
            if let num = parseLeadingIndirectRef(tail) {
                return num
            }
        }
        return nil
    }

    private static func parseLeadingIndirectRef(_ s: String) -> Int? {
        guard let re = try? NSRegularExpression(pattern: #"^(\d+)\s+\d+\s+R\b"#) else { return nil }
        let ns = s as NSString
        guard let m = re.firstMatch(in: s, range: NSRange(location: 0, length: min(32, ns.length))) else { return nil }
        return Int(ns.substring(with: m.range(at: 1)))
    }

    fileprivate static func extractPdfNameValue(forKey key: String, in dict: String) -> String? {
        for tail in findPdfKeyTails(forKey: key, in: dict) {
            guard tail.hasPrefix("/") else { continue }
            var end = tail.index(after: tail.startIndex)
            while end < tail.endIndex && !tail[end].isWhitespace && !"[]<>()/".contains(tail[end]) {
                end = tail.index(after: end)
            }
            if end > tail.index(after: tail.startIndex) {
                return String(tail[..<end])
            }
        }
        return nil
    }

    fileprivate static func extractPdfIntValue(forKey key: String, in dict: String) -> Int? {
        for tail in findPdfKeyTails(forKey: key, in: dict) {
            let numStr = tail.prefix { $0.isNumber || $0 == "-" }
            if let v = Int(numStr) {
                return v
            }
        }
        return nil
    }

    fileprivate static func extractPdfStringOrHexValue(forKey key: String, in dict: String) -> String? {
        for tail in findPdfKeyTails(forKey: key, in: dict) {
            if tail.hasPrefix("("), let decoded = decodePdfLiteralString(tail) {
                return decoded
            }
            if tail.hasPrefix("<") && !tail.hasPrefix("<<"), let decoded = decodePdfHexString(tail) {
                return decoded
            }
        }
        return nil
    }

    private static func extractPdfValueToken(forKey key: String, in dict: String) -> String? {
        if let str = extractPdfStringOrHexValue(forKey: key, in: dict) { return str }
        if let name = extractPdfNameValue(forKey: key, in: dict) {
            return String(name.dropFirst())
        }
        return nil
    }

    fileprivate static func extractPdfRect(in dict: String, key: String = "/Rect") -> (Double, Double, Double, Double)? {
        for tail in findPdfKeyTails(forKey: key, in: dict) {
            guard tail.hasPrefix("["), let close = tail.firstIndex(of: "]") else { continue }
            let inner = String(tail[tail.index(after: tail.startIndex)..<close])
            let nums = inner.split(whereSeparator: { $0.isWhitespace }).compactMap { Double($0) }
            if nums.count >= 4 {
                return (nums[0], nums[1], nums[2], nums[3])
            }
        }
        return nil
    }

    private static func extractPdfOptionsArray(in dict: String) -> [String] {
        for tail in findPdfKeyTails(forKey: "/Opt", in: dict) {
            guard tail.hasPrefix("["), let close = tail.firstIndex(of: "]") else { continue }
            let inner = String(tail[tail.index(after: tail.startIndex)..<close])
            var opts: [String] = []
            var cursor = inner.startIndex
            while cursor < inner.endIndex {
                let ch = inner[cursor]
                if ch == "(" {
                    let sub = String(inner[cursor...])
                    if let s = decodePdfLiteralString(sub), !s.isEmpty { opts.append(s) }
                    if let nextClose = inner[cursor...].firstIndex(of: ")") {
                        cursor = inner.index(after: nextClose)
                        continue
                    }
                } else if ch == "<" {
                    let sub = String(inner[cursor...])
                    if let s = decodePdfHexString(sub), !s.isEmpty { opts.append(s) }
                    if let nextClose = inner[cursor...].firstIndex(of: ">") {
                        cursor = inner.index(after: nextClose)
                        continue
                    }
                }
                cursor = inner.index(after: cursor)
            }
            return opts
        }
        return []
    }

    fileprivate static func decodePdfLiteralString(_ sliceStartingWithParen: String) -> String? {
        let chars = Array(sliceStartingWithParen)
        guard chars.first == "(" else { return nil }
        var bytes: [UInt8] = []
        var depth = 0
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if c == "(" {
                if depth > 0 { bytes.append(0x28) }
                depth += 1
                i += 1
            } else if c == ")" {
                depth -= 1
                if depth <= 0 { break }
                bytes.append(0x29)
                i += 1
            } else if c == "\\" && i + 1 < chars.count {
                let nxt = chars[i + 1]
                switch nxt {
                case "n": bytes.append(0x0A); i += 2
                case "r": bytes.append(0x0D); i += 2
                case "t": bytes.append(0x09); i += 2
                case "(": bytes.append(0x28); i += 2
                case ")": bytes.append(0x29); i += 2
                case "\\": bytes.append(0x5C); i += 2
                case "0"..."7":
                    var oct = ""
                    var k = i + 1
                    while k < chars.count && k < i + 4 && chars[k] >= "0" && chars[k] <= "7" {
                        oct.append(chars[k])
                        k += 1
                    }
                    if let v = UInt8(oct, radix: 8) { bytes.append(v) }
                    i = k
                default:
                    if let sc = nxt.unicodeScalars.first { bytes.append(UInt8(sc.value & 0xFF)) }
                    i += 2
                }
            } else {
                if let sc = c.unicodeScalars.first { bytes.append(UInt8(sc.value & 0xFF)) }
                i += 1
            }
        }
        return decodePdfByteBuffer(bytes)
    }

    fileprivate static func decodePdfHexString(_ sliceStartingWithAngle: String) -> String? {
        guard sliceStartingWithAngle.hasPrefix("<"),
              let close = sliceStartingWithAngle.firstIndex(of: ">") else { return nil }
        let hexRaw = sliceStartingWithAngle[sliceStartingWithAngle.index(after: sliceStartingWithAngle.startIndex)..<close]
            .filter { !$0.isWhitespace }
        let padded = (hexRaw.count % 2 == 1) ? (hexRaw + "0") : hexRaw
        let arr = Array(padded)
        var bytes: [UInt8] = []
        bytes.reserveCapacity(arr.count / 2)
        var i = 0
        while i + 1 < arr.count {
            if let b = UInt8(String([arr[i], arr[i + 1]]), radix: 16) {
                bytes.append(b)
            }
            i += 2
        }
        return decodePdfByteBuffer(bytes)
    }

    fileprivate static func decodePdfByteBuffer(_ bytes: [UInt8]) -> String {
        if bytes.count >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
            var units: [UInt16] = []
            var k = 2
            while k + 1 < bytes.count {
                units.append((UInt16(bytes[k]) << 8) | UInt16(bytes[k + 1]))
                k += 2
            }
            return String(decoding: units, as: UTF16.self)
        }
        if let utf8 = String(bytes: bytes, encoding: .utf8) {
            return utf8
        }
        return String(bytes: bytes, encoding: .isoLatin1) ?? ""
    }
    fileprivate static func latin1String(from data: Data) -> String {
        String(data: data, encoding: .isoLatin1) ?? ""
    }
}

// MARK: - 5. Page-Turn Stillness Auto-Shutter State Machine & TTS Proofreading Sentence Splitter

public enum PageTurnShutterPhase: String, Codable, Equatable, Sendable {
    case waitingInitialStillness = "waiting_initial"
    case holdingCapturedPage = "holding_captured"
    case pageTurningMotion = "page_turning"
    case stabilizingFocus = "stabilizing_focus"
    case shutterTriggered = "shutter_triggered"

    public var statusLabel: String {
        switch self {
        case .waitingInitialStillness: return "请对准书页保持静止…"
        case .holdingCapturedPage: return "本页已拍 · 请翻到下一页"
        case .pageTurningMotion: return "检测到翻页动作…"
        case .stabilizingFocus: return "书页已静止 · 正在锁定对焦…"
        case .shutterTriggered: return "清晰度达标 · 已自动连拍"
        }
    }
}

public struct PageTurnAutoShutterConfig: Codable, Equatable, Sendable {
    public var motionSpikeThreshold: Double
    public var stillnessThreshold: Double
    public var requiredStillDurationMs: Int64
    public var minLaplacianSharpness: Double
    public var postCaptureCooldownMs: Int64

    public init(
        motionSpikeThreshold: Double = 14.5,
        stillnessThreshold: Double = 4.2,
        requiredStillDurationMs: Int64 = 600,
        minLaplacianSharpness: Double = 11.0,
        postCaptureCooldownMs: Int64 = 750
    ) {
        self.motionSpikeThreshold = motionSpikeThreshold
        self.stillnessThreshold = stillnessThreshold
        self.requiredStillDurationMs = max(150, requiredStillDurationMs)
        self.minLaplacianSharpness = max(1.0, minLaplacianSharpness)
        self.postCaptureCooldownMs = max(100, postCaptureCooldownMs)
    }
}

public struct PageTurnAutoShutterState: Equatable, Sendable {
    public var prevLumaGrid: [UInt8]
    public var gridWidth: Int
    public var gridHeight: Int
    public var phase: PageTurnShutterPhase
    public var hasTurnedSinceLastCapture: Bool
    public var stillnessStartedAtMs: Int64?
    public var lastCaptureAtMs: Int64
    public var capturedPageCount: Int

    public init(
        prevLumaGrid: [UInt8] = [],
        gridWidth: Int = 0,
        gridHeight: Int = 0,
        phase: PageTurnShutterPhase = .waitingInitialStillness,
        hasTurnedSinceLastCapture: Bool = true,
        stillnessStartedAtMs: Int64? = nil,
        lastCaptureAtMs: Int64 = -10_000,
        capturedPageCount: Int = 0
    ) {
        self.prevLumaGrid = prevLumaGrid
        self.gridWidth = gridWidth
        self.gridHeight = gridHeight
        self.phase = phase
        self.hasTurnedSinceLastCapture = hasTurnedSinceLastCapture
        self.stillnessStartedAtMs = stillnessStartedAtMs
        self.lastCaptureAtMs = lastCaptureAtMs
        self.capturedPageCount = capturedPageCount
    }
}

public struct PageTurnAutoShutterEvaluation: Equatable, Sendable {
    public let phase: PageTurnShutterPhase
    public let motionScore: Double
    public let sharpnessScore: Double
    public let stillnessElapsedMs: Int64
    public let progress01: Double
    public let shouldFireShutter: Bool

    public init(
        phase: PageTurnShutterPhase,
        motionScore: Double,
        sharpnessScore: Double,
        stillnessElapsedMs: Int64,
        progress01: Double,
        shouldFireShutter: Bool
    ) {
        self.phase = phase
        self.motionScore = motionScore
        self.sharpnessScore = sharpnessScore
        self.stillnessElapsedMs = stillnessElapsedMs
        self.progress01 = progress01
        self.shouldFireShutter = shouldFireShutter
    }
}

public enum PageTurnAutoShutterEngine {

    /// Evaluates page-turn motion spike -> `>= 600ms` stillness + 2D Laplacian focus sharpness threshold for hands-free book scanning.
    public static func evaluateFrame(
        currRgba: Data,
        width: Int,
        height: Int,
        timestampMs: Int64,
        state: PageTurnAutoShutterState,
        config: PageTurnAutoShutterConfig = PageTurnAutoShutterConfig()
    ) -> (nextState: PageTurnAutoShutterState, evaluation: PageTurnAutoShutterEvaluation) {
        guard width >= 4, height >= 4, currRgba.count >= width * height * 4 else {
            let eval = PageTurnAutoShutterEvaluation(
                phase: state.phase,
                motionScore: 0.0,
                sharpnessScore: 0.0,
                stillnessElapsedMs: 0,
                progress01: 0.0,
                shouldFireShutter: false
            )
            return (state, eval)
        }

        let gw = min(64, width)
        let gh = min(64, height)
        let currGrid = downsampleLumaGrid(rgba: currRgba, width: width, height: height, gw: gw, gh: gh)
        let sharpness = computeLaplacianSharpness(luma: currGrid, gw: gw, gh: gh)

        var next = state
        next.prevLumaGrid = currGrid
        next.gridWidth = gw
        next.gridHeight = gh

        // First frame initialization
        guard state.prevLumaGrid.count == gw * gh else {
            next.stillnessStartedAtMs = timestampMs
            next.phase = state.hasTurnedSinceLastCapture ? .stabilizingFocus : .holdingCapturedPage
            let eval = PageTurnAutoShutterEvaluation(
                phase: next.phase,
                motionScore: 0.0,
                sharpnessScore: sharpness,
                stillnessElapsedMs: 0,
                progress01: 0.0,
                shouldFireShutter: false
            )
            return (next, eval)
        }

        // Mean absolute luma difference (0..255)
        var diffSum = 0
        for i in 0..<(gw * gh) {
            diffSum += abs(Int(currGrid[i]) - Int(state.prevLumaGrid[i]))
        }
        let motionScore = Double(diffSum) / Double(max(1, gw * gh))

        if motionScore >= config.motionSpikeThreshold {
            next.hasTurnedSinceLastCapture = true
            next.stillnessStartedAtMs = nil
            next.phase = .pageTurningMotion
            let eval = PageTurnAutoShutterEvaluation(
                phase: .pageTurningMotion,
                motionScore: motionScore,
                sharpnessScore: sharpness,
                stillnessElapsedMs: 0,
                progress01: 0.0,
                shouldFireShutter: false
            )
            return (next, eval)
        }

        if !next.hasTurnedSinceLastCapture {
            next.phase = .holdingCapturedPage
            next.stillnessStartedAtMs = nil
            let eval = PageTurnAutoShutterEvaluation(
                phase: .holdingCapturedPage,
                motionScore: motionScore,
                sharpnessScore: sharpness,
                stillnessElapsedMs: 0,
                progress01: 0.0,
                shouldFireShutter: false
            )
            return (next, eval)
        }

        if motionScore > config.stillnessThreshold {
            next.stillnessStartedAtMs = nil
            next.phase = .stabilizingFocus
            let eval = PageTurnAutoShutterEvaluation(
                phase: .stabilizingFocus,
                motionScore: motionScore,
                sharpnessScore: sharpness,
                stillnessElapsedMs: 0,
                progress01: 0.0,
                shouldFireShutter: false
            )
            return (next, eval)
        }

        let startMs = next.stillnessStartedAtMs ?? timestampMs
        next.stillnessStartedAtMs = startMs
        let elapsed = max(0, timestampMs - startMs)
        let progress = min(1.0, Double(elapsed) / Double(max(1, config.requiredStillDurationMs)))
        let cooldownReady = (timestampMs - next.lastCaptureAtMs) >= config.postCaptureCooldownMs
        let sharpEnough = sharpness >= config.minLaplacianSharpness

        if elapsed >= config.requiredStillDurationMs && sharpEnough && cooldownReady {
            next.phase = .shutterTriggered
            next.hasTurnedSinceLastCapture = false
            next.stillnessStartedAtMs = nil
            next.lastCaptureAtMs = timestampMs
            next.capturedPageCount += 1
            let eval = PageTurnAutoShutterEvaluation(
                phase: .shutterTriggered,
                motionScore: motionScore,
                sharpnessScore: sharpness,
                stillnessElapsedMs: elapsed,
                progress01: 1.0,
                shouldFireShutter: true
            )
            return (next, eval)
        }

        next.phase = .stabilizingFocus
        let eval = PageTurnAutoShutterEvaluation(
            phase: .stabilizingFocus,
            motionScore: motionScore,
            sharpnessScore: sharpness,
            stillnessElapsedMs: elapsed,
            progress01: progress,
            shouldFireShutter: false
        )
        return (next, eval)
    }

    private static func downsampleLumaGrid(rgba: Data, width: Int, height: Int, gw: Int, gh: Int) -> [UInt8] {
        var grid = [UInt8](repeating: 0, count: gw * gh)
        rgba.withUnsafeBytes { ptr in
            guard let base = ptr.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for gy in 0..<gh {
                let sy = min(height - 1, (gy * height) / gh)
                for gx in 0..<gw {
                    let sx = min(width - 1, (gx * width) / gw)
                    let off = (sy * width + sx) * 4
                    let l = (Int(base[off]) * 77 + Int(base[off + 1]) * 150 + Int(base[off + 2]) * 29) >> 8
                    grid[gy * gw + gx] = UInt8(min(255, max(0, l)))
                }
            }
        }
        return grid
    }

    public static func computeLaplacianSharpness(luma: [UInt8], gw: Int, gh: Int) -> Double {
        guard gw >= 3, gh >= 3, luma.count >= gw * gh else { return 0.0 }
        var energySum = 0.0
        var count = 0
        for y in 1..<(gh - 1) {
            let row = y * gw
            for x in 1..<(gw - 1) {
                let c = Int(luma[row + x]) * 4
                let lap = abs(
                    c - Int(luma[row + x - 1])
                      - Int(luma[row + x + 1])
                      - Int(luma[row - gw + x])
                      - Int(luma[row + gw + x])
                )
                energySum += Double(lap)
                count += 1
            }
        }
        return count > 0 ? (energySum / Double(count)) : 0.0
    }
}

public struct TtsSentenceSegment: Identifiable, Equatable, Sendable {
    public var id: String { "tts_\(index)" }
    public let index: Int
    public let text: String
    public let utf16Location: Int
    public let utf16Length: Int

    public init(index: Int, text: String, utf16Location: Int, utf16Length: Int) {
        self.index = index
        self.text = text
        self.utf16Location = utf16Location
        self.utf16Length = utf16Length
    }
}

public enum TtsProofreadingSplitter {
    private static let terminators: Set<Character> = ["。", "！", "？", "；", "!", "?", ";", "\n"]

    public static func splitSentences(_ rawText: String) -> [TtsSentenceSegment] {
        guard !rawText.isEmpty else { return [] }
        var segments: [TtsSentenceSegment] = []
        var curStartIdx = rawText.startIndex
        var idx = rawText.startIndex

        func flushRange(_ start: String.Index, _ end: String.Index) {
            let sub = rawText[start..<end]
            let trimmed = sub.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return }
            let nsRange = NSRange(start..<end, in: rawText)
            segments.append(TtsSentenceSegment(
                index: segments.count,
                text: trimmed,
                utf16Location: nsRange.location,
                utf16Length: nsRange.length
            ))
        }

        while idx < rawText.endIndex {
            let ch = rawText[idx]
            let nextIdx = rawText.index(after: idx)
            let isAsciiPeriodEnd = (ch == ".") && (nextIdx == rawText.endIndex || rawText[nextIdx].isWhitespace)
            if terminators.contains(ch) || isAsciiPeriodEnd {
                flushRange(curStartIdx, nextIdx)
                curStartIdx = nextIdx
            }
            idx = nextIdx
        }
        if curStartIdx < rawText.endIndex {
            flushRange(curStartIdx, rawText.endIndex)
        }
        return segments
    }
}

// MARK: - 6. Native Electronic Vector PDF Styled Stream Parser -> .docx / .xlsx / .pptx

public struct NativePdfStyledTextRun: Identifiable, Equatable, Sendable {
    public let id: String
    public var text: String
    public var xPt: Double
    public var yTopPt: Double
    public var widthPt: Double
    public var fontSizePt: Double
    public var bold: Bool
    public var italic: Bool
    public var colorHex: String
    public var hyperlinkUrl: String?

    public init(
        id: String = UUID().uuidString,
        text: String,
        xPt: Double,
        yTopPt: Double,
        widthPt: Double,
        fontSizePt: Double,
        bold: Bool = false,
        italic: Bool = false,
        colorHex: String = "0F172A",
        hyperlinkUrl: String? = nil
    ) {
        self.id = id
        self.text = text
        self.xPt = xPt
        self.yTopPt = yTopPt
        self.widthPt = max(1.0, widthPt)
        self.fontSizePt = max(6.0, min(96.0, fontSizePt))
        self.bold = bold
        self.italic = italic
        self.colorHex = colorHex.replacingOccurrences(of: "#", with: "").uppercased()
        self.hyperlinkUrl = hyperlinkUrl
    }
}

public struct NativePdfHyperlinkBox: Equatable, Sendable {
    public let xPt: Double
    public let yTopPt: Double
    public let widthPt: Double
    public let heightPt: Double
    public let url: String

    public init(xPt: Double, yTopPt: Double, widthPt: Double, heightPt: Double, url: String) {
        self.xPt = xPt
        self.yTopPt = yTopPt
        self.widthPt = widthPt
        self.heightPt = heightPt
        self.url = url
    }
}

public struct NativePdfStyledPage: Equatable, Sendable {
    public let pageIndex: Int
    public let widthPt: Double
    public let heightPt: Double
    public var runs: [NativePdfStyledTextRun]
    public var vectorTables: [RecognizedTable]
    public var hyperlinks: [NativePdfHyperlinkBox]
    public var hasNativeGlyphStream: Bool

    public init(
        pageIndex: Int,
        widthPt: Double = 595.28,
        heightPt: Double = 841.89,
        runs: [NativePdfStyledTextRun] = [],
        vectorTables: [RecognizedTable] = [],
        hyperlinks: [NativePdfHyperlinkBox] = [],
        hasNativeGlyphStream: Bool = false
    ) {
        self.pageIndex = pageIndex
        self.widthPt = max(72.0, widthPt)
        self.heightPt = max(72.0, heightPt)
        self.runs = runs
        self.vectorTables = vectorTables
        self.hyperlinks = hyperlinks
        self.hasNativeGlyphStream = hasNativeGlyphStream
    }
}

public enum NativePdfStreamExtractor {

    /// Parses native PDF page content streams (`BT..ET`, `Tf`, `Tm`/`Td`/`TD`, `rg`/`k` colors, `re`/`m`/`l`/`S` vector table lines,
    /// and `/Annots` `/URI` hyperlinks) directly without rasterizing!
    public static func extractStyledPages(pdfData: Data) -> [NativePdfStyledPage] {
        guard !pdfData.isEmpty else { return [] }
        let raw = String(data: pdfData, encoding: .isoLatin1) ?? ""
        let objects = PdfAcroFormCore.parsePdfIndirectObjects(raw)
        guard !objects.isEmpty else { return [] }

        let pageObjNums = PdfAcroFormCore.resolveOrderedPageObjectNumbers(objects: objects)
        var pages: [NativePdfStyledPage] = []
        pages.reserveCapacity(pageObjNums.count)

        for (pIdx, pObjNum) in pageObjNums.enumerated() {
            guard let pageObj = objects[pObjNum] else { continue }
            let media = PdfAcroFormCore.extractPdfRect(in: pageObj.dictText, key: "/MediaBox") ?? (0.0, 0.0, 595.28, 841.89)
            let pageW = max(72.0, abs(media.2 - media.0))
            let pageH = max(72.0, abs(media.3 - media.1))

            // 1. Extract font styles (/Bold, /Italic) mapped by `/F1`, `/F2`, ...
            let fontMeta = extractPageFontTraits(pageDict: pageObj.dictText, objects: objects)

            // 2. Extract `/Annots` `/Subtype /Link` `/URI` clickable hyperlinks
            let links = extractPageHyperlinks(pageDict: pageObj.dictText, pageHeightPt: pageH, objects: objects)

            // 3. Collect & decompress `/Contents` stream(s)
            let streamString = collectPageContentStreamText(pageDict: pageObj.dictText, objects: objects)
            let parsed = parsePageOperators(
                content: streamString,
                pageWidthPt: pageW,
                pageHeightPt: pageH,
                fontTraits: fontMeta,
                hyperlinks: links
            )

            let tables = reconstructTablesFromVectorGrid(
                hSegments: parsed.horizontalRules,
                vSegments: parsed.verticalRules,
                runs: parsed.runs
            )

            pages.append(NativePdfStyledPage(
                pageIndex: pIdx,
                widthPt: pageW,
                heightPt: pageH,
                runs: parsed.runs,
                vectorTables: tables,
                hyperlinks: links,
                hasNativeGlyphStream: !parsed.runs.isEmpty
            ))
        }
        return pages
    }

    private struct FontTrait {
        let bold: Bool
        let italic: Bool
        let toUnicode: [UInt16: String]
    }

    private static func extractPageFontTraits(
        pageDict: String,
        objects: [Int: PdfAcroFormCore.PdfRawObject]
    ) -> [String: FontTrait] {
        var result: [String: FontTrait] = [:]
        var resourceText = pageDict
        if let resRef = PdfAcroFormCore.extractFirstIndirectRef(forKey: "/Resources", in: pageDict),
           let resObj = objects[resRef] {
            resourceText += "\n" + resObj.dictText
        }
        if let fontDictRef = PdfAcroFormCore.extractFirstIndirectRef(forKey: "/Font", in: resourceText),
           let fDictObj = objects[fontDictRef] {
            resourceText += "\n" + fDictObj.dictText
        }

        guard let re = try? NSRegularExpression(pattern: #"(/F[A-Za-z0-9_.-]*|/[A-Za-z0-9_]+)\s+(\d+)\s+\d+\s+R\b"#) else {
            return result
        }
        let ns = resourceText as NSString
        for m in re.matches(in: resourceText, range: NSRange(location: 0, length: ns.length)) where m.numberOfRanges >= 3 {
            let fontKey = ns.substring(with: m.range(at: 1))
            guard let refNum = Int(ns.substring(with: m.range(at: 2))),
                  let fontObj = objects[refNum] else { continue }
            let baseFont = (PdfAcroFormCore.extractPdfNameValue(forKey: "/BaseFont", in: fontObj.dictText) ?? fontObj.dictText).lowercased()
            let bold = baseFont.contains("bold") || baseFont.contains("heavy") || baseFont.contains("semibold") || baseFont.contains("black")
            let italic = baseFont.contains("italic") || baseFont.contains("oblique")

            var cmap: [UInt16: String] = [:]
            if let uniRef = PdfAcroFormCore.extractFirstIndirectRef(forKey: "/ToUnicode", in: fontObj.dictText),
               let uniObj = objects[uniRef],
               let text = decodePdfStreamObject(uniObj) {
                cmap = parseToUnicodeCMap(text)
            }
            result[fontKey] = FontTrait(bold: bold, italic: italic, toUnicode: cmap)
        }
        return result
    }

    private static func parseToUnicodeCMap(_ cmapText: String) -> [UInt16: String] {
        var map: [UInt16: String] = [:]
        if let re = try? NSRegularExpression(pattern: #"<([0-9A-Fa-f]{2,4})>\s*<([0-9A-Fa-f]{2,8})>"#) {
            let ns = cmapText as NSString
            for m in re.matches(in: cmapText, range: NSRange(location: 0, length: ns.length)) where m.numberOfRanges >= 3 {
                let srcHex = ns.substring(with: m.range(at: 1))
                let dstHex = ns.substring(with: m.range(at: 2))
                if let code = UInt16(srcHex, radix: 16),
                   let decoded = PdfAcroFormCore.decodePdfHexString("<\(dstHex)>"),
                   !decoded.isEmpty {
                    map[code] = decoded
                }
            }
        }
        return map
    }

    private static func extractPageHyperlinks(
        pageDict: String,
        pageHeightPt: Double,
        objects: [Int: PdfAcroFormCore.PdfRawObject]
    ) -> [NativePdfHyperlinkBox] {
        guard let refs = PdfAcroFormCore.extractIndirectRefList(forKey: "/Annots", in: pageDict, objects: objects) else {
            return []
        }
        var links: [NativePdfHyperlinkBox] = []
        for objNum in refs {
            guard let annotDict = objects[objNum]?.dictText,
                  annotDict.contains("/Link") || annotDict.contains("/URI") else { continue }
            var actionText = annotDict
            if let aRef = PdfAcroFormCore.extractFirstIndirectRef(forKey: "/A", in: annotDict),
               let aObj = objects[aRef] {
                actionText += "\n" + aObj.dictText
            }
            guard let uri = PdfAcroFormCore.extractPdfStringOrHexValue(forKey: "/URI", in: actionText),
                  !uri.isEmpty,
                  let rect = PdfAcroFormCore.extractPdfRect(in: annotDict) else {
                continue
            }
            let minX = min(rect.0, rect.2)
            let maxX = max(rect.0, rect.2)
            let minY = min(rect.1, rect.3)
            let maxY = max(rect.1, rect.3)
            let yTop = max(0.0, pageHeightPt - maxY)
            links.append(NativePdfHyperlinkBox(
                xPt: minX,
                yTopPt: yTop,
                widthPt: max(2.0, maxX - minX),
                heightPt: max(2.0, maxY - minY),
                url: uri
            ))
        }
        return links
    }

    private static func collectPageContentStreamText(
        pageDict: String,
        objects: [Int: PdfAcroFormCore.PdfRawObject]
    ) -> String {
        var streamObjNums: [Int] = []
        if let list = PdfAcroFormCore.extractIndirectRefList(forKey: "/Contents", in: pageDict, objects: objects) {
            streamObjNums = list
        } else if let single = PdfAcroFormCore.extractFirstIndirectRef(forKey: "/Contents", in: pageDict) {
            streamObjNums = [single]
        }
        var combined = ""
        for num in streamObjNums {
            if let obj = objects[num], let decoded = decodePdfStreamObject(obj) {
                if !combined.isEmpty { combined += "\n" }
                combined += decoded
            }
        }
        return combined
    }

    private static func decodePdfStreamObject(_ obj: PdfAcroFormCore.PdfRawObject) -> String? {
        guard let rawBytes = obj.streamBytes, !rawBytes.isEmpty else { return nil }
        if obj.dictText.contains("/FlateDecode") {
            if let inflated = ZipDirectArchiveReader.decompressDeflateZlib(rawBytes) {
                return PdfAcroFormCore.latin1String(from: inflated)
            }
            return nil
        }
        return PdfAcroFormCore.latin1String(from: rawBytes)
    }

    fileprivate struct HorizontalRuleSeg {
        let yTop: Double
        let x0: Double
        let x1: Double
    }

    fileprivate struct VerticalRuleSeg {
        let x: Double
        let y0: Double
        let y1: Double
    }

    private enum StreamToken {
        case number(Double)
        case name(String)
        case literalString(String)
        case hexBytes([UInt8])
        case array([StreamToken])
        case op(String)
    }

    private static func parsePageOperators(
        content: String,
        pageWidthPt: Double,
        pageHeightPt: Double,
        fontTraits: [String: FontTrait],
        hyperlinks: [NativePdfHyperlinkBox]
    ) -> (runs: [NativePdfStyledTextRun], horizontalRules: [HorizontalRuleSeg], verticalRules: [VerticalRuleSeg]) {
        let tokens = tokenizePdfContentStream(content)
        var operands: [StreamToken] = []

        var fillHex = "0F172A"
        var activeFontKey = "/F1"
        var baseFontSize = 12.0
        var tmA = 1.0, tmB = 0.0, tmC = 0.0, tmD = 1.0, tmE = 0.0, tmF = 0.0
        var lmE = 0.0, lmF = 0.0
        var textLeading = 14.0

        var ctmStack: [(Double, Double, Double, Double, Double, Double, String)] = []
        var ctmE = 0.0, ctmF = 0.0, ctmA = 1.0, ctmD = 1.0

        var pathCurX = 0.0, pathCurY = 0.0
        var pendingPathSegs: [(x1: Double, y1: Double, x2: Double, y2: Double)] = []
        var hRules: [HorizontalRuleSeg] = []
        var vRules: [VerticalRuleSeg] = []
        var runs: [NativePdfStyledTextRun] = []

        func popNums(_ count: Int) -> [Double]? {
            guard operands.count >= count else { return nil }
            var vals: [Double] = []
            for i in (operands.count - count)..<operands.count {
                if case .number(let n) = operands[i] { vals.append(n) }
                else { return nil }
            }
            return vals
        }

        func decodeHexToken(_ rawBytes: [UInt8]) -> String {
            if let trait = fontTraits[activeFontKey], !trait.toUnicode.isEmpty {
                if rawBytes.count >= 2 && (rawBytes.count % 2 == 0) {
                    var out = ""
                    var hit = false
                    var k = 0
                    while k + 1 < rawBytes.count {
                        let code = (UInt16(rawBytes[k]) << 8) | UInt16(rawBytes[k + 1])
                        if let mapped = trait.toUnicode[code] {
                            out += mapped
                            hit = true
                        }
                        k += 2
                    }
                    if hit && !out.isEmpty { return out }
                }
                var out1 = ""
                var hit1 = false
                for b in rawBytes {
                    if let mapped = trait.toUnicode[UInt16(b)] {
                        out1 += mapped
                        hit1 = true
                    }
                }
                if hit1 && !out1.isEmpty { return out1 }
            }
            return PdfAcroFormCore.decodePdfByteBuffer(rawBytes)
        }

        func appendTextRun(_ str: String) {
            let cleaned = str.replacingOccurrences(of: "\0", with: "")
            guard !cleaned.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
            let scaleY = Foundation.hypot(tmC, tmD)
            let scaleX = Foundation.hypot(tmA, tmB)
            let effFontPt = max(6.0, min(96.0, baseFontSize * (scaleY > 0.01 ? scaleY : max(0.01, scaleX)) * abs(ctmD)))
            let pdfX = ctmE + tmE * ctmA
            let pdfY = ctmF + tmF * ctmD
            let yTop = max(0.0, min(pageHeightPt, pageHeightPt - pdfY - effFontPt * 0.85))
            let estWidth = Double(cleaned.count) * effFontPt * 0.58

            let trait = fontTraits[activeFontKey]
            let hitLink = hyperlinks.first { lk in
                let midX = pdfX + estWidth * 0.35
                let midY = yTop + effFontPt * 0.5
                return midX >= lk.xPt - 4.0 && midX <= (lk.xPt + lk.widthPt + 4.0)
                    && midY >= lk.yTopPt - 4.0 && midY <= (lk.yTopPt + lk.heightPt + 4.0)
            }?.url

            runs.append(NativePdfStyledTextRun(
                text: cleaned,
                xPt: max(0.0, min(pageWidthPt, pdfX)),
                yTopPt: yTop,
                widthPt: estWidth,
                fontSizePt: effFontPt,
                bold: trait?.bold ?? (effFontPt >= 16.5),
                italic: trait?.italic ?? false,
                colorHex: fillHex,
                hyperlinkUrl: hitLink
            ))
            tmE += estWidth
        }

        func flushPathSegments() {
            for seg in pendingPathSegs {
                let x1 = ctmE + seg.x1 * ctmA
                let x2 = ctmE + seg.x2 * ctmA
                let y1Top = pageHeightPt - (ctmF + seg.y1 * ctmD)
                let y2Top = pageHeightPt - (ctmF + seg.y2 * ctmD)
                if abs(y1Top - y2Top) <= 1.8 && abs(x2 - x1) >= 12.0 {
                    hRules.append(HorizontalRuleSeg(yTop: (y1Top + y2Top) * 0.5, x0: min(x1, x2), x1: max(x1, x2)))
                } else if abs(x1 - x2) <= 1.8 && abs(y2Top - y1Top) >= 10.0 {
                    vRules.append(VerticalRuleSeg(x: (x1 + x2) * 0.5, y0: min(y1Top, y2Top), y1: max(y1Top, y2Top)))
                }
            }
            pendingPathSegs.removeAll()
        }

        for tok in tokens {
            guard case .op(let op) = tok else {
                operands.append(tok)
                continue
            }

            switch op {
            case "q":
                ctmStack.append((ctmA, ctmD, ctmE, ctmF, tmE, tmF, fillHex))
            case "Q":
                if let saved = ctmStack.popLast() {
                    ctmA = saved.0; ctmD = saved.1; ctmE = saved.2; ctmF = saved.3
                    fillHex = saved.6
                }
            case "cm":
                if let n = popNums(6) {
                    ctmE += n[4] * ctmA
                    ctmF += n[5] * ctmD
                    ctmA *= n[0]
                    ctmD *= n[3]
                }
            case "rg":
                if let n = popNums(3) {
                    fillHex = rgb01ToHex(n[0], n[1], n[2])
                }
            case "g":
                if let n = popNums(1) {
                    fillHex = rgb01ToHex(n[0], n[0], n[0])
                }
            case "k":
                if let n = popNums(4) {
                    let c = n[0], m = n[1], y = n[2], k = n[3]
                    let r = (1.0 - c) * (1.0 - k)
                    let g = (1.0 - m) * (1.0 - k)
                    let b = (1.0 - y) * (1.0 - k)
                    fillHex = rgb01ToHex(r, g, b)
                }
            case "BT":
                tmA = 1.0; tmB = 0.0; tmC = 0.0; tmD = 1.0; tmE = 0.0; tmF = 0.0
                lmE = 0.0; lmF = 0.0
            case "Tf":
                if operands.count >= 2,
                   case .name(let fn) = operands[operands.count - 2],
                   case .number(let sz) = operands[operands.count - 1] {
                    activeFontKey = fn
                    baseFontSize = abs(sz)
                }
            case "TL":
                if let n = popNums(1) { textLeading = n[0] }
            case "Tm":
                if let n = popNums(6) {
                    tmA = n[0]; tmB = n[1]; tmC = n[2]; tmD = n[3]; tmE = n[4]; tmF = n[5]
                    lmE = tmE; lmF = tmF
                }
            case "Td":
                if let n = popNums(2) {
                    lmE += n[0] * tmA + n[1] * tmC
                    lmF += n[0] * tmB + n[1] * tmD
                    tmE = lmE; tmF = lmF
                }
            case "TD":
                if let n = popNums(2) {
                    textLeading = -n[1]
                    lmE += n[0] * tmA + n[1] * tmC
                    lmF += n[0] * tmB + n[1] * tmD
                    tmE = lmE; tmF = lmF
                }
            case "T*":
                lmF -= textLeading * tmD
                tmE = lmE; tmF = lmF
            case "Tj":
                if let last = operands.last {
                    switch last {
                    case .literalString(let s): appendTextRun(s)
                    case .hexBytes(let hb): appendTextRun(decodeHexToken(hb))
                    default: break
                    }
                }
            case "'":
                lmF -= textLeading * tmD
                tmE = lmE; tmF = lmF
                if let last = operands.last {
                    switch last {
                    case .literalString(let s): appendTextRun(s)
                    case .hexBytes(let hb): appendTextRun(decodeHexToken(hb))
                    default: break
                    }
                }
            case "TJ":
                if let last = operands.last, case .array(let items) = last {
                    var buf = ""
                    for it in items {
                        switch it {
                        case .literalString(let s): buf += s
                        case .hexBytes(let hb): buf += decodeHexToken(hb)
                        case .number(let kern):
                            if kern < -180.0 && !buf.hasSuffix(" ") {
                                buf += " "
                            }
                        default: break
                        }
                    }
                    appendTextRun(buf)
                }
            case "m":
                if let n = popNums(2) {
                    pathCurX = n[0]; pathCurY = n[1]
                }
            case "l":
                if let n = popNums(2) {
                    pendingPathSegs.append((pathCurX, pathCurY, n[0], n[1]))
                    pathCurX = n[0]; pathCurY = n[1]
                }
            case "re":
                if let n = popNums(4) {
                    let rx = n[0], ry = n[1], rw = n[2], rh = n[3]
                    if abs(rh) <= 2.2 && abs(rw) >= 12.0 {
                        // Thin filled horizontal rule bar
                        let midY = ry + rh * 0.5
                        pendingPathSegs.append((rx, midY, rx + rw, midY))
                    } else if abs(rw) <= 2.2 && abs(rh) >= 10.0 {
                        // Thin filled vertical rule bar
                        let midX = rx + rw * 0.5
                        pendingPathSegs.append((midX, ry, midX, ry + rh))
                    } else if abs(rw) >= 12.0 && abs(rh) >= 10.0 {
                        pendingPathSegs.append((rx, ry, rx + rw, ry))
                        pendingPathSegs.append((rx + rw, ry, rx + rw, ry + rh))
                        pendingPathSegs.append((rx + rw, ry + rh, rx, ry + rh))
                        pendingPathSegs.append((rx, ry + rh, rx, ry))
                    }
                }
            case "S", "s", "f", "F", "f*", "B", "B*", "b", "b*":
                flushPathSegments()
            case "n":
                pendingPathSegs.removeAll()
            default:
                break
            }
            operands.removeAll(keepingCapacity: true)
        }
        return (runs, hRules, vRules)
    }

    private static func tokenizePdfContentStream(_ content: String) -> [StreamToken] {
        let chars = Array(content)
        var out: [StreamToken] = []
        var i = 0

        func parseSingleToken(insideArray: Bool) -> StreamToken? {
            while i < chars.count && chars[i].isWhitespace { i += 1 }
            guard i < chars.count else { return nil }
            let ch = chars[i]

            if ch == "%" {
                while i < chars.count && chars[i] != "\n" && chars[i] != "\r" { i += 1 }
                return parseSingleToken(insideArray: insideArray)
            }
            if ch == "(" {
                var depth = 0
                let start = i
                while i < chars.count {
                    if chars[i] == "\\" { i += 2; continue }
                    if chars[i] == "(" { depth += 1 }
                    else if chars[i] == ")" {
                        depth -= 1
                        if depth <= 0 { i += 1; break }
                    }
                    i += 1
                }
                let s = PdfAcroFormCore.decodePdfLiteralString(String(chars[start..<min(i, chars.count)])) ?? ""
                return .literalString(s)
            }
            if ch == "<" && (i + 1 >= chars.count || chars[i + 1] != "<") {
                i += 1
                var hexStr = ""
                while i < chars.count && chars[i] != ">" {
                    if !chars[i].isWhitespace { hexStr.append(chars[i]) }
                    i += 1
                }
                if i < chars.count && chars[i] == ">" { i += 1 }
                let padded = (hexStr.count % 2 == 1) ? (hexStr + "0") : hexStr
                let hArr = Array(padded)
                var hb: [UInt8] = []
                var k = 0
                while k + 1 < hArr.count {
                    if let b = UInt8(String([hArr[k], hArr[k + 1]]), radix: 16) { hb.append(b) }
                    k += 2
                }
                return .hexBytes(hb)
            }
            if ch == "[" && !insideArray {
                i += 1
                var items: [StreamToken] = []
                while i < chars.count {
                    while i < chars.count && chars[i].isWhitespace { i += 1 }
                    if i < chars.count && chars[i] == "]" {
                        i += 1
                        break
                    }
                    if let sub = parseSingleToken(insideArray: true) {
                        items.append(sub)
                    } else {
                        break
                    }
                }
                return .array(items)
            }
            if ch == "/" {
                let start = i
                i += 1
                while i < chars.count && !chars[i].isWhitespace && !"[]<>()/".contains(chars[i]) {
                    i += 1
                }
                return .name(String(chars[start..<i]))
            }
            if (ch == "<" && i + 1 < chars.count && chars[i + 1] == "<") || (ch == ">" && i + 1 < chars.count && chars[i + 1] == ">") {
                i += 2
                return parseSingleToken(insideArray: insideArray)
            }

            let start = i
            while i < chars.count && !chars[i].isWhitespace && !"[]<>()/".contains(chars[i]) {
                i += 1
            }
            if i == start { i += 1; return parseSingleToken(insideArray: insideArray) }
            let word = String(chars[start..<i])
            if let num = Double(word), num.isFinite {
                return .number(num)
            }
            return .op(word)
        }

        while let tok = parseSingleToken(insideArray: false) {
            out.append(tok)
            if out.count >= 120_000 { break }
        }
        return out
    }

    private static func reconstructTablesFromVectorGrid(
        hSegments: [HorizontalRuleSeg],
        vSegments: [VerticalRuleSeg],
        runs: [NativePdfStyledTextRun]
    ) -> [RecognizedTable] {
        guard hSegments.count >= 3, vSegments.count >= 3 else { return [] }

        let yLines = clusterSortedCoords(hSegments.map(\.yTop), tolerance: 3.5)
        let xLines = clusterSortedCoords(vSegments.map(\.x), tolerance: 3.5)
        guard yLines.count >= 3, xLines.count >= 3 else { return [] }

        let rowCount = yLines.count - 1
        let colCount = xLines.count - 1
        guard rowCount <= 200, colCount <= 32 else { return [] }

        // Detect merged spans where an interior vertical or horizontal ruling segment is absent
        func hasVerticalBorder(colBoundary: Int, row: Int) -> Bool {
            let xTarget = xLines[colBoundary]
            let yMid = (yLines[row] + yLines[row + 1]) * 0.5
            return vSegments.contains { abs($0.x - xTarget) <= 4.5 && $0.y0 <= yMid + 2.0 && $0.y1 >= yMid - 2.0 }
        }
        func hasHorizontalBorder(rowBoundary: Int, col: Int) -> Bool {
            let yTarget = yLines[rowBoundary]
            let xMid = (xLines[col] + xLines[col + 1]) * 0.5
            return hSegments.contains { abs($0.yTop - yTarget) <= 4.5 && $0.x0 <= xMid + 2.0 && $0.x1 >= xMid - 2.0 }
        }

        var consumed = Array(repeating: Array(repeating: false, count: colCount), count: rowCount)
        var spans: [TableMergedSpan] = []

        for r in 0..<rowCount {
            for c in 0..<colCount where !consumed[r][c] {
                var cSpan = 1
                while (c + cSpan) < colCount && !hasVerticalBorder(colBoundary: c + cSpan, row: r) {
                    cSpan += 1
                }
                var rSpan = 1
                while (r + rSpan) < rowCount {
                    var allOpen = true
                    for cc in c..<(c + cSpan) {
                        if hasHorizontalBorder(rowBoundary: r + rSpan, col: cc) {
                            allOpen = false
                            break
                        }
                    }
                    if allOpen { rSpan += 1 } else { break }
                }
                for rr in r..<(r + rSpan) {
                    for cc in c..<(c + cSpan) {
                        consumed[rr][cc] = true
                    }
                }
                if rSpan > 1 || cSpan > 1 {
                    spans.append(TableMergedSpan(startRow: r, startCol: c, rowSpan: rSpan, colSpan: cSpan))
                }
            }
        }

        let tableLeft = xLines.first! - 2.0
        let tableRight = xLines.last! + 2.0
        let tableTop = yLines.first! - 2.0
        let tableBottom = yLines.last! + 2.0

        var grid = Array(repeating: Array(repeating: "", count: colCount), count: rowCount)
        var matchedRunCount = 0

        for run in runs {
            let cx = run.xPt + min(12.0, run.widthPt * 0.2)
            let cy = run.yTopPt + run.fontSizePt * 0.45
            guard cx >= tableLeft, cx <= tableRight, cy >= tableTop, cy <= tableBottom else { continue }

            var rHit = 0
            for r in 0..<rowCount where cy >= yLines[r] - 2.0 && cy <= yLines[r + 1] + 2.0 {
                rHit = r; break
            }
            var cHit = 0
            for c in 0..<colCount where cx >= xLines[c] - 2.0 && cx <= xLines[c + 1] + 2.0 {
                cHit = c; break
            }
            if let sp = spans.first(where: {
                rHit >= $0.startRow && rHit < ($0.startRow + $0.rowSpan)
                    && cHit >= $0.startCol && cHit < ($0.startCol + $0.colSpan)
            }) {
                rHit = sp.startRow
                cHit = sp.startCol
            }
            let cur = grid[rHit][cHit]
            let txt = run.text.trimmingCharacters(in: .whitespacesAndNewlines)
            grid[rHit][cHit] = cur.isEmpty ? txt : "\(cur) \(txt)"
            matchedRunCount += 1
        }

        guard matchedRunCount > 0 else { return [] }
        return [RecognizedTable(rows: grid, columnCount: colCount, mergedSpans: spans)]
    }

    private static func clusterSortedCoords(_ raw: [Double], tolerance: Double) -> [Double] {
        let sorted = raw.filter(\.isFinite).sorted()
        var clusters: [Double] = []
        for v in sorted {
            if let last = clusters.last, abs(v - last) <= tolerance {
                clusters[clusters.count - 1] = (last + v) * 0.5
            } else {
                clusters.append(v)
            }
        }
        return clusters
    }

    private static func rgb01ToHex(_ r: Double, _ g: Double, _ b: Double) -> String {
        let ri = max(0, min(255, Int((max(0.0, min(1.0, r)) * 255.0).rounded())))
        let gi = max(0, min(255, Int((max(0.0, min(1.0, g)) * 255.0).rounded())))
        let bi = max(0, min(255, Int((max(0.0, min(1.0, b)) * 255.0).rounded())))
        return String(format: "%02X%02X%02X", ri, gi, bi)
    }
}

public enum NativePdfStyledOfficeExporter {

    /// Builds a high-fidelity styled `.docx` archive preserving exact font sizes (`<w:sz>`), RGB colors (`<w:color>`),
    /// X-indentation (`<w:ind>`), clickable external hyperlinks (`<w:hyperlink>`), and vector-grid tables!
    public static func buildStyledDocx(title: String, pages: [NativePdfStyledPage]) -> Data {
        let fontDecl = "<w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"PingFang SC\"/>"
        var hyperlinkTargets: [(rId: String, url: String)] = []
        var hyperlinkMap: [String: String] = [:]

        func rIdForUrl(_ url: String) -> String {
            if let existing = hyperlinkMap[url] { return existing }
            let id = "rIdLink\(hyperlinkTargets.count + 1)"
            hyperlinkTargets.append((id, url))
            hyperlinkMap[url] = id
            return id
        }

        var bodyXml = ""
        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        if !cleanTitle.isEmpty {
            bodyXml += """
            <w:p>
              <w:pPr><w:spacing w:after="200"/></w:pPr>
              <w:r><w:rPr>\(fontDecl)<w:b/><w:color w:val="0F172A"/><w:sz w:val="34"/><w:szCs w:val="34"/></w:rPr><w:t xml:space="preserve">\(xmlEsc(cleanTitle))</w:t></w:r>
            </w:p>
            """
        }

        for (pIdx, page) in pages.enumerated() {
            if pIdx > 0 {
                bodyXml += "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"
            }

            // Group non-table runs into visual lines by yTopPt
            let sortedRuns = page.runs.sorted {
                abs($0.yTopPt - $1.yTopPt) <= 3.5 ? ($0.xPt < $1.xPt) : ($0.yTopPt < $1.yTopPt)
            }
            var lines: [[NativePdfStyledTextRun]] = []
            for run in sortedRuns {
                if let lastIdx = lines.indices.last {
                    let prevY = lines[lastIdx][0].yTopPt
                    let tol = max(4.0, max(run.fontSizePt, lines[lastIdx][0].fontSizePt) * 0.48)
                    if abs(run.yTopPt - prevY) <= tol {
                        lines[lastIdx].append(run)
                        continue
                    }
                }
                lines.append([run])
            }

            let leftMarginBasePt = sortedRuns.map(\.xPt).min() ?? 42.0
            for lineRuns in lines {
                let ordered = lineRuns.sorted { $0.xPt < $1.xPt }
                let firstX = ordered.first?.xPt ?? leftMarginBasePt
                let indentTwips = max(0, min(7200, Int(((firstX - leftMarginBasePt) * 20.0).rounded())))
                let indXml = indentTwips >= 80 ? "<w:ind w:left=\"\(indentTwips)\"/>" : ""

                bodyXml += "<w:p><w:pPr><w:spacing w:after=\"100\" w:line=\"276\" w:lineRule=\"auto\"/>\(indXml)</w:pPr>"
                for (rIdx, run) in ordered.enumerated() {
                    let szHalfPt = max(14, min(144, Int((run.fontSizePt * 2.0).rounded())))
                    let bXml = run.bold ? "<w:b/>" : ""
                    let iXml = run.italic ? "<w:i/>" : ""
                    let uXml = run.hyperlinkUrl != nil ? "<w:u w:val=\"single\"/>" : ""
                    let colHex = sanitizeHex6(run.colorHex, fallback: run.hyperlinkUrl != nil ? "1D4ED8" : "0F172A")
                    let prefixSpace = (rIdx > 0 && (run.xPt - (ordered[rIdx - 1].xPt + ordered[rIdx - 1].widthPt)) > 6.0) ? " " : ""
                    let runXml = "<w:r><w:rPr>\(fontDecl)\(bXml)\(iXml)\(uXml)<w:color w:val=\"\(colHex)\"/><w:sz w:val=\"\(szHalfPt)\"/><w:szCs w:val=\"\(szHalfPt)\"/></w:rPr><w:t xml:space=\"preserve\">\(xmlEsc(prefixSpace + run.text))</w:t></w:r>"

                    if let url = run.hyperlinkUrl, isSafeHyperlink(url) {
                        let rId = rIdForUrl(url)
                        bodyXml += "<w:hyperlink r:id=\"\(rId)\" w:history=\"1\">\(runXml)</w:hyperlink>"
                    } else {
                        bodyXml += runXml
                    }
                }
                bodyXml += "</w:p>"
            }

            // Append any vector-grid tables reconstructed on this page
            for table in page.vectorTables where !table.rows.isEmpty {
                bodyXml += buildDocxTableXml(table: table, fontDecl: fontDecl)
            }
        }

        if bodyXml.isEmpty {
            bodyXml = "<w:p><w:r><w:t></w:t></w:r></w:p>"
        }

        let contentTypes = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
          <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
        </Types>
        """

        let rootRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
        </Relationships>
        """

        var docRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        """
        for h in hyperlinkTargets {
            docRels += "\n  <Relationship Id=\"\(h.rId)\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"\(xmlEsc(h.url))\" TargetMode=\"External\"/>"
        }
        docRels += "\n</Relationships>"

        let docXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
          <w:body>
            \(bodyXml)
            <w:sectPr>
              <w:pgSz w:w="11906" w:h="16838"/>
              <w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/>
            </w:sectPr>
          </w:body>
        </w:document>
        """

        return ZipDirectArchiveReader.buildDeflatedZipArchive(entries: [
            ("[Content_Types].xml", Data(contentTypes.utf8)),
            ("_rels/.rels", Data(rootRels.utf8)),
            ("word/_rels/document.xml.rels", Data(docRels.utf8)),
            ("word/document.xml", Data(docXml.utf8))
        ])
    }

    public static func buildStyledXlsx(sheetName: String, pages: [NativePdfStyledPage]) -> Data {
        let allTables = pages.flatMap(\.vectorTables)
        if let first = allTables.first {
            var combinedRows = first.rows
            var combinedSpans = first.mergedSpans
            var maxCols = first.columnCount
            for extra in allTables.dropFirst() {
                let rowOffset = combinedRows.count
                maxCols = max(maxCols, extra.columnCount)
                combinedRows.append(contentsOf: extra.rows)
                for sp in extra.mergedSpans {
                    combinedSpans.append(TableMergedSpan(
                        startRow: sp.startRow + rowOffset,
                        startCol: sp.startCol,
                        rowSpan: sp.rowSpan,
                        colSpan: sp.colSpan
                    ))
                }
            }
            return OfficeOpenXmlExporter.buildXlsx(
                sheetName: sheetName,
                table: RecognizedTable(rows: combinedRows, columnCount: maxCols, mergedSpans: combinedSpans)
            )
        }

        // Spatial X-column clustering fallback when table has no ruling borders
        var rows: [[String]] = []
        for page in pages {
            let boxes = page.runs.map { run in
                OcrLineBox(
                    text: run.text,
                    left: max(0.0, min(1.0, run.xPt / page.widthPt)),
                    top: max(0.0, min(1.0, run.yTopPt / page.heightPt)),
                    right: max(0.01, min(1.0, (run.xPt + run.widthPt) / page.widthPt)),
                    bottom: max(0.01, min(1.0, (run.yTopPt + run.fontSizePt) / page.heightPt))
                )
            }
            if let tbl = DocScannerAlgorithms.reconstructTableFromBoxes(lines: boxes), !tbl.rows.isEmpty {
                rows.append(contentsOf: tbl.rows)
            } else {
                for r in page.runs {
                    rows.append([r.text])
                }
            }
        }
        let colCount = max(1, rows.map(\.count).max() ?? 1)
        return OfficeOpenXmlExporter.buildXlsx(
            sheetName: sheetName,
            table: RecognizedTable(rows: rows.isEmpty ? [[""]] : rows, columnCount: colCount)
        )
    }

    public static func buildStyledPptx(title: String, pages: [NativePdfStyledPage]) -> Data {
        let slideCx: Int64 = 12_192_000
        let slideCy: Int64 = 6_858_000
        let safePages = pages.isEmpty ? [NativePdfStyledPage(pageIndex: 0)] : pages

        var contentTypes = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
          <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
          <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
          <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
          <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
        """
        for i in 0..<safePages.count {
            contentTypes += "\n  <Override PartName=\"/ppt/slides/slide\(i + 1).xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        }
        contentTypes += "\n</Types>"

        let rootRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
        </Relationships>
        """

        var presXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
          <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdMaster1"/></p:sldMasterIdLst>
          <p:sldIdLst>
        """
        var presRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rIdMaster1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>
        """
        for i in 0..<safePages.count {
            let n = i + 1
            presXml += "\n    <p:sldId id=\"\(255 + n)\" r:id=\"rIdSlide\(n)\"/>"
            presRels += "\n  <Relationship Id=\"rIdSlide\(n)\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide\(n).xml\"/>"
        }
        presXml += "\n  </p:sldIdLst><p:sldSz cx=\"\(slideCx)\" cy=\"\(slideCy)\"/><p:notesSz cx=\"\(slideCy)\" cy=\"9144000\"/></p:presentation>"
        presRels += "\n</Relationships>"

        // Reuse clean master/layout/theme from OfficeOpenXmlExporter by generating 1 empty base & extracting or writing minimal valid XML
        let masterXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
          <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld>
          <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
          <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
        </p:sldMaster>
        """
        let masterRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
          <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
        </Relationships>
        """
        let layoutXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
          <p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld>
          <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
        </p:sldLayout>
        """
        let layoutRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
        </Relationships>
        """
        let themeXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Theme">
          <a:themeElements>
            <a:clrScheme name="PinShot"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1E293B"/></a:dk2><a:lt2><a:srgbClr val="F8FAFC"/></a:lt2><a:accent1><a:srgbClr val="2563EB"/></a:accent1><a:accent2><a:srgbClr val="0F62FE"/></a:accent2><a:accent3><a:srgbClr val="059669"/></a:accent3><a:accent4><a:srgbClr val="D97706"/></a:accent4><a:accent5><a:srgbClr val="7C3AED"/></a:accent5><a:accent6><a:srgbClr val="DC2626"/></a:accent6><a:hlink><a:srgbClr val="2563EB"/></a:hlink><a:folHlink><a:srgbClr val="4F46E5"/></a:folHlink></a:clrScheme>
            <a:fontScheme name="PinShot"><a:majorFont><a:latin typeface="Calibri"/><a:ea typeface="PingFang SC"/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface="PingFang SC"/><a:cs typeface=""/></a:minorFont></a:fontScheme>
            <a:fmtScheme name="PinShot"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>
          </a:themeElements>
        </a:theme>
        """

        var entries: [(path: String, data: Data)] = [
            ("[Content_Types].xml", Data(contentTypes.utf8)),
            ("_rels/.rels", Data(rootRels.utf8)),
            ("ppt/presentation.xml", Data(presXml.utf8)),
            ("ppt/_rels/presentation.xml.rels", Data(presRels.utf8)),
            ("ppt/slideMasters/slideMaster1.xml", Data(masterXml.utf8)),
            ("ppt/slideMasters/_rels/slideMaster1.xml.rels", Data(masterRels.utf8)),
            ("ppt/slideLayouts/slideLayout1.xml", Data(layoutXml.utf8)),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", Data(layoutRels.utf8)),
            ("ppt/theme/theme1.xml", Data(themeXml.utf8))
        ]

        for (idx, page) in safePages.enumerated() {
            let n = idx + 1
            var slideLinks: [(rId: String, url: String)] = []
            var shapesXml = ""
            var shapeId = 2

            for run in page.runs {
                let normX = max(0.0, min(0.95, run.xPt / page.widthPt))
                let normY = max(0.0, min(0.94, run.yTopPt / page.heightPt))
                let normW = max(0.06, min(1.0 - normX, (run.widthPt * 1.15) / page.widthPt))
                let normH = max(0.045, min(1.0 - normY, (run.fontSizePt * 1.45) / page.heightPt))

                let offX = Int64((normX * Double(slideCx)).rounded())
                let offY = Int64((normY * Double(slideCy)).rounded())
                let extW = max(320_000, Int64((normW * Double(slideCx)).rounded()))
                let extH = max(220_000, Int64((normH * Double(slideCy)).rounded()))
                let szHun = max(800, min(7200, Int((run.fontSizePt * 100.0).rounded())))
                let boldAttr = run.bold ? " b=\"1\"" : ""
                let italAttr = run.italic ? " i=\"1\"" : ""
                let colHex = sanitizeHex6(run.colorHex, fallback: "0F172A")

                var hlinkXml = ""
                if let url = run.hyperlinkUrl, isSafeHyperlink(url) {
                    let rId = "rIdH\(slideLinks.count + 1)"
                    slideLinks.append((rId, url))
                    hlinkXml = "<a:hlinkClick r:id=\"\(rId)\"/>"
                }

                shapesXml += """
                      <p:sp>
                        <p:nvSpPr><p:cNvPr id="\(shapeId)" name="Text \(shapeId)"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
                        <p:spPr><a:xfrm><a:off x="\(offX)" y="\(offY)"/><a:ext cx="\(extW)" cy="\(extH)"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr>
                        <p:txBody>
                          <a:bodyPr wrap="square"/><a:lstStyle/>
                          <a:p><a:r><a:rPr lang="zh-CN" sz="\(szHun)"\(boldAttr)\(italAttr)><a:solidFill><a:srgbClr val="\(colHex)"/></a:solidFill>\(hlinkXml)</a:rPr><a:t>\(xmlEsc(run.text))</a:t></a:r></a:p>
                        </p:txBody>
                      </p:sp>
                """
                shapeId += 1
            }

            let slideXml = """
            <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
            <p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
              <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
                <p:spTree>
                  <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
                  <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
                  \(shapesXml)
                </p:spTree>
              </p:cSld>
              <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
            </p:sld>
            """

            var slideRels = """
            <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
            <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
              <Relationship Id="rIdLayout" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
            """
            for lk in slideLinks {
                slideRels += "\n  <Relationship Id=\"\(lk.rId)\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"\(xmlEsc(lk.url))\" TargetMode=\"External\"/>"
            }
            slideRels += "\n</Relationships>"

            entries.append(("ppt/slides/slide\(n).xml", Data(slideXml.utf8)))
            entries.append(("ppt/slides/_rels/slide\(n).xml.rels", Data(slideRels.utf8)))
        }
        let _ = title
        return ZipDirectArchiveReader.buildDeflatedZipArchive(entries: entries)
    }

    private static func buildDocxTableXml(table: RecognizedTable, fontDecl: String) -> String {
        let cols = max(1, max(table.columnCount, table.rows.map(\.count).max() ?? 1))
        let totalW = 9638
        let colW = max(900, totalW / cols)
        let validSpans = OfficeOpenXmlExporter.sanitizeTableMergedSpans(table.mergedSpans, rowCount: table.rows.count, colCount: cols)
        var xml = """
        <w:tbl>
          <w:tblPr>
            <w:tblW w:w="\(totalW)" w:type="dxa"/>
            <w:tblBorders>
              <w:top w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
              <w:left w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
              <w:bottom w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
              <w:right w:val="single" w:sz="6" w:space="0" w:color="CBD5E1"/>
              <w:insideH w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>
              <w:insideV w:val="single" w:sz="4" w:space="0" w:color="CBD5E1"/>
            </w:tblBorders>
          </w:tblPr>
          <w:tblGrid>
        """
        for _ in 0..<cols { xml += "<w:gridCol w:w=\"\(colW)\"/>" }
        xml += "</w:tblGrid>"

        for (rIdx, row) in table.rows.enumerated() {
            let padded = row + Array(repeating: "", count: max(0, cols - row.count))
            xml += "<w:tr>"
            var cIdx = 0
            while cIdx < cols {
                if let sp = validSpans.first(where: {
                    rIdx >= $0.startRow && rIdx < ($0.startRow + $0.rowSpan)
                        && cIdx >= $0.startCol && cIdx < ($0.startCol + $0.colSpan)
                }) {
                    if cIdx > sp.startCol { cIdx += 1; continue }
                    let gSpan = sp.colSpan > 1 ? "<w:gridSpan w:val=\"\(sp.colSpan)\"/>" : ""
                    let tcW = colW * sp.colSpan
                    if rIdx == sp.startRow {
                        let vM = sp.rowSpan > 1 ? "<w:vMerge w:val=\"restart\"/>" : ""
                        xml += "<w:tc><w:tcPr><w:tcW w:w=\"\(tcW)\" w:type=\"dxa\"/>\(gSpan)\(vM)</w:tcPr><w:p><w:r><w:rPr>\(fontDecl)<w:sz w:val=\"20\"/></w:rPr><w:t xml:space=\"preserve\">\(xmlEsc(padded[cIdx]))</w:t></w:r></w:p></w:tc>"
                    } else {
                        xml += "<w:tc><w:tcPr><w:tcW w:w=\"\(tcW)\" w:type=\"dxa\"/>\(gSpan)<w:vMerge/></w:tcPr><w:p/></w:tc>"
                    }
                    cIdx += sp.colSpan
                } else {
                    xml += "<w:tc><w:tcPr><w:tcW w:w=\"\(colW)\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:rPr>\(fontDecl)<w:sz w:val=\"20\"/></w:rPr><w:t xml:space=\"preserve\">\(xmlEsc(padded[cIdx]))</w:t></w:r></w:p></w:tc>"
                    cIdx += 1
                }
            }
            xml += "</w:tr>"
        }
        xml += "</w:tbl><w:p/>"
        return xml
    }

    private static func sanitizeHex6(_ raw: String, fallback: String) -> String {
        let clean = raw.replacingOccurrences(of: "#", with: "").uppercased()
        if clean.count == 6 && clean.allSatisfy({ $0.isHexDigit }) {
            return clean
        }
        return fallback
    }

    private static func isSafeHyperlink(_ url: String) -> Bool {
        let low = url.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return low.hasPrefix("https://") || low.hasPrefix("http://") || low.hasPrefix("mailto:")
    }

    private static func xmlEsc(_ s: String) -> String {
        var out = ""
        out.reserveCapacity(s.count + 8)
        for ch in s {
            switch ch {
            case "&": out.append("&amp;")
            case "<": out.append("&lt;")
            case ">": out.append("&gt;")
            case "\"": out.append("&quot;")
            case "'": out.append("&apos;")
            default: out.append(ch)
            }
        }
        return out
    }
}

// MARK: - 7. Zero-Config Official OneID Personal Cloud Vault Protocol Codec

public struct OneIdVaultQuota: Codable, Equatable, Sendable {
    public var usedBytes: Int64
    public var quotaBytes: Int64
    public var itemCount: Int
    public var trashCount: Int

    public init(usedBytes: Int64 = 0, quotaBytes: Int64 = 524_288_000, itemCount: Int = 0, trashCount: Int = 0) {
        self.usedBytes = max(0, usedBytes)
        self.quotaBytes = max(1, quotaBytes)
        self.itemCount = max(0, itemCount)
        self.trashCount = max(0, trashCount)
    }

    public var usageFraction: Double {
        min(1.0, max(0.0, Double(usedBytes) / Double(max(1, quotaBytes))))
    }
}

public struct OneIdVaultItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var folderPath: String
    public var mimeType: String
    public var sizeBytes: Int64
    public var sha256: String
    public var updatedAtMs: Int64
    public var trashedAtMs: Int64?

    public init(
        id: String,
        name: String,
        folderPath: String,
        mimeType: String,
        sizeBytes: Int64,
        sha256: String = "",
        updatedAtMs: Int64 = 0,
        trashedAtMs: Int64? = nil
    ) {
        self.id = id
        self.name = name
        self.folderPath = folderPath
        self.mimeType = mimeType
        self.sizeBytes = max(0, sizeBytes)
        self.sha256 = sha256
        self.updatedAtMs = updatedAtMs
        self.trashedAtMs = trashedAtMs
    }

    public var isTrashed: Bool {
        (trashedAtMs ?? 0) > 0
    }

    public var fileExtension: String {
        (name as NSString).pathExtension.lowercased()
    }
}

public struct OneIdVaultListResult: Equatable, Sendable {
    public let currentFolder: String
    public let folders: [String]
    public let items: [OneIdVaultItem]

    public init(currentFolder: String, folders: [String], items: [OneIdVaultItem]) {
        self.currentFolder = currentFolder
        self.folders = folders
        self.items = items
    }
}

public struct OneIdSessionProfile: Codable, Equatable, Sendable {
    public var accountId: String
    public var displayName: String
    public var email: String
    public var accessToken: String
    public var refreshToken: String
    public var expiresAtMs: Int64

    public init(
        accountId: String = "",
        displayName: String = "",
        email: String = "",
        accessToken: String = "",
        refreshToken: String = "",
        expiresAtMs: Int64 = 0
    ) {
        self.accountId = accountId
        self.displayName = displayName
        self.email = email
        self.accessToken = accessToken
        self.refreshToken = refreshToken
        self.expiresAtMs = expiresAtMs
    }

    public var isSignedIn: Bool {
        !accessToken.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
}

public enum OneIdPersonalVaultCodec {
    public static let defaultGatewayBaseURL = "https://fwpt.cn/pinshot-api"
    public static let defaultAuthIssuerURL = "https://fwpt.cn/auth"
    public static let defaultClientId = "pinshot-desktop"
    public static let maxUploadBytes = 25 * 1024 * 1024
    public static let allowedExtensions: Set<String> = [
        "pdf", "docx", "xlsx", "pptx", "png", "jpg", "jpeg", "webp", "txt", "vcf"
    ]

    public static func normalizeFolderPath(_ raw: String) -> String {
        let unified = raw
            .replacingOccurrences(of: "\\", with: "/")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let parts = unified
            .split(separator: "/")
            .map { String($0).trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty && $0 != "." && $0 != ".." }
        if parts.isEmpty { return "/" }
        return "/" + parts.joined(separator: "/")
    }

    public static func buildQuotaURL(baseGateway: String = defaultGatewayBaseURL) -> URL? {
        let base = sanitizeBase(baseGateway)
        return URL(string: "\(base)/api/v1/vault/quota")
    }

    public static func buildListURL(
        baseGateway: String = defaultGatewayBaseURL,
        folder: String,
        includeTrash: Bool
    ) -> URL? {
        let base = sanitizeBase(baseGateway)
        guard var comps = URLComponents(string: "\(base)/api/v1/vault/list") else { return nil }
        comps.queryItems = [
            URLQueryItem(name: "folder", value: normalizeFolderPath(folder)),
            URLQueryItem(name: "includeTrash", value: includeTrash ? "1" : "0")
        ]
        return comps.url
    }

    public static func buildMkdirURL(baseGateway: String = defaultGatewayBaseURL) -> URL? {
        URL(string: "\(sanitizeBase(baseGateway))/api/v1/vault/mkdir")
    }

    public static func buildUploadURL(baseGateway: String = defaultGatewayBaseURL) -> URL? {
        URL(string: "\(sanitizeBase(baseGateway))/api/v1/vault/upload")
    }

    public static func buildItemActionURL(
        baseGateway: String = defaultGatewayBaseURL,
        action: String,
        itemId: String
    ) -> URL? {
        let cleanId = itemId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanId.isEmpty,
              cleanId.allSatisfy({ $0.isLetter || $0.isNumber || $0 == "_" || $0 == "-" }) else {
            return nil
        }
        return URL(string: "\(sanitizeBase(baseGateway))/api/v1/vault/\(action)/\(cleanId)")
    }

    public static func buildOneIdPkceAuthorizeURL(
        issuer: String = defaultAuthIssuerURL,
        clientId: String = defaultClientId,
        redirectUri: String = CloudOAuthPkceCodec.defaultRedirectUri,
        state: String,
        codeChallenge: String
    ) -> URL? {
        let base = issuer.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard var comps = URLComponents(string: "\(base)/authorize") else { return nil }
        comps.queryItems = [
            URLQueryItem(name: "client_id", value: clientId),
            URLQueryItem(name: "redirect_uri", value: redirectUri),
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "scope", value: "openid profile email"),
            URLQueryItem(name: "state", value: state),
            URLQueryItem(name: "code_challenge", value: codeChallenge),
            URLQueryItem(name: "code_challenge_method", value: "S256")
        ]
        return comps.url
    }

    /// Safely extracts structured JSON errors OR non-JSON HTTP 403/429/5xx plain-text errors without swallowing status details.
    public static func extractSafeHttpErrorMessage(data: Data, statusCode: Int, fallbackContext: String) -> String {
        if let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            if let err = (root["error"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !err.isEmpty {
                return err
            }
            if let msg = (root["message"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !msg.isEmpty {
                return msg
            }
        }
        let plain = (String(data: data.prefix(240), encoding: .utf8) ?? "")
            .replacingOccurrences(of: "\r", with: " ")
            .replacingOccurrences(of: "\n", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        if statusCode == 401 {
            return "官方账号登录凭证已失效，请重新登录（HTTP 401）"
        }
        if statusCode == 403 {
            return plain.isEmpty ? "\(fallbackContext)被拒绝访问（HTTP 403）" : "\(fallbackContext)被拒绝（HTTP 403：\(plain.prefix(80))）"
        }
        if statusCode == 429 {
            return "请求过于频繁，请稍后再试（HTTP 429）"
        }
        if plain.isEmpty || plain.lowercased().hasPrefix("<!doctype") || plain.lowercased().hasPrefix("<html") {
            return "\(fallbackContext)失败（HTTP \(statusCode)）"
        }
        return "\(fallbackContext)失败（HTTP \(statusCode)：\(plain.prefix(80))）"
    }

    public static func parseQuotaResponse(data: Data, statusCode: Int = 200) -> Result<OneIdVaultQuota, CloudDriveApiError> {
        guard (200...299).contains(statusCode) else {
            return .failure(CloudDriveApiError(
                code: "HTTP_\(statusCode)",
                message: extractSafeHttpErrorMessage(data: data, statusCode: statusCode, fallbackContext: "获取云空间配额")
            ))
        }
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析云空间配额响应"))
        }
        if let ok = root["ok"] as? Bool, !ok {
            let msg = (root["error"] as? String) ?? "云空间配额查询未通过"
            return .failure(CloudDriveApiError(code: "API_ERR", message: msg))
        }
        return .success(OneIdVaultQuota(
            usedBytes: parseI64(root["usedBytes"]),
            quotaBytes: max(1, parseI64(root["quotaBytes"], fallback: 524_288_000)),
            itemCount: Int(parseI64(root["itemCount"])),
            trashCount: Int(parseI64(root["trashCount"]))
        ))
    }

    public static func parseListResponse(
        data: Data,
        statusCode: Int = 200,
        requestedFolder: String = "/"
    ) -> Result<OneIdVaultListResult, CloudDriveApiError> {
        guard (200...299).contains(statusCode) else {
            return .failure(CloudDriveApiError(
                code: "HTTP_\(statusCode)",
                message: extractSafeHttpErrorMessage(data: data, statusCode: statusCode, fallbackContext: "读取云空间列表")
            ))
        }
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析云空间文件列表"))
        }
        if let ok = root["ok"] as? Bool, !ok {
            let msg = (root["error"] as? String) ?? "读取云空间文件列表失败"
            return .failure(CloudDriveApiError(code: "API_ERR", message: msg))
        }
        let curFolder = normalizeFolderPath((root["folder"] as? String) ?? requestedFolder)
        var folders: [String] = []
        if let rawFolders = root["folders"] as? [Any] {
            for f in rawFolders {
                if let fs = f as? String {
                    let trimmed = fs.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !trimmed.isEmpty else { continue }
                    let nf = normalizeFolderPath(trimmed.hasPrefix("/") ? trimmed : "\(curFolder)/\(trimmed)")
                    if nf != "/" && !folders.contains(nf) { folders.append(nf) }
                } else if let fd = f as? [String: Any], let p = (fd["folderPath"] as? String) ?? (fd["path"] as? String) ?? (fd["name"] as? String) {
                    let nf = normalizeFolderPath(p.hasPrefix("/") ? p : "\(curFolder)/\(p)")
                    if nf != "/" && !folders.contains(nf) { folders.append(nf) }
                }
            }
        }

        var items: [OneIdVaultItem] = []
        if let rawItems = root["items"] as? [[String: Any]] {
            for obj in rawItems {
                let id = ((obj["id"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                let name = ((obj["name"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                guard !id.isEmpty, !name.isEmpty else { continue }
                let folderPath = normalizeFolderPath((obj["folderPath"] as? String) ?? curFolder)
                let mime = (obj["mimeType"] as? String) ?? "application/octet-stream"
                let size = parseI64(obj["sizeBytes"])
                let sha = (obj["sha256"] as? String) ?? ""
                let updated = parseI64(obj["updatedAt"])
                let trashedRaw = parseI64(obj["trashedAt"])
                items.append(OneIdVaultItem(
                    id: id,
                    name: name,
                    folderPath: folderPath,
                    mimeType: mime,
                    sizeBytes: size,
                    sha256: sha,
                    updatedAtMs: updated,
                    trashedAtMs: trashedRaw > 0 ? trashedRaw : nil
                ))
            }
        }
        return .success(OneIdVaultListResult(currentFolder: curFolder, folders: folders.sorted(), items: items))
    }

    private static func sanitizeBase(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if trimmed.isEmpty { return defaultGatewayBaseURL }
        guard let url = URL(string: trimmed),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http",
              url.host != nil else {
            return defaultGatewayBaseURL
        }
        return trimmed
    }

    private static func parseI64(_ raw: Any?, fallback: Int64 = 0) -> Int64 {
        if let v = raw as? Int64 { return v }
        if let v = raw as? Int { return Int64(v) }
        if let v = raw as? NSNumber { return v.int64Value }
        if let s = raw as? String, let v = Int64(s) { return v }
        return fallback
    }
}
