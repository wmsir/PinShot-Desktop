import AuthenticationServices
import AVFoundation
import CoreMedia
import CoreVideo
import Foundation
import PDFKit
import PhotosUI
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

// MARK: - 1. Native Engines for Scanner Ultimate Suite

enum DocUltimateNativeEngine {
    private static let oneIdSessionKeychainKey = "pinshot_oneid_vault_session_v1"

    // MARK: 1A. Persistent Exam Mistake Bank (错题本) & 1-Click Re-Composed Practice Exam A4 PDF

    private static var mistakeBankDir: URL {
        let base = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        let dir = base
            .appendingPathComponent("PinShotStudio", isDirectory: true)
            .appendingPathComponent("mistake_bank", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private static var mistakeIndexURL: URL {
        mistakeBankDir.appendingPathComponent("index.json")
    }

    static func loadMistakeBank() -> [MistakeBankItem] {
        guard let data = try? Data(contentsOf: mistakeIndexURL),
              let decoded = try? JSONDecoder().decode([MistakeBankItem].self, from: data) else {
            return []
        }
        return decoded
    }

    static func saveMistakeBank(_ items: [MistakeBankItem]) {
        let enc = JSONEncoder()
        enc.outputFormatting = [.prettyPrinted]
        if let data = try? enc.encode(items) {
            try? data.write(to: mistakeIndexURL, options: .atomic)
        }
    }

    static func loadMistakeCropImage(for item: MistakeBankItem) -> UIImage? {
        let url = mistakeBankDir.appendingPathComponent(item.croppedImageFileName)
        return UIImage(contentsOfFile: url.path)
    }

    static func segmentAndSaveExamQuestions(
        pageImage: UIImage,
        paperTitle: String,
        eraseHandwriting: Bool
    ) async -> Result<([SegmentedExamQuestion], [MistakeBankItem]), Error> {
        let norm = StudioImageEngine.normalizeOrientation(pageImage, maxDimension: 2200)
        let ocrRes = await DocScannerNativeEngine.recognizeStructuredOcr(image: norm)
        switch ocrRes {
        case .failure(let err):
            return .failure(err)
        case .success(let ocr):
            var questions = ExamQuestionSegmenter.segmentQuestions(lines: ocr.lines)
            if questions.isEmpty && !ocr.formattedText.isEmpty {
                questions = [SegmentedExamQuestion(
                    questionLabel: "第 1 题",
                    stemText: ocr.formattedText,
                    subject: MistakeSubject.inferSubject(from: ocr.formattedText),
                    normLeft: 0.03,
                    normTop: 0.03,
                    normRight: 0.97,
                    normBottom: 0.97
                )]
            }
            guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else {
                return .failure(DocScannerNativeEngine.makeError(501, "无法读取试卷图像像素"))
            }

            var existing = loadMistakeBank()
            var created: [MistakeBankItem] = []
            let nowMs = Int64(Date().timeIntervalSince1970 * 1000.0)

            for (idx, q) in questions.enumerated() {
                let cleaned = ExamQuestionSegmenter.cropAndCleanQuestionRgba(
                    pageRgba: rgba,
                    pageWidth: w,
                    pageHeight: h,
                    question: q,
                    eraseHandwriting: eraseHandwriting
                )
                guard let cropImg = StudioImageEngine.image(fromRgba: cleaned.rgba, width: cleaned.width, height: cleaned.height),
                      let png = cropImg.pngData() else {
                    continue
                }
                let fileId = "q_\(nowMs)_\(idx + 1)_\(UUID().uuidString.prefix(5)).png"
                let fileURL = mistakeBankDir.appendingPathComponent(fileId)
                try? png.write(to: fileURL, options: .atomic)

                let item = MistakeBankItem(
                    subject: q.subject,
                    questionLabel: q.questionLabel,
                    stemText: q.stemText,
                    userNote: "",
                    answerKeyText: "",
                    croppedImageFileName: fileId,
                    sourcePaperTitle: paperTitle.isEmpty ? "试卷拆题" : paperTitle,
                    masteryLevel: 0,
                    createdAtMs: nowMs + Int64(idx)
                )
                created.append(item)
            }
            existing.insert(contentsOf: created, at: 0)
            saveMistakeBank(existing)
            return .success((questions, created))
        }
    }

    static func deleteMistakeBankItem(id: String) -> [MistakeBankItem] {
        var all = loadMistakeBank()
        if let hit = all.first(where: { $0.id == id }) {
            let fileURL = mistakeBankDir.appendingPathComponent(hit.croppedImageFileName)
            try? FileManager.default.removeItem(at: fileURL)
        }
        all.removeAll { $0.id == id }
        saveMistakeBank(all)
        return all
    }

    static func composePracticeExamA4Pdf(
        items: [MistakeBankItem],
        config: MistakePracticePaperConfig
    ) -> Data {
        let pageRect = CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
        let loadedImages: [UIImage?] = items.map { loadMistakeCropImage(for: $0) }
        let sizes: [(widthPx: Int, heightPx: Int)] = loadedImages.map { img in
            if let img {
                return (max(1, Int(img.size.width)), max(1, Int(img.size.height)))
            }
            return (800, 140)
        }
        let plannedPages = ExamQuestionSegmenter.planPracticeExamA4Pages(itemImageSizes: sizes, config: config)
        let renderer = UIGraphicsPDFRenderer(bounds: pageRect)

        return renderer.pdfData { ctx in
            let cg = ctx.cgContext
            let marginX: CGFloat = 40.0
            let contentW = pageRect.width - marginX * 2.0

            for page in plannedPages {
                ctx.beginPage()
                UIColor.white.setFill()
                cg.fill(pageRect)

                if page.isFirstQuestionPage {
                    let titlePara = NSMutableParagraphStyle()
                    titlePara.alignment = .center
                    let titleAttrs: [NSAttributedString.Key: Any] = [
                        .font: UIFont.boldSystemFont(ofSize: 18.0),
                        .foregroundColor: UIColor(red: 0.06, green: 0.10, blue: 0.20, alpha: 1.0),
                        .paragraphStyle: titlePara
                    ]
                    let cleanTitle = config.paperTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                        ? "错题巩固组卷练习"
                        : config.paperTitle
                    (cleanTitle as NSString).draw(
                        in: CGRect(x: marginX, y: 36.0, width: contentW, height: 24.0),
                        withAttributes: titleAttrs
                    )

                    if config.showStudentInfoLine {
                        let infoAttrs: [NSAttributedString.Key: Any] = [
                            .font: UIFont.systemFont(ofSize: 10.5),
                            .foregroundColor: UIColor.darkGray,
                            .paragraphStyle: titlePara
                        ]
                        let subLine = "\(config.subjectSubtitle)    姓名：__________    日期：__________    得分：__________"
                        (subLine as NSString).draw(
                            in: CGRect(x: marginX, y: 64.0, width: contentW, height: 16.0),
                            withAttributes: infoAttrs
                        )
                        UIColor(white: 0.78, alpha: 1.0).setStroke()
                        let sep = UIBezierPath()
                        sep.lineWidth = 0.8
                        sep.move(to: CGPoint(x: marginX, y: 84.0))
                        sep.addLine(to: CGPoint(x: pageRect.width - marginX, y: 84.0))
                        sep.stroke()
                    }
                }

                for pl in page.placements where pl.itemIndex < items.count {
                    let item = items[pl.itemIndex]
                    let qHeader = "第 \(pl.displayNumber) 题  [\(item.subject.label)]  （来源：\(item.sourcePaperTitle)）"
                    let hAttrs: [NSAttributedString.Key: Any] = [
                        .font: UIFont.boldSystemFont(ofSize: 11.0),
                        .foregroundColor: UIColor(red: 0.10, green: 0.24, blue: 0.56, alpha: 1.0)
                    ]
                    (qHeader as NSString).draw(
                        at: CGPoint(x: CGFloat(pl.imageXPt), y: CGFloat(pl.headerYPt)),
                        withAttributes: hAttrs
                    )

                    let imgRect = CGRect(
                        x: CGFloat(pl.imageXPt),
                        y: CGFloat(pl.imageYPt),
                        width: CGFloat(pl.imageWidthPt),
                        height: CGFloat(pl.imageHeightPt)
                    )
                    if let qImg = loadedImages[pl.itemIndex] {
                        qImg.draw(in: imgRect)
                    } else {
                        let stemAttrs: [NSAttributedString.Key: Any] = [
                            .font: UIFont.systemFont(ofSize: 10.5),
                            .foregroundColor: UIColor.black
                        ]
                        (item.stemText as NSString).draw(in: imgRect, withAttributes: stemAttrs)
                    }

                    // Dotted answer space lines
                    let ansTop = CGFloat(pl.answerBoxYPt)
                    let ansH = CGFloat(pl.answerBoxHeightPt)
                    UIColor(white: 0.84, alpha: 1.0).setStroke()
                    var lineY = ansTop + 22.0
                    while lineY <= ansTop + ansH - 6.0 {
                        let rule = UIBezierPath()
                        rule.lineWidth = 0.5
                        let dashes: [CGFloat] = [3.0, 3.0]
                        rule.setLineDash(dashes, count: 2, phase: 0)
                        rule.move(to: CGPoint(x: marginX, y: lineY))
                        rule.addLine(to: CGPoint(x: pageRect.width - marginX, y: lineY))
                        rule.stroke()
                        lineY += 22.0
                    }
                }

                // Footer page number
                let fPara = NSMutableParagraphStyle()
                fPara.alignment = .center
                ("第 \(page.pageNumber) 页 · 共 \(items.count) 题" as NSString).draw(
                    in: CGRect(x: marginX, y: pageRect.height - 28.0, width: contentW, height: 14.0),
                    withAttributes: [
                        .font: UIFont.systemFont(ofSize: 9.0),
                        .foregroundColor: UIColor.gray,
                        .paragraphStyle: fPara
                    ]
                )
            }

            // Optional End-of-Paper Notes & Answer Key Appendix
            let notedItems = items.enumerated().filter {
                !$0.element.userNote.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                    || !$0.element.answerKeyText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            }
            if config.includeNotesAndAnswersAtEnd && !notedItems.isEmpty {
                ctx.beginPage()
                UIColor.white.setFill()
                cg.fill(pageRect)
                ("参考答案与错因归纳附录" as NSString).draw(
                    at: CGPoint(x: marginX, y: 40.0),
                    withAttributes: [
                        .font: UIFont.boldSystemFont(ofSize: 15.0),
                        .foregroundColor: UIColor(red: 0.08, green: 0.14, blue: 0.28, alpha: 1.0)
                    ]
                )
                var y: CGFloat = 70.0
                for (origIdx, it) in notedItems {
                    if y > pageRect.height - 90.0 {
                        ctx.beginPage()
                        UIColor.white.setFill()
                        cg.fill(pageRect)
                        y = 44.0
                    }
                    let text = "第 \(origIdx + 1) 题：答案：\(it.answerKeyText.isEmpty ? "（未填）" : it.answerKeyText)  ｜  错因笔记：\(it.userNote.isEmpty ? "（无）" : it.userNote)"
                    let attrs: [NSAttributedString.Key: Any] = [
                        .font: UIFont.systemFont(ofSize: 10.5),
                        .foregroundColor: UIColor.darkGray
                    ]
                    let box = (text as NSString).boundingRect(
                        with: CGSize(width: contentW, height: 240.0),
                        options: [.usesLineFragmentOrigin],
                        attributes: attrs,
                        context: nil
                    )
                    let h = ceil(box.height) + 10.0
                    (text as NSString).draw(in: CGRect(x: marginX, y: y, width: contentW, height: h), withAttributes: attrs)
                    y += h
                }
            }
        }
    }

    // MARK: 1B. Screen Moiré Suppression & Dual-Shot Laminated ID Anti-Glare Fusion

    static func suppressScreenMoire(image: UIImage, strength: Double = 0.78) -> UIImage {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 2000)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return norm }
        let out = DocUltimateImageFilters.suppressScreenMoireRgba(rgba: rgba, width: w, height: h, strength: strength)
        return StudioImageEngine.image(fromRgba: out, width: w, height: h) ?? norm
    }

    static func fuseAntiGlareDualShots(shotA: UIImage, shotB: UIImage) -> (image: UIImage, healedPixels: Int) {
        let normA = StudioImageEngine.normalizeOrientation(shotA, maxDimension: 1800)
        let normB = StudioImageEngine.normalizeOrientation(shotB, maxDimension: 1800)
        guard let (rgbaA, wA, hA) = StudioImageEngine.rgbaData(from: normA),
              let (rgbaB, wB, hB) = StudioImageEngine.rgbaData(from: normB) else {
            return (normA, 0)
        }
        let res = DocUltimateImageFilters.fuseDualShotAntiGlareRgba(
            shotARgba: rgbaA,
            widthA: wA,
            heightA: hA,
            shotBRgba: rgbaB,
            widthB: wB,
            heightB: hB
        )
        let img = StudioImageEngine.image(fromRgba: res.rgba, width: res.width, height: res.height) ?? normA
        return (img, res.healedPixelCount)
    }

    // MARK: 1C. Multi-Page PDF Full-Document Layout Translation & Side-by-Side Bilingual PDF

    static func extractTranslatablePdfBlocks(url: URL, maxPages: Int = 25) async -> [PdfTranslatableBlock] {
        let accessed = url.startAccessingSecurityScopedResource()
        let rawData = try? Data(contentsOf: url)
        let pdfDoc = PDFDocument(url: url)
        if accessed { url.stopAccessingSecurityScopedResource() }

        guard let doc = pdfDoc, doc.pageCount > 0 else { return [] }
        let limit = min(doc.pageCount, max(1, maxPages))
        let nativePages = rawData.map { NativePdfStreamExtractor.extractStyledPages(pdfData: $0) } ?? []

        var allBlocks: [PdfTranslatableBlock] = []

        for pIdx in 0..<limit {
            if pIdx < nativePages.count && nativePages[pIdx].hasNativeGlyphStream {
                let np = nativePages[pIdx]
                let sortedRuns = np.runs.sorted {
                    abs($0.yTopPt - $1.yTopPt) <= 4.0 ? ($0.xPt < $1.xPt) : ($0.yTopPt < $1.yTopPt)
                }
                var lines: [[NativePdfStyledTextRun]] = []
                for r in sortedRuns {
                    if let lIdx = lines.indices.last, abs(r.yTopPt - lines[lIdx][0].yTopPt) <= max(5.0, r.fontSizePt * 0.55) {
                        lines[lIdx].append(r)
                    } else {
                        lines.append([r])
                    }
                }
                for line in lines {
                    let text = line.sorted { $0.xPt < $1.xPt }.map(\.text).joined(separator: " ").trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !text.isEmpty else { continue }
                    let minX = line.map(\.xPt).min() ?? 36.0
                    let maxX = line.map { $0.xPt + $0.widthPt }.max() ?? (np.widthPt - 36.0)
                    let minY = line.map(\.yTopPt).min() ?? 36.0
                    let fPt = line.map(\.fontSizePt).max() ?? 11.0
                    allBlocks.append(PdfTranslatableBlock(
                        pageIndex: pIdx,
                        normX: minX / np.widthPt,
                        normY: minY / np.heightPt,
                        normW: max(0.08, (maxX - minX) / np.widthPt),
                        normH: max(0.02, (fPt * 1.45) / np.heightPt),
                        fontSizePt: fPt,
                        sourceText: text
                    ))
                }
                continue
            }

            // Fallback: PDFKit page text or Vision OCR on rendered page image
            if let page = doc.page(at: pIdx) {
                let embeddedStr = (page.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                if !embeddedStr.isEmpty {
                    let paras = embeddedStr.components(separatedBy: .newlines)
                        .map { $0.trimmingCharacters(in: .whitespaces) }
                        .filter { !$0.isEmpty }
                    let stepY = 0.84 / Double(max(1, paras.count))
                    for (k, para) in paras.enumerated() {
                        allBlocks.append(PdfTranslatableBlock(
                            pageIndex: pIdx,
                            normX: 0.07,
                            normY: 0.08 + Double(k) * stepY,
                            normW: 0.86,
                            normH: max(0.025, stepY * 0.90),
                            fontSizePt: 11.0,
                            sourceText: para
                        ))
                    }
                } else {
                    let rendered = DocScannerNativeEngine.renderPdfPages(url: url, maxPages: pIdx + 1, maxEdge: 1400)
                    if pIdx < rendered.count,
                       case .success(let ocr) = await DocScannerNativeEngine.recognizeStructuredOcr(image: rendered[pIdx]) {
                        for box in ocr.lines {
                            allBlocks.append(PdfTranslatableBlock(
                                pageIndex: pIdx,
                                normX: box.left,
                                normY: box.top,
                                normW: max(0.05, box.right - box.left),
                                normH: max(0.02, box.bottom - box.top),
                                fontSizePt: 10.5,
                                sourceText: box.text
                            ))
                        }
                    }
                }
            }
        }
        return allBlocks
    }

    static func exportBilingualTranslatedPdf(
        sourceURL: URL,
        blocks: [PdfTranslatableBlock],
        mode: PdfBilingualExportMode
    ) -> Result<Data, Error> {
        let accessed = sourceURL.startAccessingSecurityScopedResource()
        defer { if accessed { sourceURL.stopAccessingSecurityScopedResource() } }

        guard let srcDoc = PDFDocument(url: sourceURL), srcDoc.pageCount > 0 else {
            return .failure(DocScannerNativeEngine.makeError(510, "无法读取源 PDF 文件"))
        }

        var blocksByPage: [Int: [PdfTranslatableBlock]] = [:]
        for b in blocks {
            blocksByPage[b.pageIndex, default: []].append(b)
        }

        let defaultBounds = CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
        let renderer = UIGraphicsPDFRenderer(bounds: defaultBounds)
        let pdfData = renderer.pdfData { ctx in
            let cg = ctx.cgContext
            for pIdx in 0..<srcDoc.pageCount {
                guard let page = srcDoc.page(at: pIdx) else { continue }
                let media = page.bounds(for: .mediaBox)
                let rot = ((page.rotation % 360) + 360) % 360
                let swap = (rot == 90 || rot == 270)
                let pw = max(72.0, swap ? media.height : media.width)
                let ph = max(72.0, swap ? media.width : media.height)
                let pageBlocks = blocksByPage[pIdx] ?? []

                if mode == .inPlaceOverlay {
                    let rect = CGRect(x: 0, y: 0, width: pw, height: ph)
                    ctx.beginPage(withBounds: rect, pageInfo: [:])
                    UIColor.white.setFill()
                    cg.fill(rect)

                    drawVectorPdfPage(page, dispW: pw, dispH: ph, originX: 0, cg: cg)
                    drawTranslatedBlocksOverlay(pageBlocks, originX: 0, pageW: pw, pageH: ph, coverBackground: true)
                } else {
                    let spread = PdfFullTranslationPlanner.computeSideBySideSpreadSizes(
                        pageWidthPt: Double(pw),
                        pageHeightPt: Double(ph),
                        gutterPt: 18.0
                    )
                    let spreadRect = CGRect(x: 0, y: 0, width: spread.spreadWidthPt, height: spread.spreadHeightPt)
                    ctx.beginPage(withBounds: spreadRect, pageInfo: [:])
                    UIColor.white.setFill()
                    cg.fill(spreadRect)

                    // Left column: crisp original vector page
                    drawVectorPdfPage(page, dispW: pw, dispH: ph, originX: CGFloat(spread.leftOriginX), cg: cg)

                    // Center divider line
                    UIColor(red: 0.80, green: 0.85, blue: 0.92, alpha: 1.0).setStroke()
                    let div = UIBezierPath()
                    div.lineWidth = 1.0
                    div.move(to: CGPoint(x: CGFloat(spread.dividerX), y: 16.0))
                    div.addLine(to: CGPoint(x: CGFloat(spread.dividerX), y: ph - 16.0))
                    div.stroke()

                    // Right column: layout-aligned translated page
                    drawVectorPdfPage(page, dispW: pw, dispH: ph, originX: CGFloat(spread.rightOriginX), cg: cg)
                    drawTranslatedBlocksOverlay(
                        pageBlocks,
                        originX: CGFloat(spread.rightOriginX),
                        pageW: pw,
                        pageH: ph,
                        coverBackground: true
                    )
                }
            }
        }
        return .success(pdfData)
    }

    private static func drawVectorPdfPage(_ page: PDFPage, dispW: CGFloat, dispH: CGFloat, originX: CGFloat, cg: CGContext) {
        cg.saveGState()
        cg.translateBy(x: originX, y: dispH)
        cg.scaleBy(x: 1.0, y: -1.0)
        cg.concatenate(page.transform(for: .mediaBox))
        page.draw(with: .mediaBox, to: cg)
        cg.restoreGState()
    }

    private static func drawTranslatedBlocksOverlay(
        _ blocks: [PdfTranslatableBlock],
        originX: CGFloat,
        pageW: CGFloat,
        pageH: CGFloat,
        coverBackground: Bool
    ) {
        for blk in blocks {
            let text = blk.translatedText.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !text.isEmpty else { continue }
            let dst = CGRect(
                x: originX + CGFloat(blk.normX) * pageW,
                y: CGFloat(blk.normY) * pageH,
                width: max(24.0, CGFloat(blk.normW) * pageW),
                height: max(12.0, CGFloat(blk.normH) * pageH)
            )
            if coverBackground {
                UIColor(white: 1.0, alpha: 0.96).setFill()
                UIBezierPath(roundedRect: dst.insetBy(dx: -1.5, dy: -1.0), cornerRadius: 2).fill()
            }
            let fitPt = max(7.5, min(CGFloat(blk.fontSizePt), dst.height * 0.78))
            let attrs: [NSAttributedString.Key: Any] = [
                .font: UIFont.systemFont(ofSize: fitPt, weight: .regular),
                .foregroundColor: UIColor(red: 0.06, green: 0.11, blue: 0.22, alpha: 1.0)
            ]
            (text as NSString).draw(in: dst, withAttributes: attrs)
        }
    }

    // MARK: 1D. Multi-Page Contract Straddle Seal (骑缝章) + PDFKit AcroForm Inspector & Filler

    static func exportContractWithStraddleSeal(
        sourceURL: URL,
        sealConfig: OfficialSealConfig,
        sealDiameterPt: Double = 119.05,
        verticalCenterRatio: Double = 0.50,
        includeTamperDigestFooter: Bool = true
    ) -> Result<(pdfData: Data, sha256Hex: String, pageCount: Int), Error> {
        let accessed = sourceURL.startAccessingSecurityScopedResource()
        defer { if accessed { sourceURL.stopAccessingSecurityScopedResource() } }

        guard let srcDoc = PDFDocument(url: sourceURL), srcDoc.pageCount > 0 else {
            return .failure(DocScannerNativeEngine.makeError(520, "无法读取待盖骑缝章的 PDF 合同"))
        }

        var pageDims: [(width: Double, height: Double)] = []
        for idx in 0..<srcDoc.pageCount {
            guard let p = srcDoc.page(at: idx) else { continue }
            let box = p.bounds(for: .mediaBox)
            let rot = ((p.rotation % 360) + 360) % 360
            let swap = (rot == 90 || rot == 270)
            pageDims.append((
                width: Double(max(72.0, swap ? box.height : box.width)),
                height: Double(max(72.0, swap ? box.width : box.height))
            ))
        }
        let slices = ContractStraddleSealCore.computeStraddleSlices(
            pageSizesPt: pageDims,
            sealDiameterPt: sealDiameterPt,
            verticalCenterRatio: verticalCenterRatio
        )

        let sourceRaw = (try? Data(contentsOf: sourceURL)) ?? Data()
        let df = DateFormatter()
        df.locale = Locale(identifier: "en_US_POSIX")
        df.dateFormat = "yyyy-MM-dd HH:mm:ss"
        let preDigest = PdfAcroFormCore.computeTamperEvidentSealDigest(
            pdfData: sourceRaw,
            signerTitle: sealConfig.topArcText,
            filledFieldCount: 0,
            dateText: df.string(from: Date())
        )

        let renderer = UIGraphicsPDFRenderer(bounds: CGRect(x: 0, y: 0, width: 595.28, height: 841.89))
        let outData = renderer.pdfData { ctx in
            let cg = ctx.cgContext
            for (idx, slice) in slices.enumerated() where idx < srcDoc.pageCount {
                guard let page = srcDoc.page(at: idx) else { continue }
                let pw = CGFloat(pageDims[idx].width)
                let ph = CGFloat(pageDims[idx].height)
                let pageRect = CGRect(x: 0, y: 0, width: pw, height: ph)

                ctx.beginPage(withBounds: pageRect, pageInfo: [:])
                UIColor.white.setFill()
                cg.fill(pageRect)
                drawVectorPdfPage(page, dispW: pw, dispH: ph, originX: 0, cg: cg)

                // Clip to this page's right-margin straddle strip and draw the shifted full vector seal!
                let clipStrip = CGRect(
                    x: CGFloat(slice.stampXPt),
                    y: CGFloat(slice.stampYPt),
                    width: CGFloat(slice.stampWidthPt),
                    height: CGFloat(slice.stampHeightPt)
                )
                let fullSealDiameter = CGFloat(sealDiameterPt)
                let fullSealOriginX = clipStrip.minX - CGFloat(slice.normSliceStartX) * fullSealDiameter
                let fullSealRect = CGRect(
                    x: fullSealOriginX,
                    y: clipStrip.minY,
                    width: fullSealDiameter,
                    height: fullSealDiameter
                )

                cg.saveGState()
                cg.clip(to: clipStrip)
                DocScannerNativeEngine.drawOfficialSeal(config: sealConfig, in: fullSealRect, cg: cg)
                cg.restoreGState()

                if includeTamperDigestFooter && idx == slices.count - 1 {
                    (preDigest.verificationFooter as NSString).draw(
                        in: CGRect(x: 24.0, y: ph - 18.0, width: pw - 48.0, height: 14.0),
                        withAttributes: [
                            .font: UIFont.monospacedSystemFont(ofSize: 7.5, weight: .regular),
                            .foregroundColor: UIColor(red: 0.45, green: 0.14, blue: 0.14, alpha: 0.85)
                        ]
                    )
                }
            }
        }

        let finalSha = CloudOAuthPkceCodec.sha256Data(outData).map { String(format: "%02x", $0) }.joined()
        return .success((outData, finalSha, slices.count))
    }

    static func inspectPdfAcroFormFields(url: URL) -> [PdfAcroFormFieldRecord] {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }

        var results: [PdfAcroFormFieldRecord] = []
        if let doc = PDFDocument(url: url) {
            for pIdx in 0..<doc.pageCount {
                guard let page = doc.page(at: pIdx) else { continue }
                for (aIdx, annot) in page.annotations.enumerated() where annot.type == PDFAnnotationSubtype.widget.rawValue {
                    let kind: PdfAcroFormFieldKind
                    if annot.widgetFieldType == .button {
                        kind = .checkbox
                    } else if annot.widgetFieldType == .choice {
                        kind = .choice
                    } else {
                        kind = .text
                    }
                    let b = annot.bounds
                    let checked = (kind == .checkbox) && (annot.buttonWidgetState == .onState)
                    let name = (annot.fieldName?.trimmingCharacters(in: .whitespacesAndNewlines)).flatMap { $0.isEmpty ? nil : $0 }
                        ?? "表单项_P\(pIdx + 1)_\(aIdx + 1)"
                    results.append(PdfAcroFormFieldRecord(
                        id: "pdfkit_p\(pIdx)_a\(aIdx)",
                        objectNumber: 0,
                        fieldName: name,
                        kind: kind,
                        pageIndex: pIdx,
                        rectXPt: Double(b.minX),
                        rectYPt: Double(b.minY),
                        rectWidthPt: Double(max(8.0, b.width)),
                        rectHeightPt: Double(max(8.0, b.height)),
                        textValue: annot.widgetStringValue ?? "",
                        isChecked: checked,
                        options: annot.choices ?? [],
                        isReadOnly: annot.isReadOnly
                    ))
                }
            }
        }
        if results.isEmpty, let raw = try? Data(contentsOf: url) {
            results = PdfAcroFormCore.inspectAcroFormFields(pdfData: raw)
        }
        return results
    }

    static func fillAndExportPdfAcroForm(
        sourceURL: URL,
        fields: [PdfAcroFormFieldRecord],
        includeTamperDigest: Bool,
        signerName: String
    ) -> Result<(pdfData: Data, sha256Hex: String), Error> {
        let accessed = sourceURL.startAccessingSecurityScopedResource()
        defer { if accessed { sourceURL.stopAccessingSecurityScopedResource() } }

        guard let doc = PDFDocument(url: sourceURL), doc.pageCount > 0 else {
            return .failure(DocScannerNativeEngine.makeError(525, "无法读取 PDF 表单文档"))
        }

        var fieldsByPage: [Int: [PdfAcroFormFieldRecord]] = [:]
        for f in fields {
            fieldsByPage[f.pageIndex, default: []].append(f)
        }

        // Update PDFKit widget annotations first
        for pIdx in 0..<doc.pageCount {
            guard let page = doc.page(at: pIdx) else { continue }
            let pFields = fieldsByPage[pIdx] ?? []
            for annot in page.annotations where annot.type == PDFAnnotationSubtype.widget.rawValue {
                if let match = pFields.first(where: {
                    $0.fieldName == annot.fieldName
                        || (abs($0.rectXPt - Double(annot.bounds.minX)) < 2.0 && abs($0.rectYPt - Double(annot.bounds.minY)) < 2.0)
                }) {
                    if match.kind == .checkbox {
                        annot.buttonWidgetState = match.isChecked ? .onState : .offState
                        annot.widgetStringValue = match.isChecked ? "Yes" : "Off"
                    } else {
                        annot.widgetStringValue = match.textValue
                    }
                }
            }
        }

        let df = DateFormatter()
        df.locale = Locale(identifier: "en_US_POSIX")
        df.dateFormat = "yyyy-MM-dd HH:mm:ss"
        let rawSource = (try? Data(contentsOf: sourceURL)) ?? Data()
        let digestMeta = PdfAcroFormCore.computeTamperEvidentSealDigest(
            pdfData: rawSource,
            signerTitle: signerName,
            filledFieldCount: fields.count,
            dateText: df.string(from: Date())
        )

        // Stamp crisp CJK glyphs & checkmarks onto exact field coordinates so every external viewer renders identically
        let renderer = UIGraphicsPDFRenderer(bounds: CGRect(x: 0, y: 0, width: 595.28, height: 841.89))
        let outData = renderer.pdfData { ctx in
            let cg = ctx.cgContext
            for pIdx in 0..<doc.pageCount {
                guard let page = doc.page(at: pIdx) else { continue }
                let media = page.bounds(for: .mediaBox)
                let pw = max(72.0, media.width)
                let ph = max(72.0, media.height)
                let pageRect = CGRect(x: 0, y: 0, width: pw, height: ph)

                ctx.beginPage(withBounds: pageRect, pageInfo: [:])
                UIColor.white.setFill()
                cg.fill(pageRect)
                drawVectorPdfPage(page, dispW: pw, dispH: ph, originX: 0, cg: cg)

                for fld in (fieldsByPage[pIdx] ?? []) {
                    let uiTopY = ph - CGFloat(fld.rectYPt) - CGFloat(fld.rectHeightPt)
                    let dst = CGRect(
                        x: CGFloat(fld.rectXPt),
                        y: uiTopY,
                        width: CGFloat(fld.rectWidthPt),
                        height: CGFloat(fld.rectHeightPt)
                    )
                    if fld.kind == .checkbox {
                        if fld.isChecked {
                            let fSize = max(9.0, min(18.0, dst.height * 0.82))
                            ("✓" as NSString).draw(
                                in: dst.insetBy(dx: 2, dy: 1),
                                withAttributes: [
                                    .font: UIFont.boldSystemFont(ofSize: fSize),
                                    .foregroundColor: UIColor(red: 0.06, green: 0.12, blue: 0.28, alpha: 1.0)
                                ]
                            )
                        }
                    } else {
                        let val = fld.textValue.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !val.isEmpty {
                            UIColor(white: 1.0, alpha: 0.90).setFill()
                            UIBezierPath(rect: dst.insetBy(dx: 1, dy: 1)).fill()
                            let fSize = max(8.5, min(14.0, dst.height * 0.66))
                            (val as NSString).draw(
                                in: dst.insetBy(dx: 3, dy: 2),
                                withAttributes: [
                                    .font: UIFont.systemFont(ofSize: fSize, weight: .medium),
                                    .foregroundColor: UIColor(red: 0.05, green: 0.09, blue: 0.18, alpha: 1.0)
                                ]
                            )
                        }
                    }
                }

                if includeTamperDigest && pIdx == doc.pageCount - 1 {
                    (digestMeta.verificationFooter as NSString).draw(
                        in: CGRect(x: 24.0, y: ph - 18.0, width: pw - 48.0, height: 14.0),
                        withAttributes: [
                            .font: UIFont.monospacedSystemFont(ofSize: 7.5, weight: .regular),
                            .foregroundColor: UIColor(red: 0.12, green: 0.28, blue: 0.56, alpha: 0.85)
                        ]
                    )
                }
            }
        }
        let finalSha = CloudOAuthPkceCodec.sha256Data(outData).map { String(format: "%02x", $0) }.joined()
        return .success((outData, finalSha))
    }

    // MARK: 1E. Native Electronic PDF Styled Text/Color/Hyperlink/Vector-Table -> Word/Excel/PPT

    static func convertNativePdfHighFidelity(
        url: URL,
        title: String,
        targetFormat: String
    ) async -> Result<(data: Data, summary: String), Error> {
        let accessed = url.startAccessingSecurityScopedResource()
        let rawData = try? Data(contentsOf: url)
        let pdfDoc = PDFDocument(url: url)
        if accessed { url.stopAccessingSecurityScopedResource() }

        guard let pdfBytes = rawData, !pdfBytes.isEmpty else {
            return .failure(DocScannerNativeEngine.makeError(530, "无法读取源 PDF 数据"))
        }

        var pages = NativePdfStreamExtractor.extractStyledPages(pdfData: pdfBytes)
        if pages.isEmpty, let doc = pdfDoc {
            for i in 0..<doc.pageCount {
                let box = doc.page(at: i)?.bounds(for: .mediaBox) ?? CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
                pages.append(NativePdfStyledPage(pageIndex: i, widthPt: Double(box.width), heightPt: Double(box.height)))
            }
        }

        // Enrich with PDFKit hyperlink annotations & attributed string runs, or OCR fallback ONLY on scanned pages
        var nativePageHits = 0
        var ocrFallbackHits = 0

        for idx in pages.indices {
            if let page = pdfDoc?.page(at: idx) {
                let ph = Double(max(72.0, page.bounds(for: .mediaBox).height))
                for annot in page.annotations where annot.type == PDFAnnotationSubtype.link.rawValue {
                    if let urlAct = annot.action as? PDFActionURL, let uStr = urlAct.url?.absoluteString {
                        let b = annot.bounds
                        let lk = NativePdfHyperlinkBox(
                            xPt: Double(b.minX),
                            yTopPt: max(0.0, ph - Double(b.maxY)),
                            widthPt: Double(max(4.0, b.width)),
                            heightPt: Double(max(4.0, b.height)),
                            url: uStr
                        )
                        if !pages[idx].hyperlinks.contains(lk) {
                            pages[idx].hyperlinks.append(lk)
                        }
                    }
                }

                if !pages[idx].hasNativeGlyphStream, let attrStr = page.attributedString, attrStr.length > 0 {
                    let lines = attrStr.string.components(separatedBy: .newlines)
                        .map { $0.trimmingCharacters(in: .whitespaces) }
                        .filter { !$0.isEmpty }
                    var curY = 48.0
                    for line in lines {
                        let hitUrl = pages[idx].hyperlinks.first?.url
                        pages[idx].runs.append(NativePdfStyledTextRun(
                            text: line,
                            xPt: 44.0,
                            yTopPt: curY,
                            widthPt: Double(line.count) * 10.5,
                            fontSizePt: 11.5,
                            bold: curY < 60.0 && line.count <= 36,
                            colorHex: "0F172A",
                            hyperlinkUrl: hitUrl
                        ))
                        curY += 18.0
                    }
                    pages[idx].hasNativeGlyphStream = !pages[idx].runs.isEmpty
                }
            }

            if pages[idx].hasNativeGlyphStream {
                nativePageHits += 1
            } else {
                // Scanned image page -> Vision OCR fallback
                let rendered = DocScannerNativeEngine.renderPdfPages(url: url, maxPages: idx + 1, maxEdge: 1500)
                if idx < rendered.count,
                   case .success(let ocr) = await DocScannerNativeEngine.recognizeStructuredOcr(image: rendered[idx]) {
                    ocrFallbackHits += 1
                    for box in ocr.lines {
                        pages[idx].runs.append(NativePdfStyledTextRun(
                            text: box.text,
                            xPt: box.left * pages[idx].widthPt,
                            yTopPt: box.top * pages[idx].heightPt,
                            widthPt: max(12.0, (box.right - box.left) * pages[idx].widthPt),
                            fontSizePt: max(9.5, min(28.0, (box.bottom - box.top) * pages[idx].heightPt * 0.75))
                        ))
                    }
                    if let tbl = ocr.table, pages[idx].vectorTables.isEmpty {
                        pages[idx].vectorTables = [tbl]
                    }
                }
            }
        }

        let totalRuns = pages.reduce(0) { $0 + $1.runs.count }
        let totalTables = pages.reduce(0) { $0 + $1.vectorTables.count }
        let totalLinks = pages.reduce(0) { $0 + $1.hyperlinks.count }
        let fmt = targetFormat.lowercased()

        let outData: Data
        switch fmt {
        case "xlsx":
            outData = NativePdfStyledOfficeExporter.buildStyledXlsx(sheetName: title, pages: pages)
        case "pptx":
            outData = NativePdfStyledOfficeExporter.buildStyledPptx(title: title, pages: pages)
        default:
            outData = NativePdfStyledOfficeExporter.buildStyledDocx(title: title, pages: pages)
        }
        let summary = "原生流提取 \(nativePageHits) 页\(ocrFallbackHits > 0 ? " + 扫描识别 \(ocrFallbackHits) 页" : "")（\(totalRuns) 段样式文本 · \(totalTables) 张线框表格 · \(totalLinks) 处超链接）"
        return .success((outData, summary))
    }

    // MARK: 1F. Zero-Config Official OneID Personal Cloud Vault Client

    static func loadOneIdSession() -> OneIdSessionProfile {
        let raw = KeychainSecretStore.getSecret(forKey: oneIdSessionKeychainKey)
        guard !raw.isEmpty,
              let data = raw.data(using: .utf8),
              let profile = try? JSONDecoder().decode(OneIdSessionProfile.self, from: data) else {
            return OneIdSessionProfile()
        }
        return profile
    }

    static func saveOneIdSession(_ session: OneIdSessionProfile) {
        if !session.isSignedIn {
            KeychainSecretStore.removeSecret(forKey: oneIdSessionKeychainKey)
            return
        }
        if let data = try? JSONEncoder().encode(session),
           let str = String(data: data, encoding: .utf8) {
            KeychainSecretStore.setSecret(str, forKey: oneIdSessionKeychainKey)
        }
    }

    static func signOutOneIdSession() {
        KeychainSecretStore.removeSecret(forKey: oneIdSessionKeychainKey)
    }

    @MainActor
    static func signInOneIdWithWebPkce() async -> Result<OneIdSessionProfile, Error> {
        let verifier = CloudOAuthPkceCodec.generateCodeVerifier()
        let challenge = CloudOAuthPkceCodec.computeCodeChallengeS256(verifier: verifier)
        let state = UUID().uuidString.replacingOccurrences(of: "-", with: "")
        let redirectUri = CloudOAuthPkceCodec.defaultRedirectUri

        guard let authURL = OneIdPersonalVaultCodec.buildOneIdPkceAuthorizeURL(
            state: state,
            codeChallenge: challenge
        ) else {
            return .failure(DocScannerNativeEngine.makeError(540, "无法构建官方账号登录地址"))
        }

        let presenter = OneIdPkceSessionPresenter()
        let cbRes = await presenter.authorize(url: authURL, callbackScheme: CloudOAuthPkceCodec.defaultCallbackScheme)
        switch cbRes {
        case .failure(let err):
            return .failure(err)
        case .success(let callbackURL):
            switch CloudOAuthPkceCodec.extractAuthorizationCode(from: callbackURL, expectedState: state) {
            case .failure(let apiErr):
                return .failure(apiErr)
            case .success(let code):
                return await exchangeOneIdAuthCode(code: code, redirectUri: redirectUri, codeVerifier: verifier)
            }
        }
    }

    private static func exchangeOneIdAuthCode(
        code: String,
        redirectUri: String,
        codeVerifier: String
    ) async -> Result<OneIdSessionProfile, Error> {
        guard let tokenURL = URL(string: "\(OneIdPersonalVaultCodec.defaultAuthIssuerURL)/token") else {
            return .failure(DocScannerNativeEngine.makeError(541, "官方认证令牌地址无效"))
        }
        let bodyDict: [String: String] = [
            "grant_type": "authorization_code",
            "code": code,
            "client_id": OneIdPersonalVaultCodec.defaultClientId,
            "redirect_uri": redirectUri,
            "code_verifier": codeVerifier
        ]
        var req = URLRequest(url: tokenURL)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: bodyDict)

        do {
            let (data, resp) = try await DocScannerNativeEngine.cloudSession.data(for: req)
            let codeStatus = (resp as? HTTPURLResponse)?.statusCode ?? 0
            guard (200...299).contains(codeStatus) else {
                let msg = OneIdPersonalVaultCodec.extractSafeHttpErrorMessage(data: data, statusCode: codeStatus, fallbackContext: "官方账号登录换取令牌")
                return .failure(DocScannerNativeEngine.makeError(542, msg))
            }
            guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let access = (root["access_token"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !access.isEmpty else {
                return .failure(DocScannerNativeEngine.makeError(543, "认证服务未返回有效访问令牌"))
            }
            let refresh = (root["refresh_token"] as? String) ?? ""
            let expSec = (root["expires_in"] as? Int64) ?? Int64((root["expires_in"] as? Int) ?? 3600)
            let userObj = root["user"] as? [String: Any]
            let profile = OneIdSessionProfile(
                accountId: (userObj?["sub"] as? String) ?? "",
                displayName: (userObj?["name"] as? String) ?? "官方通行证用户",
                email: (userObj?["email"] as? String) ?? "",
                accessToken: access,
                refreshToken: refresh,
                expiresAtMs: Int64(Date().timeIntervalSince1970 * 1000.0) + expSec * 1000
            )
            saveOneIdSession(profile)
            return .success(profile)
        } catch {
            return .failure(DocScannerNativeEngine.makeError(544, "连接官方认证中心失败：\(error.localizedDescription)"))
        }
    }

    static func vaultFetchQuota(session: OneIdSessionProfile) async -> Result<OneIdVaultQuota, Error> {
        guard session.isSignedIn, let url = OneIdPersonalVaultCodec.buildQuotaURL() else {
            return .failure(DocScannerNativeEngine.makeError(550, "请先登录官方账号后再查看云空间配额"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.setValue("Bearer \(CloudDriveOpenApiCodec.normalizeBearerToken(session.accessToken))", forHTTPHeaderField: "Authorization")
        do {
            let (data, resp) = try await DocScannerNativeEngine.cloudSession.data(for: req)
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            return OneIdPersonalVaultCodec.parseQuotaResponse(data: data, statusCode: status).mapError { $0 as Error }
        } catch {
            return .failure(DocScannerNativeEngine.makeError(551, "查询云空间容量失败：\(error.localizedDescription)"))
        }
    }

    static func vaultListFolder(
        session: OneIdSessionProfile,
        folder: String,
        includeTrash: Bool
    ) async -> Result<OneIdVaultListResult, Error> {
        guard session.isSignedIn,
              let url = OneIdPersonalVaultCodec.buildListURL(folder: folder, includeTrash: includeTrash) else {
            return .failure(DocScannerNativeEngine.makeError(552, "请先登录官方账号"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.setValue("Bearer \(CloudDriveOpenApiCodec.normalizeBearerToken(session.accessToken))", forHTTPHeaderField: "Authorization")
        do {
            let (data, resp) = try await DocScannerNativeEngine.cloudSession.data(for: req)
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            return OneIdPersonalVaultCodec.parseListResponse(data: data, statusCode: status, requestedFolder: folder).mapError { $0 as Error }
        } catch {
            return .failure(DocScannerNativeEngine.makeError(553, "读取个人云空间目录失败：\(error.localizedDescription)"))
        }
    }

    static func vaultCreateFolder(session: OneIdSessionProfile, folderPath: String) async -> Result<String, Error> {
        let norm = OneIdPersonalVaultCodec.normalizeFolderPath(folderPath)
        guard session.isSignedIn, let url = OneIdPersonalVaultCodec.buildMkdirURL() else {
            return .failure(DocScannerNativeEngine.makeError(554, "请先登录官方账号"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("Bearer \(CloudDriveOpenApiCodec.normalizeBearerToken(session.accessToken))", forHTTPHeaderField: "Authorization")
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["folderPath": norm, "folder": norm])
        do {
            let (data, resp) = try await DocScannerNativeEngine.cloudSession.data(for: req)
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            guard (200...299).contains(status) else {
                return .failure(DocScannerNativeEngine.makeError(
                    555,
                    OneIdPersonalVaultCodec.extractSafeHttpErrorMessage(data: data, statusCode: status, fallbackContext: "新建云空间文件夹")
                ))
            }
            return .success(norm)
        } catch {
            return .failure(DocScannerNativeEngine.makeError(556, "新建文件夹失败：\(error.localizedDescription)"))
        }
    }

    static func vaultUploadFile(
        session: OneIdSessionProfile,
        folderPath: String,
        fileName: String,
        mimeType: String,
        fileData: Data
    ) async -> Result<Void, Error> {
        guard session.isSignedIn, let url = OneIdPersonalVaultCodec.buildUploadURL() else {
            return .failure(DocScannerNativeEngine.makeError(557, "请先登录官方账号"))
        }
        guard fileData.count <= OneIdPersonalVaultCodec.maxUploadBytes else {
            return .failure(DocScannerNativeEngine.makeError(558, "单个云空间文档上限为 25 MB"))
        }
        let ext = (fileName as NSString).pathExtension.lowercased()
        if !ext.isEmpty && !OneIdPersonalVaultCodec.allowedExtensions.contains(ext) {
            return .failure(DocScannerNativeEngine.makeError(559, "不支持该文件类型上传（支持 PDF / Word / Excel / PPT / 图片 / TXT / VCF）"))
        }
        let payload: [String: Any] = [
            "name": fileName,
            "fileName": fileName,
            "folderPath": OneIdPersonalVaultCodec.normalizeFolderPath(folderPath),
            "mimeType": mimeType,
            "dataBase64": fileData.base64EncodedString()
        ]
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("Bearer \(CloudDriveOpenApiCodec.normalizeBearerToken(session.accessToken))", forHTTPHeaderField: "Authorization")
        req.httpBody = try? JSONSerialization.data(withJSONObject: payload)
        do {
            let (data, resp) = try await DocScannerNativeEngine.cloudSession.data(for: req)
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            guard (200...299).contains(status) else {
                return .failure(DocScannerNativeEngine.makeError(
                    560,
                    OneIdPersonalVaultCodec.extractSafeHttpErrorMessage(data: data, statusCode: status, fallbackContext: "上传文档到个人云空间")
                ))
            }
            return .success(())
        } catch {
            return .failure(DocScannerNativeEngine.makeError(561, "上传个人云空间失败：\(error.localizedDescription)"))
        }
    }

    static func vaultDownloadItem(
        studio: StudioStore,
        session: OneIdSessionProfile,
        item: OneIdVaultItem
    ) async -> Result<URL, Error> {
        guard session.isSignedIn,
              let url = OneIdPersonalVaultCodec.buildItemActionURL(action: "download", itemId: item.id) else {
            return .failure(DocScannerNativeEngine.makeError(562, "下载链接无效或未登录"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.setValue("Bearer \(CloudDriveOpenApiCodec.normalizeBearerToken(session.accessToken))", forHTTPHeaderField: "Authorization")
        do {
            let (data, resp) = try await DocScannerNativeEngine.cloudSession.data(for: req)
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            guard (200...299).contains(status) else {
                return .failure(DocScannerNativeEngine.makeError(
                    563,
                    OneIdPersonalVaultCodec.extractSafeHttpErrorMessage(data: data, statusCode: status, fallbackContext: "下载云空间文档")
                ))
            }
            let safeName = item.name.replacingOccurrences(of: "/", with: "_")
            let localURL = await MainActor.run {
                studio.writeExportFile(data, fileName: safeName)
            }
            return .success(localURL)
        } catch {
            return .failure(DocScannerNativeEngine.makeError(564, "下载云空间文档失败：\(error.localizedDescription)"))
        }
    }

    static func vaultMutateItemState(
        session: OneIdSessionProfile,
        itemId: String,
        action: String
    ) async -> Result<Void, Error> {
        guard session.isSignedIn,
              let url = OneIdPersonalVaultCodec.buildItemActionURL(action: action, itemId: itemId) else {
            return .failure(DocScannerNativeEngine.makeError(565, "操作请求无效或尚未登录"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = (action == "purge") ? "DELETE" : "POST"
        req.setValue("Bearer \(CloudDriveOpenApiCodec.normalizeBearerToken(session.accessToken))", forHTTPHeaderField: "Authorization")
        do {
            let (data, resp) = try await DocScannerNativeEngine.cloudSession.data(for: req)
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            guard (200...299).contains(status) else {
                return .failure(DocScannerNativeEngine.makeError(
                    566,
                    OneIdPersonalVaultCodec.extractSafeHttpErrorMessage(data: data, statusCode: status, fallbackContext: "变更云空间文档状态")
                ))
            }
            return .success(())
        } catch {
            return .failure(DocScannerNativeEngine.makeError(567, "请求失败：\(error.localizedDescription)"))
        }
    }
}

@MainActor
private final class OneIdPkceSessionPresenter: NSObject, ASWebAuthenticationPresentationContextProviding {
    private var activeSession: ASWebAuthenticationSession?

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        if let keyWin = scenes.flatMap(\.windows).first(where: { $0.isKeyWindow }) { return keyWin }
        if let firstScene = scenes.first { return ASPresentationAnchor(windowScene: firstScene) }
        return ASPresentationAnchor()
    }

    func authorize(url: URL, callbackScheme: String) async -> Result<URL, Error> {
        await withCheckedContinuation { cont in
            let lock = NSLock()
            var done = false
            let session = ASWebAuthenticationSession(url: url, callbackURLScheme: callbackScheme) { cb, err in
                lock.lock()
                let fire = !done
                done = true
                lock.unlock()
                guard fire else { return }
                if let cb {
                    cont.resume(returning: .success(cb))
                } else {
                    cont.resume(returning: .failure(DocScannerNativeEngine.makeError(545, err?.localizedDescription ?? "已取消官方账号登录")))
                }
            }
            session.presentationContextProvider = self
            session.prefersEphemeralWebBrowserSession = false
            self.activeSession = session
            if !session.start() {
                lock.lock()
                let fire = !done
                done = true
                lock.unlock()
                if fire {
                    cont.resume(returning: .failure(DocScannerNativeEngine.makeError(546, "无法启动安全网页登录窗口")))
                }
            }
        }
    }
}

// MARK: - 2. Zero-Config Official OneID Personal Cloud Vault Panel (Primary Cloud Card)

struct OfficialOneIdVaultCardView: View {
    @EnvironmentObject private var studio: StudioStore

    let convertedFiles: [ConvertedFileRecord]
    let onShareURL: (URL) -> Void
    let onNotify: (String) -> Void

    @State private var session: OneIdSessionProfile = DocUltimateNativeEngine.loadOneIdSession()
    @State private var quota = OneIdVaultQuota()
    @State private var currentFolder: String = "/"
    @State private var folders: [String] = []
    @State private var items: [OneIdVaultItem] = []
    @State private var showTrash: Bool = false
    @State private var newFolderName: String = ""
    @State private var manualTokenInput: String = ""
    @State private var showTokenInput: Bool = false
    @State private var showFileImporter: Bool = false
    @State private var loading: Bool = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Image(systemName: "checkmark.shield.fill")
                            .foregroundStyle(StudioTheme.success)
                        Text("官方个人云空间（登录即用·免配置）")
                            .font(.subheadline.bold())
                            .foregroundStyle(StudioTheme.textPrimary)
                    }
                    Text("无需申请第三方开放平台密钥，登录官方通行证即享跨端加密文档云归档与回收站保护")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                Spacer()
                if loading {
                    ProgressView().scaleEffect(0.8)
                }
            }

            if !session.isSignedIn {
                notSignedInSection
            } else {
                signedInVaultSection
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .overlay(
            RoundedRectangle(cornerRadius: 14)
                .stroke(StudioTheme.brandPrimary.opacity(0.45), lineWidth: 1)
        )
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .fileImporter(
            isPresented: $showFileImporter,
            allowedContentTypes: [.pdf, .image, .plainText, .data],
            allowsMultipleSelection: false
        ) { res in
            if case .success(let urls) = res, let url = urls.first {
                uploadLocalURL(url)
            }
        }
        .task {
            if session.isSignedIn {
                await refreshVault()
            }
        }
    }

    private var notSignedInSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Button {
                    loading = true
                    Task {
                        let res = await DocUltimateNativeEngine.signInOneIdWithWebPkce()
                        loading = false
                        switch res {
                        case .success(let prof):
                            session = prof
                            onNotify("已登录官方个人云空间：\(prof.displayName)")
                            await refreshVault()
                        case .failure(let err):
                            onNotify(err.localizedDescription)
                        }
                    }
                } label: {
                    Label("一键登录官方通行证", systemImage: "person.crop.circle.badge.checkmark")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)

                Button(showTokenInput ? "收起令牌" : "填入通行证令牌") {
                    showTokenInput.toggle()
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            if showTokenInput {
                HStack(spacing: 6) {
                    SecureField("粘贴官方通行证访问令牌", text: $manualTokenInput)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption2)
                    Button("连接") {
                        let clean = CloudDriveOpenApiCodec.normalizeBearerToken(manualTokenInput)
                        guard !clean.isEmpty else { return }
                        let prof = OneIdSessionProfile(displayName: "官方通行证用户", accessToken: clean)
                        DocUltimateNativeEngine.saveOneIdSession(prof)
                        session = prof
                        manualTokenInput = ""
                        showTokenInput = false
                        Task { await refreshVault() }
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                }
            }
        }
    }

    private var signedInVaultSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            // Quota bar
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text("\(session.displayName.isEmpty ? "官方云空间" : session.displayName) · 已用 \(formatVaultSize(quota.usedBytes)) / \(formatVaultSize(quota.quotaBytes))")
                        .font(.caption2.bold())
                        .foregroundStyle(StudioTheme.brandText)
                    Spacer()
                    Button(showTrash ? "返回文档目录" : "回收站(\(quota.trashCount))") {
                        showTrash.toggle()
                        Task { await refreshVault() }
                    }
                    .font(.caption2)
                    Button("退出", role: .destructive) {
                        DocUltimateNativeEngine.signOutOneIdSession()
                        session = OneIdSessionProfile()
                        items = []
                        folders = []
                        onNotify("已退出官方个人云空间")
                    }
                    .font(.caption2)
                }
                ProgressView(value: quota.usageFraction)
                    .tint(quota.usageFraction > 0.85 ? StudioTheme.danger : StudioTheme.brandPrimary)
            }

            // Folder navigation & mkdir + upload bar
            HStack(spacing: 6) {
                if currentFolder != "/" {
                    Button("上级") {
                        let parent = DocScannerAlgorithms.parentRemoteDir(currentFolder)
                        currentFolder = OneIdPersonalVaultCodec.normalizeFolderPath(parent)
                        Task { await refreshVault() }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }
                Text(showTrash ? "回收站" : currentFolder)
                    .font(.caption2.monospaced())
                    .foregroundStyle(StudioTheme.textPrimary)
                    .lineLimit(1)
                Spacer()
                Button("传文件") { showFileImporter = true }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.mini)
                if let latest = convertedFiles.first {
                    Button("传最新成品") {
                        let u = URL(fileURLWithPath: latest.filePath)
                        uploadLocalURL(u)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }
                Button {
                    Task { await refreshVault() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }

            if !showTrash {
                HStack(spacing: 6) {
                    TextField("新建归档子目录，如 2026合同", text: $newFolderName)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption2)
                    Button("新建目录") {
                        let sub = newFolderName.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !sub.isEmpty else { return }
                        let target = currentFolder == "/" ? "/\(sub)" : "\(currentFolder)/\(sub)"
                        newFolderName = ""
                        Task {
                            if case .success(let created) = await DocUltimateNativeEngine.vaultCreateFolder(session: session, folderPath: target) {
                                currentFolder = created
                                onNotify("已创建云空间目录 \(created)")
                                await refreshVault()
                            }
                        }
                    }
                    .disabled(newFolderName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }

                if !folders.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(folders, id: \.self) { f in
                                Button {
                                    currentFolder = f
                                    Task { await refreshVault() }
                                } label: {
                                    Label((f as NSString).lastPathComponent, systemImage: "folder.fill")
                                        .font(.caption2)
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 4)
                                        .background(StudioTheme.elevated)
                                        .clipShape(Capsule())
                                }
                            }
                        }
                    }
                }
            }

            let visibleItems = items.filter { showTrash ? $0.isTrashed : !$0.isTrashed }
            if visibleItems.isEmpty {
                Text(showTrash ? "回收站为空" : "当前云目录暂无文件，可点击「传文件」或「传最新成品」一键归档。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
                    .padding(.vertical, 4)
            } else {
                ForEach(visibleItems.prefix(20)) { item in
                    HStack(spacing: 8) {
                        Image(systemName: item.isTrashed ? "trash.circle" : "doc.text.fill")
                            .foregroundStyle(item.isTrashed ? StudioTheme.textMuted : StudioTheme.brandText)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(item.name)
                                .font(.caption.bold())
                                .foregroundStyle(StudioTheme.textPrimary)
                                .lineLimit(1)
                            Text("\(item.fileExtension.uppercased()) · \(formatVaultSize(item.sizeBytes))")
                                .font(.system(size: 10))
                                .foregroundStyle(StudioTheme.textMuted)
                        }
                        Spacer()
                        if item.isTrashed {
                            Button("还原") {
                                mutateItem(item, action: "restore", toast: "已从回收站还原 \(item.name)")
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)

                            Button("彻底删除", role: .destructive) {
                                mutateItem(item, action: "purge", toast: "已永久清除 \(item.name)")
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)
                        } else {
                            Button("下载") {
                                downloadItem(item)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)

                            Button("回收站", role: .destructive) {
                                mutateItem(item, action: "trash", toast: "已移入云回收站：\(item.name)")
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)
                        }
                    }
                    .padding(8)
                    .background(StudioTheme.elevated)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                }
            }
        }
    }

    private func refreshVault() async {
        guard session.isSignedIn else { return }
        loading = true
        async let qRes = DocUltimateNativeEngine.vaultFetchQuota(session: session)
        async let lRes = DocUltimateNativeEngine.vaultListFolder(session: session, folder: currentFolder, includeTrash: showTrash)
        let (q, l) = await (qRes, lRes)
        loading = false
        if case .success(let qVal) = q { quota = qVal }
        switch l {
        case .success(let listVal):
            folders = listVal.folders
            items = listVal.items
        case .failure(let err):
            onNotify(err.localizedDescription)
        }
    }

    private func uploadLocalURL(_ url: URL) {
        let accessed = url.startAccessingSecurityScopedResource()
        let data = try? Data(contentsOf: url)
        if accessed { url.stopAccessingSecurityScopedResource() }
        guard let data, !data.isEmpty else {
            onNotify("无法读取待上传文件")
            return
        }
        let fname = url.lastPathComponent.isEmpty ? "Document.pdf" : url.lastPathComponent
        let ext = url.pathExtension.lowercased()
        let mime = ext == "pdf" ? "application/pdf" : "application/octet-stream"
        loading = true
        Task {
            let res = await DocUltimateNativeEngine.vaultUploadFile(
                session: session,
                folderPath: currentFolder,
                fileName: fname,
                mimeType: mime,
                fileData: data
            )
            loading = false
            switch res {
            case .success:
                onNotify("已加密归档至官方个人云空间：\(fname)")
                await refreshVault()
            case .failure(let err):
                onNotify(err.localizedDescription)
            }
        }
    }

    private func downloadItem(_ item: OneIdVaultItem) {
        loading = true
        Task {
            let res = await DocUltimateNativeEngine.vaultDownloadItem(studio: studio, session: session, item: item)
            loading = false
            switch res {
            case .success(let localURL):
                onNotify("已下载 \(item.name)")
                onShareURL(localURL)
            case .failure(let err):
                onNotify(err.localizedDescription)
            }
        }
    }

    private func mutateItem(_ item: OneIdVaultItem, action: String, toast: String) {
        loading = true
        Task {
            let res = await DocUltimateNativeEngine.vaultMutateItemState(session: session, itemId: item.id, action: action)
            loading = false
            switch res {
            case .success:
                onNotify(toast)
                await refreshVault()
            case .failure(let err):
                onNotify(err.localizedDescription)
            }
        }
    }

    private func formatVaultSize(_ bytes: Int64) -> String {
        if bytes <= 0 { return "0 B" }
        let mb = Double(bytes) / (1024.0 * 1024.0)
        if mb < 1.0 { return String(format: "%.1f KB", Double(bytes) / 1024.0) }
        if mb < 1024.0 { return String(format: "%.1f MB", mb) }
        return String(format: "%.2f GB", mb / 1024.0)
    }
}

// MARK: - 3. Exam Question Auto-Segmentation & Mistake Bank (错题本一键组卷 PDF) Sheet

struct ExamMistakeBankStudioSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore

    @Binding var convertedFiles: [ConvertedFileRecord]
    let onShareURL: (URL) -> Void
    let onNotify: (String) -> Void

    @State private var bankItems: [MistakeBankItem] = []
    @State private var subjectFilter: MistakeSubject = .all
    @State private var searchQuery: String = ""
    @State private var eraseHandwritingOnImport: Bool = true
    @State private var paperConfig = MistakePracticePaperConfig()
    @State private var selectedIds: Set<String> = []
    @State private var showExamPhotoPicker: Bool = false
    @State private var examPhotoItems: [PhotosPickerItem] = []
    @State private var busyText: String = ""

    private var filteredItems: [MistakeBankItem] {
        ExamQuestionSegmenter.filterMistakeBank(items: bankItems, subject: subjectFilter, query: searchQuery)
    }

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(spacing: 12) {
                    importExamCard
                    composePaperCard
                    subjectFilterStrip
                    mistakeListSection
                }
                .padding(12)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("试卷拆题与错题本组卷")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .photosPicker(isPresented: $showExamPhotoPicker, selection: $examPhotoItems, maxSelectionCount: 8, matching: .images)
            .onChange(of: examPhotoItems) { items in
                guard !items.isEmpty else { return }
                let snap = items
                examPhotoItems = []
                importExamPages(snap)
            }
            .onAppear {
                bankItems = DocUltimateNativeEngine.loadMistakeBank()
            }
        }
        .preferredColorScheme(.dark)
    }

    private var importExamCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("拍试卷自动切分题目 · 自动抹除手写与红蓝批改笔迹")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)
            Toggle("入库时自动擦除手写答案与红蓝批改痕迹", isOn: $eraseHandwritingOnImport)
                .font(.caption)

            Button {
                showExamPhotoPicker = true
            } label: {
                Label(busyText.isEmpty ? "导入试卷照片自动拆题入库" : busyText, systemImage: "scissors.badge.ellipsis")
                    .font(.callout.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(!busyText.isEmpty)
            .buttonStyle(.borderedProminent)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var composePaperCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("一键组卷导出 A4 巩固练习卷 PDF")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.success)
                Spacer()
                Text("已选 \(selectedIds.isEmpty ? filteredItems.count : selectedIds.count) 题")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            }

            HStack(spacing: 8) {
                TextField("练习卷标题", text: $paperConfig.paperTitle)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                Picker("答题留白", selection: $paperConfig.spacingPreset) {
                    ForEach(ExamAnswerSpacingPreset.allCases, id: \.rawValue) { sp in
                        Text(sp.label).tag(sp)
                    }
                }
                .pickerStyle(.menu)
            }

            Toggle("卷末附带参考答案与错因解析页", isOn: $paperConfig.includeNotesAndAnswersAtEnd)
                .font(.caption2)

            Button {
                exportPracticeExamPdf()
            } label: {
                Label("一键排版生成 A4 练习卷 PDF", systemImage: "doc.richtext.fill")
                    .font(.caption.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(filteredItems.isEmpty)
            .buttonStyle(.borderedProminent)
            .tint(StudioTheme.brandPrimary)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var subjectFilterStrip: some View {
        VStack(spacing: 8) {
            TextField("搜索错题题干 / 错因笔记…", text: $searchQuery)
                .textFieldStyle(.roundedBorder)
                .font(.caption)

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(MistakeSubject.allCases, id: \.rawValue) { sub in
                        let active = subjectFilter == sub
                        Button(sub.label) {
                            subjectFilter = sub
                        }
                        .font(.caption2.weight(active ? .bold : .regular))
                        .foregroundStyle(active ? .white : StudioTheme.textPrimary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(active ? StudioTheme.brandPrimary : StudioTheme.elevated)
                        .clipShape(Capsule())
                    }
                }
            }
        }
    }

    private var mistakeListSection: some View {
        VStack(spacing: 10) {
            if filteredItems.isEmpty {
                Text("当前学科分类下暂无错题，导入试卷照片后将自动按题号切分并擦除手写笔迹。")
                    .font(.caption)
                    .foregroundStyle(StudioTheme.textMuted)
                    .padding(16)
            } else {
                ForEach(filteredItems) { item in
                    mistakeCard(item)
                }
            }
        }
    }

    private func mistakeCard(_ item: MistakeBankItem) -> some View {
        let isSel = selectedIds.contains(item.id)
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Button {
                    if isSel { selectedIds.remove(item.id) }
                    else { selectedIds.insert(item.id) }
                } label: {
                    Image(systemName: isSel ? "checkmark.circle.fill" : "circle")
                        .foregroundStyle(isSel ? StudioTheme.brandText : StudioTheme.textMuted)
                }

                Menu(item.subject.label) {
                    ForEach(MistakeSubject.selectableSubjects, id: \.rawValue) { s in
                        Button(s.label) { updateItem(item.id) { $0.subject = s } }
                    }
                }
                .font(.caption2.bold())
                .padding(.horizontal, 8)
                .padding(.vertical, 3)
                .background(StudioTheme.brandPrimary.opacity(0.22))
                .clipShape(Capsule())

                Text(item.questionLabel)
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)

                Spacer()

                Button(role: .destructive) {
                    selectedIds.remove(item.id)
                    bankItems = DocUltimateNativeEngine.deleteMistakeBankItem(id: item.id)
                } label: {
                    Image(systemName: "trash")
                        .font(.caption)
                }
            }

            if let cropImg = DocUltimateNativeEngine.loadMistakeCropImage(for: item) {
                Image(uiImage: cropImg)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: 160)
                    .background(Color.white)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
            } else {
                Text(item.stemText)
                    .font(.caption)
                    .foregroundStyle(StudioTheme.textPrimary)
            }

            HStack(spacing: 6) {
                TextField(
                    "填入正确答案…",
                    text: Binding(
                        get: { item.answerKeyText },
                        set: { val in updateItem(item.id) { $0.answerKeyText = val } }
                    )
                )
                .textFieldStyle(.roundedBorder)
                .font(.caption2)

                TextField(
                    "记录错因与解题要点…",
                    text: Binding(
                        get: { item.userNote },
                        set: { val in updateItem(item.id) { $0.userNote = val } }
                    )
                )
                .textFieldStyle(.roundedBorder)
                .font(.caption2)
            }
        }
        .padding(10)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private func updateItem(_ id: String, mutate: (inout MistakeBankItem) -> Void) {
        guard let idx = bankItems.firstIndex(where: { $0.id == id }) else { return }
        mutate(&bankItems[idx])
        DocUltimateNativeEngine.saveMistakeBank(bankItems)
    }

    private func importExamPages(_ pickerItems: [PhotosPickerItem]) {
        busyText = "正在自动切分考题并擦除手写痕迹…"
        let erase = eraseHandwritingOnImport
        Task {
            var totalAdded = 0
            for (pIdx, it) in pickerItems.enumerated() {
                if let d = try? await it.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                    let res = await DocUltimateNativeEngine.segmentAndSaveExamQuestions(
                        pageImage: img,
                        paperTitle: "试卷P\(pIdx + 1)",
                        eraseHandwriting: erase
                    )
                    if case .success(let pair) = res {
                        totalAdded += pair.1.count
                    }
                }
            }
            bankItems = DocUltimateNativeEngine.loadMistakeBank()
            busyText = ""
            onNotify(totalAdded > 0 ? "已自动切分并入库 \(totalAdded) 道高清去手写错题" : "未能切分出有效试题")
        }
    }

    private func exportPracticeExamPdf() {
        let targets = selectedIds.isEmpty
            ? filteredItems
            : filteredItems.filter { selectedIds.contains($0.id) }
        guard !targets.isEmpty else { return }
        let cfg = paperConfig
        let pdfData = DocUltimateNativeEngine.composePracticeExamA4Pdf(items: targets, config: cfg)
        let fname = "错题组卷练习_\(Int(Date().timeIntervalSince1970)).pdf"
        let rec = DocScannerNativeEngine.saveExportedFile(
            studio: studio,
            data: pdfData,
            fileName: fname,
            format: "pdf",
            sourceTag: "错题本组卷"
        )
        convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
        onNotify("已生成 A4 错题巩固练习卷（共 \(targets.count) 题）")
        dismiss()
        onShareURL(URL(fileURLWithPath: rec.filePath))
    }
}

// MARK: - 4. Screen Moiré Suppression & Dual-Shot Laminated ID Anti-Glare Fusion Sheet

struct AntiGlareAndMoireStudioSheet: View {
    private enum Mode: Int, CaseIterable {
        case moire = 0
        case antiGlare = 1
        var label: String { self == .moire ? "屏幕去摩尔纹" : "双拍合成去反光" }
    }

    @Environment(\.dismiss) private var dismiss

    let initialImage: UIImage?
    let onAppendResultPage: (UIImage, String) -> Void

    @State private var mode: Mode = .antiGlare
    @State private var shotA: UIImage? = nil
    @State private var shotB: UIImage? = nil
    @State private var moireStrength: Double = 0.78
    @State private var resultImage: UIImage? = nil
    @State private var statusText: String = ""
    @State private var pickSlot: Int = 0
    @State private var showPicker: Bool = false
    @State private var pickerItem: PhotosPickerItem? = nil

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: true) {
                VStack(spacing: 12) {
                    Picker("功能", selection: $mode) {
                        ForEach(Mode.allCases, id: \.rawValue) { m in
                            Text(m.label).tag(m)
                        }
                    }
                    .pickerStyle(.segmented)

                    if mode == .moire {
                        moireSection
                    } else {
                        antiGlareSection
                    }

                    if let out = resultImage {
                        VStack(spacing: 8) {
                            Image(uiImage: out)
                                .resizable()
                                .scaledToFit()
                                .frame(maxWidth: .infinity, maxHeight: 280)
                                .background(StudioTheme.stage)
                                .clipShape(RoundedRectangle(cornerRadius: 12))
                            if !statusText.isEmpty {
                                Text(statusText)
                                    .font(.caption2)
                                    .foregroundStyle(StudioTheme.success)
                            }
                            Button {
                                onAppendResultPage(out, mode.label)
                                dismiss()
                            } label: {
                                Label("加入当前扫描文档", systemImage: "plus.rectangle.on.folder")
                                    .font(.callout.bold())
                                    .frame(maxWidth: .infinity)
                            }
                            .buttonStyle(.borderedProminent)
                        }
                        .padding(12)
                        .background(StudioTheme.card)
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                    }
                }
                .padding(12)
            }
            .background(StudioTheme.canvas)
            .navigationTitle("屏幕去摩尔纹 · 塑封证照去反光")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .photosPicker(isPresented: $showPicker, selection: $pickerItem, matching: .images)
            .onChange(of: pickerItem) { item in
                guard let item else { return }
                pickerItem = nil
                Task {
                    if let d = try? await item.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                        if pickSlot == 1 { shotB = img } else { shotA = img }
                        runProcess()
                    }
                }
            }
            .onAppear {
                shotA = initialImage
                if initialImage != nil { mode = .moire; runProcess() }
            }
        }
        .preferredColorScheme(.dark)
    }

    private var moireSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("翻拍电脑显示器 / 投影屏幕时自动滤除彩虹水波摩尔纹并锐化字迹")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)
            Button("选择翻拍屏幕照片") {
                pickSlot = 0
                showPicker = true
            }
            .buttonStyle(.bordered)
            Text("去纹强度：\(Int((moireStrength * 100).rounded()))%")
                .font(.caption)
            Slider(value: $moireStrength, in: 0.2...1.0, step: 0.05) { editing in
                if !editing { runProcess() }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private var antiGlareSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("针对塑封身份证、驾驶证、营业执照亮面炫光：微调角度拍摄两张照片，算法自动配准并用漫反射细节无痕替换反光白斑。")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)

            HStack(spacing: 10) {
                shotCard(title: "第 1 张（角度 A）", img: shotA) {
                    pickSlot = 0
                    showPicker = true
                }
                shotCard(title: "第 2 张（微侧角度 B）", img: shotB) {
                    pickSlot = 1
                    showPicker = true
                }
            }

            Button("一键配准融合消除炫光") {
                runProcess()
            }
            .disabled(shotA == nil || shotB == nil)
            .buttonStyle(.borderedProminent)
            .frame(maxWidth: .infinity)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func shotCard(title: String, img: UIImage?, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 6) {
                if let img {
                    Image(uiImage: img)
                        .resizable()
                        .scaledToFill()
                        .frame(height: 96)
                        .clipped()
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                } else {
                    RoundedRectangle(cornerRadius: 8)
                        .fill(StudioTheme.elevated)
                        .frame(height: 96)
                        .overlay(Image(systemName: "camera.viewfinder").foregroundStyle(StudioTheme.brandText))
                }
                Text(title)
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textPrimary)
            }
            .frame(maxWidth: .infinity)
        }
        .buttonStyle(.plain)
    }

    private func runProcess() {
        if mode == .moire {
            guard let a = shotA else { return }
            let s = moireStrength
            Task.detached(priority: .userInitiated) {
                let cleaned = DocUltimateNativeEngine.suppressScreenMoire(image: a, strength: s)
                await MainActor.run {
                    resultImage = cleaned
                    statusText = "已完成屏幕摩尔纹频域与色度抑制"
                }
            }
        } else {
            guard let a = shotA, let b = shotB else { return }
            Task.detached(priority: .userInitiated) {
                let fused = DocUltimateNativeEngine.fuseAntiGlareDualShots(shotA: a, shotB: b)
                await MainActor.run {
                    resultImage = fused.image
                    statusText = "已完成双图自动配准，成功消除并修复 \(fused.healedPixels) 个高光反光像素"
                }
            }
        }
    }
}

// MARK: - 5. Page-Turn Stillness Auto-Shutter Camera & TTS Proofreading Reader Bar

private final class LiveBookAutoShutterCameraController: NSObject, ObservableObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    @Published var latestPreviewFrame: UIImage? = nil
    @Published var evaluation = PageTurnAutoShutterEvaluation(
        phase: .waitingInitialStillness,
        motionScore: 0,
        sharpnessScore: 0,
        stillnessElapsedMs: 0,
        progress01: 0,
        shouldFireShutter: false
    )
    @Published var capturedPages: [UIImage] = []
    @Published var cameraAvailable: Bool = false

    let session = AVCaptureSession()
    private let videoQueue = DispatchQueue(label: "cn.fwpt.pinshot.book.autoshutter")
    private let ciContext = CIContext()
    private var engineState = PageTurnAutoShutterState()
    private var lastEvaluatedMs: Int64 = 0

    func startSession() {
        let status = AVCaptureDevice.authorizationStatus(for: .video)
        if status == .notDetermined {
            AVCaptureDevice.requestAccess(for: .video) { [weak self] granted in
                if granted { self?.configureAndRun() }
            }
        } else if status == .authorized {
            configureAndRun()
        }
    }

    private func configureAndRun() {
        videoQueue.async { [weak self] in
            guard let self else { return }
            guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back),
                  let input = try? AVCaptureDeviceInput(device: device) else {
                Task { @MainActor in self.cameraAvailable = false }
                return
            }
            self.session.beginConfiguration()
            self.session.sessionPreset = .hd1920x1080
            if self.session.canAddInput(input) { self.session.addInput(input) }

            let output = AVCaptureVideoDataOutput()
            output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]
            output.alwaysDiscardsLateVideoFrames = true
            output.setSampleBufferDelegate(self, queue: self.videoQueue)
            if self.session.canAddOutput(output) { self.session.addOutput(output) }
            if let conn = output.connection(with: .video), conn.isVideoOrientationSupported {
                conn.videoOrientation = .portrait
            }
            self.session.commitConfiguration()
            self.session.startRunning()
            Task { @MainActor in self.cameraAvailable = true }
        }
    }

    func stopSession() {
        videoQueue.async { [weak self] in
            if self?.session.isRunning == true {
                self?.session.stopRunning()
            }
        }
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000.0)
        guard nowMs - lastEvaluatedMs >= 120,
              let pixelBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) else {
            return
        }
        lastEvaluatedMs = nowMs

        let ciImg = CIImage(cvPixelBuffer: pixelBuffer)
        let extent = ciImg.extent
        guard extent.width > 16, extent.height > 16,
              let cg = ciContext.createCGImage(ciImg, from: extent) else {
            return
        }
        let uiImg = UIImage(cgImage: cg)
        let small = StudioImageEngine.normalizeOrientation(uiImg, maxDimension: 320)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: small) else { return }

        let (nextSt, eval) = PageTurnAutoShutterEngine.evaluateFrame(
            currRgba: rgba,
            width: w,
            height: h,
            timestampMs: nowMs,
            state: engineState
        )
        engineState = nextSt

        let capturedFull: UIImage? = eval.shouldFireShutter
            ? StudioImageEngine.normalizeOrientation(uiImg, maxDimension: 2000)
            : nil

        Task { @MainActor in
            self.latestPreviewFrame = small
            self.evaluation = eval
            if let capturedFull {
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                self.capturedPages.append(capturedFull)
            }
        }
    }
}

struct HandsFreePageTurnCameraSheet: View {
    @Environment(\.dismiss) private var dismiss
    @StateObject private var cam = LiveBookAutoShutterCameraController()

    let onFinishCapturedPages: ([UIImage]) -> Void

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                ZStack {
                    StudioTheme.stage
                    if let frame = cam.latestPreviewFrame {
                        Image(uiImage: frame)
                            .resizable()
                            .scaledToFit()
                    } else {
                        VStack(spacing: 10) {
                            Image(systemName: "book.pages")
                                .font(.system(size: 40))
                                .foregroundStyle(StudioTheme.brandText)
                            Text(cam.cameraAvailable ? "正在初始化书页翻页检测镜头…" : "将手机支架固定于书本上方，翻页静止 0.6 秒且对焦清晰即自动连拍")
                                .font(.caption)
                                .foregroundStyle(StudioTheme.textMuted)
                                .multilineTextAlignment(.center)
                                .padding(.horizontal, 28)
                        }
                    }

                    VStack {
                        HStack {
                            Text(cam.evaluation.phase.statusLabel)
                                .font(.caption.bold())
                                .foregroundStyle(.white)
                                .padding(.horizontal, 12)
                                .padding(.vertical, 6)
                                .background(cam.evaluation.shouldFireShutter ? Color.green : Color.black.opacity(0.75))
                                .clipShape(Capsule())
                            Spacer()
                        }
                        .padding(12)
                        Spacer()

                        HStack(spacing: 14) {
                            Text(String(format: "运动幅度 %.1f", cam.evaluation.motionScore))
                            Text(String(format: "对焦清晰度 %.1f", cam.evaluation.sharpnessScore))
                            Text(String(format: "稳态 %d%%", Int((cam.evaluation.progress01 * 100).rounded())))
                        }
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(.cyan)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Color.black.opacity(0.75))
                        .clipShape(Capsule())
                        .padding(.bottom, 12)
                    }
                }
                .frame(maxHeight: 380)
                .clipShape(RoundedRectangle(cornerRadius: 14))
                .padding(.horizontal, 12)

                if !cam.capturedPages.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(Array(cam.capturedPages.enumerated()), id: \.offset) { idx, img in
                                VStack(spacing: 2) {
                                    Image(uiImage: img)
                                        .resizable()
                                        .scaledToFill()
                                        .frame(width: 54, height: 72)
                                        .clipped()
                                        .clipShape(RoundedRectangle(cornerRadius: 6))
                                    Text("P\(idx + 1)")
                                        .font(.caption2)
                                        .foregroundStyle(StudioTheme.brandText)
                                }
                            }
                        }
                        .padding(.horizontal, 12)
                    }
                }

                HStack(spacing: 10) {
                    if let cur = cam.latestPreviewFrame {
                        Button("手动补拍一页") {
                            cam.capturedPages.append(cur)
                        }
                        .buttonStyle(.bordered)
                    }
                    Button("完成并导入扫描台（\(cam.capturedPages.count) 页）") {
                        let pages = cam.capturedPages
                        cam.stopSession()
                        onFinishCapturedPages(pages)
                        dismiss()
                    }
                    .disabled(cam.capturedPages.isEmpty)
                    .buttonStyle(.borderedProminent)
                    .frame(maxWidth: .infinity)
                }
                .padding(.horizontal, 12)
                .padding(.bottom, 10)
            }
            .padding(.top, 8)
            .background(StudioTheme.canvas)
            .navigationTitle("翻页静止自动快门连拍")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") {
                        cam.stopSession()
                        dismiss()
                    }
                }
            }
            .onAppear { cam.startSession() }
            .onDisappear { cam.stopSession() }
        }
        .preferredColorScheme(.dark)
    }
}

@MainActor
final class TtsProofreadingController: NSObject, ObservableObject, AVSpeechSynthesizerDelegate {
    @Published var isSpeaking: Bool = false
    @Published var sentences: [TtsSentenceSegment] = []
    @Published var currentSentenceIndex: Int = 0
    @Published var rateMultiplier: Float = 1.0

    private let synthesizer = AVSpeechSynthesizer()
    private var autoAdvanceActive: Bool = false

    override init() {
        super.init()
        synthesizer.delegate = self
    }

    var activeSentenceText: String {
        guard sentences.indices.contains(currentSentenceIndex) else { return "" }
        return sentences[currentSentenceIndex].text
    }

    func startReading(fullText: String, fromIndex: Int = 0) {
        let split = TtsProofreadingSplitter.splitSentences(fullText)
        guard !split.isEmpty else { return }
        sentences = split
        currentSentenceIndex = max(0, min(split.count - 1, fromIndex))
        autoAdvanceActive = true
        speakCurrentSentence()
    }

    func stepSentence(delta: Int, fullText: String) {
        if sentences.isEmpty {
            sentences = TtsProofreadingSplitter.splitSentences(fullText)
        }
        guard !sentences.isEmpty else { return }
        autoAdvanceActive = false
        synthesizer.stopSpeaking(at: .immediate)
        currentSentenceIndex = max(0, min(sentences.count - 1, currentSentenceIndex + delta))
        autoAdvanceActive = true
        speakCurrentSentence()
    }

    func stop() {
        autoAdvanceActive = false
        synthesizer.stopSpeaking(at: .immediate)
        isSpeaking = false
    }

    private func speakCurrentSentence() {
        guard sentences.indices.contains(currentSentenceIndex) else {
            isSpeaking = false
            return
        }
        let text = sentences[currentSentenceIndex].text
        let utterance = AVSpeechUtterance(string: text)
        let cjkCount = text.unicodeScalars.filter { (0x4E00...0x9FFF).contains($0.value) }.count
        utterance.voice = AVSpeechSynthesisVoice(language: cjkCount > 0 ? "zh-CN" : "en-US")
        utterance.rate = max(AVSpeechUtteranceMinimumSpeechRate, min(AVSpeechUtteranceMaximumSpeechRate, AVSpeechUtteranceDefaultSpeechRate * rateMultiplier))
        isSpeaking = true
        synthesizer.speak(utterance)
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        Task { @MainActor in
            guard self.autoAdvanceActive else { return }
            if self.currentSentenceIndex + 1 < self.sentences.count {
                self.currentSentenceIndex += 1
                self.speakCurrentSentence()
            } else {
                self.isSpeaking = false
                self.autoAdvanceActive = false
            }
        }
    }
}

struct TtsProofreadingReaderBar: View {
    let text: String
    @StateObject private var tts = TtsProofreadingController()

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Image(systemName: tts.isSpeaking ? "waveform.circle.fill" : "speaker.wave.2.circle")
                    .foregroundStyle(tts.isSpeaking ? StudioTheme.success : StudioTheme.brandText)
                Text("语音朗读逐句听校")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)

                Spacer()

                Button(String(format: "%.2gx", tts.rateMultiplier)) {
                    let rates: [Float] = [0.8, 1.0, 1.25, 1.5]
                    if let idx = rates.firstIndex(of: tts.rateMultiplier) {
                        tts.rateMultiplier = rates[(idx + 1) % rates.count]
                    } else {
                        tts.rateMultiplier = 1.0
                    }
                    if tts.isSpeaking {
                        tts.startReading(fullText: text, fromIndex: tts.currentSentenceIndex)
                    }
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)

                Button("上一句") { tts.stepSentence(delta: -1, fullText: text) }
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .buttonStyle(.bordered)
                    .controlSize(.mini)

                Button(tts.isSpeaking ? "停止" : "朗读校对") {
                    if tts.isSpeaking {
                        tts.stop()
                    } else {
                        tts.startReading(fullText: text, fromIndex: 0)
                    }
                }
                .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .buttonStyle(.borderedProminent)
                .controlSize(.mini)

                Button("下一句") { tts.stepSentence(delta: 1, fullText: text) }
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
            }

            if tts.isSpeaking || !tts.activeSentenceText.isEmpty {
                Text("当前高亮句（\(tts.currentSentenceIndex + 1)/\(max(1, tts.sentences.count))）：\(tts.activeSentenceText)")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.proText)
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(StudioTheme.proBg)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
            }
        }
        .padding(10)
        .background(StudioTheme.elevated)
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .onDisappear { tts.stop() }
    }
}

// MARK: - 6. Multi-Page PDF Full-Document Layout Translation & Side-by-Side Bilingual PDF Sheet

struct PdfFullDocumentTranslationSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore

    let sourceURL: URL
    let documentStem: String
    @Binding var convertedFiles: [ConvertedFileRecord]
    let onShareURL: (URL) -> Void
    let onNotify: (String) -> Void

    @State private var blocks: [PdfTranslatableBlock] = []
    @State private var exportMode: PdfBilingualExportMode = .sideBySideBilingual
    @State private var targetLanguage: String = "简体中文"
    @State private var progressNote: String = "正在提取多页 PDF 版式段落…"
    @State private var working: Bool = true

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 8) {
                    Picker("导出样式", selection: $exportMode) {
                        ForEach(PdfBilingualExportMode.allCases, id: \.rawValue) { m in
                            Text(m.label).tag(m)
                        }
                    }
                    .pickerStyle(.segmented)

                    HStack(spacing: 8) {
                        Picker("目标语言", selection: $targetLanguage) {
                            Text("简体中文").tag("简体中文")
                            Text("English").tag("English")
                            Text("日本語").tag("日本語")
                        }
                        .pickerStyle(.menu)

                        Spacer()

                        Button("批量自动翻译全部页") {
                            runBatchTranslation()
                        }
                        .disabled(working || blocks.isEmpty)
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                    }

                    if !progressNote.isEmpty {
                        Text(progressNote)
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.brandText)
                    }
                }
                .padding(12)
                .background(StudioTheme.card)
                .clipShape(RoundedRectangle(cornerRadius: 12))
                .padding(.horizontal, 12)

                List {
                    ForEach($blocks) { $blk in
                        VStack(alignment: .leading, spacing: 4) {
                            Text("第 \(blk.pageIndex + 1) 页 · 原文：\(blk.sourceText)")
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.textMuted)
                            TextField("译文（可手动微调校对）", text: $blk.translatedText)
                                .textFieldStyle(.roundedBorder)
                                .font(.caption)
                        }
                    }
                }
                .listStyle(.plain)

                Button {
                    exportTranslatedPdf()
                } label: {
                    Label("导出\(exportMode.label)", systemImage: "doc.badge.gearshape")
                        .font(.callout.bold())
                        .frame(maxWidth: .infinity)
                }
                .disabled(working || blocks.isEmpty)
                .buttonStyle(.borderedProminent)
                .padding(.horizontal, 12)
                .padding(.bottom, 8)
            }
            .padding(.top, 8)
            .background(StudioTheme.canvas)
            .navigationTitle("多页 PDF 全文版式翻译")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") { dismiss() }
                }
            }
            .task {
                let extracted = await DocUltimateNativeEngine.extractTranslatablePdfBlocks(url: sourceURL)
                blocks = extracted
                working = false
                progressNote = extracted.isEmpty ? "未在该 PDF 中检测到可翻译段落" : "已提取 \(extracted.count) 个跨页排版段落，点击「批量自动翻译」或微调后导出"
            }
        }
        .preferredColorScheme(.dark)
    }

    private func runBatchTranslation() {
        let ep = studio.translateEndpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !ep.isEmpty else {
            onNotify("请先在「设置/Pro」中配置翻译接口地址，或直接在列表中填入译文")
            return
        }
        working = true
        let snap = blocks
        let batches = PdfFullTranslationPlanner.buildBatchRanges(blocks: snap)
        let lang = targetLanguage
        let apiKey = studio.translateApiKey
        let model = studio.translateModel

        Task {
            var updated = snap
            for (bIdx, indices) in batches.enumerated() {
                progressNote = "正在翻译第 \(bIdx + 1) / \(batches.count) 批段落…"
                let prompt = PdfFullTranslationPlanner.formatBatchPrompt(blocks: updated, batchIndices: indices, targetLanguageLabel: lang)
                let res = await CloudUploadAndTranslateService.translateText(prompt, endpoint: ep, apiKey: apiKey, model: model)
                if case .success(let rawOut) = res {
                    let parsed = PdfFullTranslationPlanner.parseBatchResponse(rawOut, expectedCount: indices.count)
                    for (localI, blkI) in indices.enumerated() where localI < parsed.count && !parsed[localI].isEmpty {
                        updated[blkI].translatedText = parsed[localI]
                    }
                }
            }
            blocks = updated
            working = false
            progressNote = "已完成全文 \(updated.count) 段自动翻译，可直接导出双语对照 PDF"
        }
    }

    private func exportTranslatedPdf() {
        working = true
        let url = sourceURL
        let snap = blocks
        let mode = exportMode
        let stem = documentStem
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocUltimateNativeEngine.exportBilingualTranslatedPdf(sourceURL: url, blocks: snap, mode: mode)
            }.value
            working = false
            switch res {
            case .success(let data):
                let suffix = mode == .sideBySideBilingual ? "双语对照" : "译文回填"
                let fname = "\(stem)_\(suffix).pdf"
                let rec = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: data,
                    fileName: fname,
                    format: "pdf",
                    sourceTag: "PDF 全文翻译"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                onNotify("已导出\(mode.label)：\(fname)")
                dismiss()
                onShareURL(URL(fileURLWithPath: rec.filePath))
            case .failure(let err):
                onNotify(err.localizedDescription)
            }
        }
    }
}

// MARK: - 7. Multi-Page Contract Straddle Seal (骑缝章) & Interactive AcroForm Filler Sheet

struct ContractStraddleSealAndFormSheet: View {
    private enum ContractToolTab: Int, CaseIterable {
        case straddleSeal = 0
        case acroFormFiller = 1
        var label: String { self == .straddleSeal ? "多页合同骑缝章" : "PDF 表单填写" }
    }

    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore

    let sourceURL: URL
    let documentStem: String
    @Binding var convertedFiles: [ConvertedFileRecord]
    let onShareURL: (URL) -> Void
    let onNotify: (String) -> Void

    @State private var tab: ContractToolTab = .straddleSeal
    @State private var pageCount: Int = 1
    @State private var sealConfig = OfficialSealConfig()
    @State private var sealDiameterPt: Double = 119.0
    @State private var verticalRatio: Double = 0.50
    @State private var attachTamperDigest: Bool = true
    @State private var formFields: [PdfAcroFormFieldRecord] = []
    @State private var signerName: String = "瞬贴电子签批"
    @State private var saving: Bool = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 10) {
                Picker("合同工具", selection: $tab) {
                    ForEach(ContractToolTab.allCases, id: \.rawValue) { t in
                        Text(t.label).tag(t)
                    }
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 12)

                if tab == .straddleSeal {
                    straddleSealPanel
                } else {
                    acroFormFillerPanel
                }
            }
            .padding(.top, 8)
            .background(StudioTheme.canvas)
            .navigationTitle("多页骑缝章与 PDF 表单签填")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
            .task {
                let accessed = sourceURL.startAccessingSecurityScopedResource()
                let cnt = PDFDocument(url: sourceURL)?.pageCount ?? 1
                if accessed { sourceURL.stopAccessingSecurityScopedResource() }
                pageCount = max(1, cnt)
                formFields = DocUltimateNativeEngine.inspectPdfAcroFormFields(url: sourceURL)
            }
        }
        .preferredColorScheme(.dark)
    }

    private var straddleSealPanel: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(alignment: .leading, spacing: 12) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("自动将矢量红章均分为 \(pageCount) 等份纵向切片，严丝合缝加盖于全部 \(pageCount) 页右侧页边")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)

                    straddleVisualPreview

                    HStack(spacing: 8) {
                        TextField("印章单位抬头", text: $sealConfig.topArcText)
                            .textFieldStyle(.roundedBorder)
                            .font(.caption)
                        TextField("印章用途副标题", text: $sealConfig.bottomSubText)
                            .textFieldStyle(.roundedBorder)
                            .font(.caption)
                            .frame(width: 110)
                    }

                    Text("印章纵向位置：距页顶 \(Int((verticalRatio * 100).rounded()))%")
                        .font(.caption2)
                    Slider(value: $verticalRatio, in: 0.20...0.80, step: 0.02)

                    Toggle("末页写入防篡改数字校验摘要印记", isOn: $attachTamperDigest)
                        .font(.caption)
                }
                .padding(12)
                .background(StudioTheme.card)
                .clipShape(RoundedRectangle(cornerRadius: 14))

                Button {
                    exportStraddleSealedPdf()
                } label: {
                    Label(saving ? "正在逐页加盖矢量骑缝章…" : "一键加盖 \(pageCount) 页骑缝章并导出 PDF", systemImage: "seal.fill")
                        .font(.callout.bold())
                        .frame(maxWidth: .infinity)
                }
                .disabled(saving)
                .buttonStyle(.borderedProminent)
            }
            .padding(12)
        }
    }

    private var straddleVisualPreview: some View {
        let previewImg = DocScannerNativeEngine.renderOfficialSealPreview(config: sealConfig, size: CGSize(width: 180, height: 180))
        let displaySlices = min(8, max(1, pageCount))
        return HStack(spacing: 6) {
            ForEach(0..<displaySlices, id: \.self) { idx in
                VStack(spacing: 3) {
                    GeometryReader { geo in
                        let stripW = max(8.0, min(28.0, geo.size.width * 0.36))
                        let fullW = stripW * CGFloat(displaySlices)
                        ZStack(alignment: .trailing) {
                            RoundedRectangle(cornerRadius: 4)
                                .fill(Color.white)
                            Image(uiImage: previewImg)
                                .resizable()
                                .frame(width: fullW, height: fullW)
                                .offset(x: CGFloat(displaySlices - 1 - idx) * stripW)
                                .frame(width: stripW, height: fullW, alignment: .trailing)
                                .clipped()
                                .position(x: geo.size.width - stripW * 0.5, y: geo.size.height * CGFloat(verticalRatio))
                        }
                    }
                    .frame(height: 92)
                    .clipShape(RoundedRectangle(cornerRadius: 4))
                    Text("P\(idx + 1)")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(StudioTheme.brandText)
                }
            }
        }
        .padding(10)
        .background(StudioTheme.stage)
        .clipShape(RoundedRectangle(cornerRadius: 10))
    }

    private var acroFormFillerPanel: some View {
        VStack(spacing: 10) {
            if formFields.isEmpty {
                Spacer()
                Text("当前 PDF 未检测到可填写交互式表单域；您可使用「PDF 页面精编」任意涂改加字。")
                    .font(.caption)
                    .foregroundStyle(StudioTheme.textMuted)
                    .multilineTextAlignment(.center)
                    .padding(24)
                Spacer()
            } else {
                List {
                    Section("检测到 \(formFields.count) 个标准表单域") {
                        ForEach($formFields) { $fld in
                            HStack(spacing: 10) {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text("\(fld.fieldName)（P\(fld.pageIndex + 1)）")
                                        .font(.caption.bold())
                                        .foregroundStyle(StudioTheme.textPrimary)
                                    Text(fld.kind.label)
                                        .font(.system(size: 10))
                                        .foregroundStyle(StudioTheme.brandText)
                                }
                                Spacer()
                                if fld.kind == .checkbox {
                                    Toggle("", isOn: $fld.isChecked)
                                        .labelsHidden()
                                        .disabled(fld.isReadOnly)
                                } else if fld.kind == .choice && !fld.options.isEmpty {
                                    Picker("", selection: $fld.textValue) {
                                        ForEach(fld.options, id: \.self) { opt in
                                            Text(opt).tag(opt)
                                        }
                                    }
                                    .pickerStyle(.menu)
                                } else {
                                    TextField("填写内容…", text: $fld.textValue)
                                        .textFieldStyle(.roundedBorder)
                                        .font(.caption)
                                        .frame(maxWidth: 180)
                                        .disabled(fld.isReadOnly)
                                }
                            }
                        }
                    }
                    Section("防篡改固化签封") {
                        Toggle("附带防篡改数字校验摘要", isOn: $attachTamperDigest)
                            .font(.caption)
                        if attachTamperDigest {
                            TextField("填表签封人名称", text: $signerName)
                                .font(.caption)
                        }
                    }
                }
                .listStyle(.insetGrouped)

                Button {
                    exportFilledFormPdf()
                } label: {
                    Label(saving ? "正在固化写入表单…" : "保存并导出已填表 PDF", systemImage: "checkmark.seal.fill")
                        .font(.callout.bold())
                        .frame(maxWidth: .infinity)
                }
                .disabled(saving)
                .buttonStyle(.borderedProminent)
                .padding(.horizontal, 12)
                .padding(.bottom, 10)
            }
        }
    }

    private func exportStraddleSealedPdf() {
        saving = true
        let url = sourceURL
        let cfg = sealConfig
        let diam = sealDiameterPt
        let vRatio = verticalRatio
        let digest = attachTamperDigest
        let stem = documentStem

        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocUltimateNativeEngine.exportContractWithStraddleSeal(
                    sourceURL: url,
                    sealConfig: cfg,
                    sealDiameterPt: diam,
                    verticalCenterRatio: vRatio,
                    includeTamperDigestFooter: digest
                )
            }.value
            saving = false
            switch res {
            case .success(let out):
                let fname = "\(stem)_骑缝章_\(Int(Date().timeIntervalSince1970)).pdf"
                let rec = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: out.pdfData,
                    fileName: fname,
                    format: "pdf",
                    sourceTag: "合同骑缝章"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                onNotify("已加盖 \(out.pageCount) 页矢量骑缝章（校验码 \(out.sha256Hex.prefix(10).uppercased())）")
                dismiss()
                onShareURL(URL(fileURLWithPath: rec.filePath))
            case .failure(let err):
                onNotify(err.localizedDescription)
            }
        }
    }

    private func exportFilledFormPdf() {
        saving = true
        let url = sourceURL
        let snap = formFields
        let digest = attachTamperDigest
        let signer = signerName
        let stem = documentStem

        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocUltimateNativeEngine.fillAndExportPdfAcroForm(
                    sourceURL: url,
                    fields: snap,
                    includeTamperDigest: digest,
                    signerName: signer
                )
            }.value
            saving = false
            switch res {
            case .success(let out):
                let fname = "\(stem)_已填表_\(Int(Date().timeIntervalSince1970)).pdf"
                let rec = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: out.pdfData,
                    fileName: fname,
                    format: "pdf",
                    sourceTag: "PDF 表单填写"
                )
                convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
                onNotify("PDF 表单已固化保存：\(fname)")
                dismiss()
                onShareURL(URL(fileURLWithPath: rec.filePath))
            case .failure(let err):
                onNotify(err.localizedDescription)
            }
        }
    }
}
