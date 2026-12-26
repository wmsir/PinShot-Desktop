import CryptoKit
import Foundation
#if canImport(Network)
import Network
#endif
import PDFKit
import PinShotCore
import UIKit
import UniformTypeIdentifiers
import Vision

private final class DocCloudSameOriginRedirectDelegate: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        guard let orig = task.originalRequest?.url, let next = request.url else {
            completionHandler(nil)
            return
        }
        let sameOrigin = orig.scheme?.lowercased() == next.scheme?.lowercased()
            && orig.host?.lowercased() == next.host?.lowercased()
            && orig.port == next.port
        completionHandler(sameOrigin ? request : nil)
    }
}

private final class DocCloudCdnRedirectDelegate: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        guard let next = request.url,
              let scheme = next.scheme?.lowercased(),
              scheme == "https" || scheme == "http" else {
            completionHandler(nil)
            return
        }
        var sanitized = request
        sanitized.setValue(nil, forHTTPHeaderField: "Authorization")
        if let origUA = task.originalRequest?.value(forHTTPHeaderField: "User-Agent"), !origUA.isEmpty {
            sanitized.setValue(origUA, forHTTPHeaderField: "User-Agent")
        }
        completionHandler(sanitized)
    }
}

enum DocScannerNativeEngine {
    private static let scannedDocsKey = "pinshot_doc_scanner_docs_v1"
    private static let convertedFilesKey = "pinshot_doc_converter_files_v1"
    private static let docCloudSourcesKey = "pinshot_doc_cloud_sources_v1"
    private static let maxWebDavXmlBytes = 8 * 1024 * 1024
    static let maxCloudDownloadBytes = 80 * 1024 * 1024

    static let cloudSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 25
        cfg.timeoutIntervalForResource = 90
        return URLSession(configuration: cfg, delegate: DocCloudSameOriginRedirectDelegate(), delegateQueue: nil)
    }()

    static let cdnSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 30
        cfg.timeoutIntervalForResource = 120
        return URLSession(configuration: cfg, delegate: DocCloudCdnRedirectDelegate(), delegateQueue: nil)
    }()

    // MARK: - 1. Auto Boundary Detection, Perspective Warp & 8 Scan Filters

    static func autoDetectQuad(in image: UIImage) -> ScanQuad {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1200)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else {
            return .full
        }
        return DocScannerAlgorithms.detectDocumentQuadRgba(rgba: rgba, width: w, height: h)
    }

    static func warpAndEnhancePage(
        source: UIImage,
        quad: ScanQuad,
        filter: ScanEnhanceFilter,
        rotationDeg: Int = 0,
        watermarkText: String = "",
        signatureStrokes: [[NormPoint]] = [],
        maxEdge: CGFloat = 1800
    ) -> UIImage {
        let limit = max(320, min(2800, maxEdge))
        let norm = StudioImageEngine.normalizeOrientation(source, maxDimension: max(2200, limit * 1.25))
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else {
            return norm
        }

        let targetDims = DocScannerAlgorithms.computeTargetDimensions(
            srcWidth: w,
            srcHeight: h,
            quad: quad,
            maxEdge: Int(limit.rounded())
        )
        let workingRgba: Data
        let workW: Int
        let workH: Int
        if quad != .full || max(w, h) > Int(limit.rounded()) {
            workingRgba = DocScannerAlgorithms.perspectiveWarpRgba(
                rgba: rgba,
                width: w,
                height: h,
                quad: quad,
                outWidth: targetDims.width,
                outHeight: targetDims.height
            )
            workW = targetDims.width
            workH = targetDims.height
        } else {
            workingRgba = rgba
            workW = w
            workH = h
        }

        let enhancedRgba = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
            rgba: workingRgba,
            width: workW,
            height: workH,
            filter: filter
        )
        var rendered = StudioImageEngine.image(fromRgba: enhancedRgba, width: workW, height: workH) ?? norm

        let rot = ((rotationDeg % 360) + 360) % 360
        if rot != 0 {
            rendered = rotateImage(rendered, degrees: rot)
        }

        let trimmedWatermark = watermarkText.trimmingCharacters(in: .whitespacesAndNewlines)
        let hasSig = signatureStrokes.contains { $0.count >= 2 }
        if !hasSig && trimmedWatermark.isEmpty {
            return rendered
        }

        let sz = rendered.size
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = true
        return UIGraphicsImageRenderer(size: sz, format: fmt).image { ctx in
            rendered.draw(in: CGRect(origin: .zero, size: sz))
            if hasSig {
                drawSignatureStrokes(signatureStrokes, canvasSize: sz)
            }
            if !trimmedWatermark.isEmpty {
                drawDocumentWatermark(trimmedWatermark, in: ctx.cgContext, canvasSize: sz)
            }
        }
    }

    // MARK: - 2. ID Card / Certificate A4 1:1 Layout Composer

    static func composeIdCardA4(
        front: UIImage,
        back: UIImage?,
        template: IdCardTemplate,
        watermarkText: String = ""
    ) -> UIImage {
        // A4 200 DPI (210mm x 297mm)
        let pageW: CGFloat = 1654.0
        let pageH: CGFloat = 2339.0
        let mmToPx: CGFloat = pageW / 210.0

        var cardW = min(pageW - 180.0, CGFloat(template.ratioW) * mmToPx)
        var cardH = cardW * CGFloat(template.ratioH / max(1.0, template.ratioW))
        let maxSingleH: CGFloat = (back != nil) ? ((pageH - 360.0) * 0.5) : (pageH - 260.0)
        if cardH > maxSingleH {
            let ratio = maxSingleH / max(1.0, cardH)
            cardW *= ratio
            cardH *= ratio
        }

        let frontNorm = StudioImageEngine.normalizeOrientation(front, maxDimension: 1800)
        let backNorm = back.map { StudioImageEngine.normalizeOrientation($0, maxDimension: 1800) }
        let trimmedWatermark = watermarkText.trimmingCharacters(in: .whitespacesAndNewlines)

        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = true
        return UIGraphicsImageRenderer(size: CGSize(width: pageW, height: pageH), format: fmt).image { ctx in
            let cg = ctx.cgContext
            UIColor.white.setFill()
            cg.fill(CGRect(x: 0, y: 0, width: pageW, height: pageH))

            func drawCard(_ img: UIImage, rect: CGRect) {
                cg.saveGState()
                let clip = UIBezierPath(roundedRect: rect, cornerRadius: 16.0)
                clip.addClip()
                let scale = max(rect.width / max(1.0, img.size.width), rect.height / max(1.0, img.size.height))
                let dw = img.size.width * scale
                let dh = img.size.height * scale
                img.draw(in: CGRect(x: rect.midX - dw * 0.5, y: rect.midY - dh * 0.5, width: dw, height: dh))
                cg.restoreGState()

                UIColor(red: 0.78, green: 0.82, blue: 0.88, alpha: 1.0).setStroke()
                clip.lineWidth = 2.0
                clip.stroke()
            }

            if let backImg = backNorm {
                let gap: CGFloat = 140.0
                let totalH = cardH * 2.0 + gap
                let topY = (pageH - totalH) * 0.5
                let leftX = (pageW - cardW) * 0.5
                drawCard(frontNorm, rect: CGRect(x: leftX, y: topY, width: cardW, height: cardH))
                drawCard(backImg, rect: CGRect(x: leftX, y: topY + cardH + gap, width: cardW, height: cardH))
            } else {
                let rect = CGRect(x: (pageW - cardW) * 0.5, y: (pageH - cardH) * 0.5, width: cardW, height: cardH)
                drawCard(frontNorm, rect: rect)
            }

            if !trimmedWatermark.isEmpty {
                drawDocumentWatermark(trimmedWatermark, in: cg, canvasSize: CGSize(width: pageW, height: pageH))
            }
        }
    }

    // MARK: - 3. Offline High-Precision Structured OCR & Table Recognition

    static func recognizeStructuredOcr(image: UIImage) async -> Result<OcrStructuredResult, Error> {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 2400)
        guard let cg = norm.cgImage else {
            return .failure(makeError(101, "无法读取待识别图片"))
        }
        return await Task.detached(priority: .userInitiated) {
            do {
                let req = VNRecognizeTextRequest()
                req.recognitionLevel = .accurate
                req.usesLanguageCorrection = true
                req.recognitionLanguages = ["zh-Hans", "zh-Hant", "en-US", "ja-JP", "ko-KR"]
                let handler = VNImageRequestHandler(cgImage: cg, options: [:])
                try handler.perform([req])

                let observations = req.results ?? []
                let boxes: [OcrLineBox] = observations.compactMap { obs -> OcrLineBox? in
                    guard let topCandidate = obs.topCandidates(1).first else { return nil }
                    let txt = topCandidate.string.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !txt.isEmpty else { return nil }
                    let bb = obs.boundingBox
                    let left = max(0.0, min(1.0, Double(bb.origin.x)))
                    let top = max(0.0, min(1.0, Double(1.0 - bb.origin.y - bb.size.height)))
                    let right = max(left, min(1.0, Double(bb.origin.x + bb.size.width)))
                    let bottom = max(top, min(1.0, Double(1.0 - bb.origin.y)))
                    return OcrLineBox(text: txt, left: left, top: top, right: right, bottom: bottom)
                }.sorted { a, b in
                    if abs(a.top - b.top) > 0.012 { return a.top < b.top }
                    return a.left < b.left
                }

                let twoCol = DocScannerAlgorithms.detectTwoColumnLayout(lines: boxes)
                let readingBoxes = twoCol.isTwoColumn ? twoCol.orderedLines : boxes
                let rawText = readingBoxes.map(\.text).joined(separator: "\n")
                let reconstructed = DocScannerAlgorithms.reconstructParagraphs(lines: readingBoxes)
                let formatted = DocScannerAlgorithms.cleanAndFormatOcrText(reconstructed)
                let table = DocScannerAlgorithms.reconstructTableFromBoxes(lines: boxes)
                let formulas = MathChemFormulaRecognizer.extractFormulasFromOcrBoxes(boxes)
                let fields = DocScannerAlgorithms.extractStructuredFields(text: rawText + "\n" + formatted)
                let chars = formatted.filter { !$0.isWhitespace && !$0.isNewline }.count

                return .success(OcrStructuredResult(
                    rawText: rawText,
                    formattedText: formatted,
                    lines: boxes,
                    table: table,
                    extractedFields: fields,
                    charCount: chars,
                    formulas: formulas,
                    isTwoColumnLayout: twoCol.isTwoColumn
                ))
            } catch {
                return .failure(makeError(102, "离线文字识别失败：\(error.localizedDescription)"))
            }
        }.value
    }

    static func batchRecognizeOcr(images: [UIImage], pageBreak: Bool = true) async -> Result<OcrStructuredResult, Error> {
        guard !images.isEmpty else {
            return .failure(makeError(103, "请至少选择 1 张图片进行识字"))
        }
        var rawParts: [String] = []
        var fmtParts: [String] = []
        var allLines: [OcrLineBox] = []
        var mergedTable: RecognizedTable? = nil
        var allFields: [StructuredDocField] = []
        var seenFieldKeys = Set<String>()
        var allFormulas: [RecognizedFormula] = []
        var anyTwoCol = false

        for (idx, img) in images.enumerated() {
            let res = await recognizeStructuredOcr(image: img)
            switch res {
            case .failure(let err):
                return .failure(err)
            case .success(let pageRes):
                if pageRes.isTwoColumnLayout { anyTwoCol = true }
                allFormulas.append(contentsOf: pageRes.formulas)
                if !pageRes.rawText.isEmpty {
                    rawParts.append(pageRes.rawText)
                }
                if !pageRes.formattedText.isEmpty {
                    let header = (pageBreak && images.count > 1) ? "--- 第 \(idx + 1) 页 ---\n" : ""
                    fmtParts.append(header + pageRes.formattedText)
                }
                let yOffset = Double(idx)
                for box in pageRes.lines {
                    allLines.append(OcrLineBox(
                        text: box.text,
                        left: box.left,
                        top: box.top + yOffset,
                        right: box.right,
                        bottom: box.bottom + yOffset
                    ))
                }
                if let pageTable = pageRes.table {
                    if let existing = mergedTable {
                        if existing.columnCount == pageTable.columnCount {
                            let rowOff = existing.rows.count
                            let shiftedSpans = pageTable.mergedSpans.map {
                                TableMergedSpan(startRow: $0.startRow + rowOff, startCol: $0.startCol, rowSpan: $0.rowSpan, colSpan: $0.colSpan)
                            }
                            mergedTable = RecognizedTable(
                                rows: existing.rows + pageTable.rows,
                                columnCount: existing.columnCount,
                                mergedSpans: existing.mergedSpans + shiftedSpans
                            )
                        } else if pageTable.rows.count * pageTable.columnCount > existing.rows.count * existing.columnCount {
                            mergedTable = pageTable
                        }
                    } else {
                        mergedTable = pageTable
                    }
                }
                for f in pageRes.extractedFields {
                    let key = "\(f.label)|\(f.value)"
                    if seenFieldKeys.insert(key).inserted {
                        allFields.append(StructuredDocField(
                            id: "batch_field_\(allFields.count + 1)_\(f.label)",
                            label: f.label,
                            value: f.value,
                            category: f.category
                        ))
                    }
                }
            }
        }

        let combinedRaw = rawParts.joined(separator: "\n\n")
        let combinedFmt = fmtParts.joined(separator: "\n\n")
        let charCount = combinedFmt.filter { !$0.isWhitespace && !$0.isNewline }.count
        return .success(OcrStructuredResult(
            rawText: combinedRaw,
            formattedText: combinedFmt,
            lines: allLines,
            table: mergedTable,
            extractedFields: allFields,
            charCount: charCount,
            formulas: allFormulas,
            isTwoColumnLayout: anyTwoCol
        ))
    }

    // MARK: - 4. PDF Export, Render, Split, Merge, Compress & Format Conversions

    static func exportPagesToPdf(
        pages: [UIImage],
        mode: PdfPageSizeMode = .a4Portrait,
        quality: Int = 86,
        watermarkText: String = ""
    ) -> Result<Data, Error> {
        guard !pages.isEmpty else {
            return .failure(makeError(110, "导出 PDF 需要至少 1 页文档"))
        }
        let q = CGFloat(max(25, min(100, quality))) / 100.0
        let wm = watermarkText.trimmingCharacters(in: .whitespacesAndNewlines)

        let inputs: [PdfPageInput] = pages.compactMap { page -> PdfPageInput? in
            var prepared = StudioImageEngine.normalizeOrientation(page, maxDimension: 2000)
            if !wm.isEmpty {
                prepared = applyWatermarkOnly(to: prepared, text: wm)
            }
            guard let jpg = prepared.jpegData(compressionQuality: q) else { return nil }
            return PdfPageInput(
                widthPx: max(1, Int(prepared.size.width.rounded())),
                heightPx: max(1, Int(prepared.size.height.rounded())),
                jpegData: jpg
            )
        }
        guard !inputs.isEmpty else {
            return .failure(makeError(111, "页面图像编码失败，无法生成 PDF"))
        }
        return Pdf14Exporter.buildPdfFromJpegs(inputs, mode: mode)
    }

    static func renderPdfPages(url: URL, maxPages: Int = 30, maxEdge: CGFloat = 1600) -> [UIImage] {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }

        guard let doc = PDFDocument(url: url), doc.pageCount > 0 else { return [] }
        let limit = min(doc.pageCount, max(1, maxPages))
        let edge = max(320, min(2600, maxEdge))
        var out: [UIImage] = []
        out.reserveCapacity(limit)

        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = true

        for i in 0..<limit {
            guard let page = doc.page(at: i) else { continue }
            let box = page.bounds(for: .mediaBox)
            let rot = ((page.rotation % 360) + 360) % 360
            let dispW = (rot == 90 || rot == 270) ? box.height : box.width
            let dispH = (rot == 90 || rot == 270) ? box.width : box.height
            let longest = max(1.0, max(dispW, dispH))
            let scale = min(3.0, edge / longest)
            let targetSize = CGSize(
                width: max(120.0, floor(dispW * scale)),
                height: max(120.0, floor(dispH * scale))
            )
            let img = UIGraphicsImageRenderer(size: targetSize, format: fmt).image { ctx in
                let cg = ctx.cgContext
                UIColor.white.setFill()
                cg.fill(CGRect(origin: .zero, size: targetSize))
                cg.translateBy(x: 0, y: targetSize.height)
                cg.scaleBy(x: scale, y: -scale)
                cg.concatenate(page.transform(for: .mediaBox))
                page.draw(with: .mediaBox, to: cg)
            }
            out.append(img)
        }
        return out
    }

    static func splitPdf(url: URL, rangeSpec: String) -> Result<Data, Error> {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }

        guard let doc = PDFDocument(url: url), doc.pageCount > 0 else {
            return .failure(makeError(120, "无法读取所选 PDF 文件"))
        }
        let indices = DocScannerAlgorithms.parsePdfPageRange(rangeSpec, totalPages: doc.pageCount)
        guard !indices.isEmpty else {
            return .failure(makeError(121, "页码范围无效（共 \(doc.pageCount) 页），请输入如 1-3, 5"))
        }
        let outDoc = PDFDocument()
        for (insertIdx, srcIdx) in indices.enumerated() {
            if let page = doc.page(at: srcIdx) {
                let copied = (page.copy() as? PDFPage) ?? page
                outDoc.insert(copied, at: insertIdx)
            }
        }
        guard outDoc.pageCount > 0, let data = outDoc.dataRepresentation() else {
            return .failure(makeError(122, "拆分导出 PDF 失败"))
        }
        return .success(data)
    }

    static func mergePdfs(urls: [URL]) -> Result<Data, Error> {
        guard !urls.isEmpty else {
            return .failure(makeError(123, "请至少选择 2 个 PDF 文件进行合并"))
        }
        let outDoc = PDFDocument()
        var cursor = 0
        for url in urls {
            let accessed = url.startAccessingSecurityScopedResource()
            defer { if accessed { url.stopAccessingSecurityScopedResource() } }
            guard let srcDoc = PDFDocument(url: url), srcDoc.pageCount > 0 else { continue }
            for i in 0..<srcDoc.pageCount {
                if let page = srcDoc.page(at: i) {
                    let copied = (page.copy() as? PDFPage) ?? page
                    outDoc.insert(copied, at: cursor)
                    cursor += 1
                }
            }
        }
        guard outDoc.pageCount > 0, let data = outDoc.dataRepresentation() else {
            return .failure(makeError(124, "未能读取到可合并的 PDF 页面"))
        }
        return .success(data)
    }

    static func compressOrWatermarkPdf(
        url: URL,
        quality: Int = 62,
        maxEdge: CGFloat = 1280,
        watermarkText: String = ""
    ) -> Result<Data, Error> {
        let pages = renderPdfPages(url: url, maxPages: 60, maxEdge: maxEdge)
        guard !pages.isEmpty else {
            return .failure(makeError(125, "无法读取待处理的 PDF 文档"))
        }
        return exportPagesToPdf(pages: pages, mode: .fitImage, quality: quality, watermarkText: watermarkText)
    }

    static func recognizePerPageOcrBoxes(images: [UIImage]) async -> [[OcrLineBox]] {
        var perPage: [[OcrLineBox]] = []
        perPage.reserveCapacity(images.count)
        for img in images {
            let res = await recognizeStructuredOcr(image: img)
            if case .success(let parsed) = res {
                perPage.append(parsed.lines)
            } else {
                perPage.append([])
            }
        }
        return perPage
    }

    static func exportPagesToDocx(
        title: String,
        pages: [UIImage],
        includeImages: Bool = true
    ) async -> Result<(Data, OcrStructuredResult, Int), Error> {
        guard !pages.isEmpty else {
            return .failure(makeError(129, "导出 Word 需要至少 1 页图像"))
        }

        var rawParts: [String] = []
        var fmtParts: [String] = []
        var allLines: [OcrLineBox] = []
        var allTables: [RecognizedTable] = []
        var allFields: [StructuredDocField] = []
        var seenFieldKeys = Set<String>()

        for (idx, img) in pages.enumerated() {
            let res = await recognizeStructuredOcr(image: img)
            if case .success(let pageRes) = res {
                if !pageRes.rawText.isEmpty {
                    rawParts.append(pageRes.rawText)
                }
                if !pageRes.formattedText.isEmpty {
                    let header = pages.count > 1 ? "--- 第 \(idx + 1) 页 ---\n" : ""
                    fmtParts.append(header + pageRes.formattedText)
                }
                let yOffset = Double(idx)
                for box in pageRes.lines {
                    allLines.append(OcrLineBox(
                        text: box.text,
                        left: box.left,
                        top: box.top + yOffset,
                        right: box.right,
                        bottom: box.bottom + yOffset
                    ))
                }
                if let pageTable = pageRes.table, !pageTable.rows.isEmpty {
                    allTables.append(pageTable)
                }
                for f in pageRes.extractedFields {
                    let key = "\(f.label)|\(f.value)"
                    if seenFieldKeys.insert(key).inserted {
                        allFields.append(f)
                    }
                }
            }
        }

        let combinedRaw = rawParts.joined(separator: "\n\n")
        let combinedFmt = fmtParts.joined(separator: "\n\n")
        let charCount = combinedFmt.filter { !$0.isWhitespace && !$0.isNewline }.count
        let allFormulas = MathChemFormulaRecognizer.extractFormulasFromOcrBoxes(allLines)
        let twoCol = pages.count == 1 ? DocScannerAlgorithms.detectTwoColumnLayout(lines: allLines).isTwoColumn : false
        let structured = OcrStructuredResult(
            rawText: combinedRaw,
            formattedText: combinedFmt,
            lines: allLines,
            table: allTables.first,
            extractedFields: allFields,
            charCount: charCount,
            formulas: allFormulas,
            isTwoColumnLayout: twoCol
        )

        let paragraphs = combinedFmt
            .components(separatedBy: .newlines)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }

        let embedded: [(data: Data, widthPx: Int, heightPx: Int)]
        if includeImages {
            embedded = pages.compactMap { img -> (data: Data, widthPx: Int, heightPx: Int)? in
                let norm = StudioImageEngine.normalizeOrientation(img, maxDimension: 1800)
                guard let jpg = norm.jpegData(compressionQuality: 0.82) else { return nil }
                return (
                    data: jpg,
                    widthPx: max(1, Int(norm.size.width.rounded())),
                    heightPx: max(1, Int(norm.size.height.rounded()))
                )
            }
        } else {
            embedded = []
        }

        let docxData = OfficeOpenXmlExporter.buildDocx(
            title: title,
            paragraphs: paragraphs,
            tables: allTables,
            embeddedPageJpegs: embedded,
            includeImages: includeImages,
            formulas: allFormulas,
            columnCount: twoCol ? 2 : 1
        )
        return .success((docxData, structured, allTables.count))
    }

    static func convertPdfToDocx(
        url: URL,
        title: String,
        embedOriginalImages: Bool = false
    ) async -> Result<(Data, OcrStructuredResult), Error> {
        let pages = renderPdfPages(url: url, maxPages: 30, maxEdge: 1600)
        guard !pages.isEmpty else {
            return .failure(makeError(130, "无法读取 PDF 页面，转换 Word 失败"))
        }

        var rawParts: [String] = []
        var fmtParts: [String] = []
        var allLines: [OcrLineBox] = []
        var allTables: [RecognizedTable] = []
        var allFields: [StructuredDocField] = []
        var seenFieldKeys = Set<String>()

        for (idx, img) in pages.enumerated() {
            let res = await recognizeStructuredOcr(image: img)
            switch res {
            case .failure(let err):
                return .failure(err)
            case .success(let pageRes):
                if !pageRes.rawText.isEmpty {
                    rawParts.append(pageRes.rawText)
                }
                if !pageRes.formattedText.isEmpty {
                    let header = pages.count > 1 ? "--- 第 \(idx + 1) 页 ---\n" : ""
                    fmtParts.append(header + pageRes.formattedText)
                }
                let yOffset = Double(idx)
                for box in pageRes.lines {
                    allLines.append(OcrLineBox(
                        text: box.text,
                        left: box.left,
                        top: box.top + yOffset,
                        right: box.right,
                        bottom: box.bottom + yOffset
                    ))
                }
                if let pageTable = pageRes.table, !pageTable.rows.isEmpty {
                    allTables.append(pageTable)
                }
                for f in pageRes.extractedFields {
                    let key = "\(f.label)|\(f.value)"
                    if seenFieldKeys.insert(key).inserted {
                        allFields.append(f)
                    }
                }
            }
        }

        let detectedFormulas = MathChemFormulaRecognizer.extractFormulasFromOcrBoxes(allLines)
        let twoColPdf = pages.count == 1 ? DocScannerAlgorithms.detectTwoColumnLayout(lines: allLines).isTwoColumn : false
        var structured = OcrStructuredResult(
            rawText: rawParts.joined(separator: "\n\n"),
            formattedText: fmtParts.joined(separator: "\n\n"),
            lines: allLines,
            table: allTables.first,
            extractedFields: allFields,
            charCount: fmtParts.joined(separator: "\n\n").filter { !$0.isWhitespace && !$0.isNewline }.count,
            formulas: detectedFormulas,
            isTwoColumnLayout: twoColPdf
        )

        // If OCR returned empty on a vector PDF, fallback to embedded PDF text
        if structured.formattedText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            let accessed = url.startAccessingSecurityScopedResource()
            let fallbackText = PDFDocument(url: url)?.string ?? ""
            if accessed { url.stopAccessingSecurityScopedResource() }
            let cleaned = DocScannerAlgorithms.cleanAndFormatOcrText(fallbackText)
            if !cleaned.isEmpty {
                let inlineFormulas = cleaned.components(separatedBy: .newlines)
                    .filter { MathChemFormulaRecognizer.looksLikeFormulaOrEquation($0) }
                    .map { MathChemFormulaRecognizer.recognizeFormula(from: $0) }
                structured = OcrStructuredResult(
                    rawText: fallbackText,
                    formattedText: cleaned,
                    lines: [],
                    table: structured.table,
                    extractedFields: DocScannerAlgorithms.extractStructuredFields(text: cleaned),
                    charCount: cleaned.filter { !$0.isWhitespace && !$0.isNewline }.count,
                    formulas: inlineFormulas,
                    isTwoColumnLayout: false
                )
            }
        }

        let paragraphs = structured.formattedText
            .components(separatedBy: .newlines)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }

        var embedded: [(data: Data, widthPx: Int, heightPx: Int)] = []
        if embedOriginalImages {
            for p in pages {
                if let jpg = p.jpegData(compressionQuality: 0.80) {
                    embedded.append((
                        data: jpg,
                        widthPx: max(1, Int(p.size.width.rounded())),
                        heightPx: max(1, Int(p.size.height.rounded()))
                    ))
                }
            }
        }

        let docxData = OfficeOpenXmlExporter.buildDocx(
            title: title,
            paragraphs: paragraphs,
            tables: allTables,
            embeddedPageJpegs: embedded,
            includeImages: embedOriginalImages,
            formulas: structured.formulas,
            columnCount: structured.isTwoColumnLayout ? 2 : 1
        )
        return .success((docxData, structured))
    }

    static func convertPdfToXlsx(
        url: URL,
        sheetName: String = "识别表格"
    ) async -> Result<(Data, RecognizedTable), Error> {
        let pages = renderPdfPages(url: url, maxPages: 20, maxEdge: 1800)
        guard !pages.isEmpty else {
            return .failure(makeError(131, "无法读取 PDF 页面，转换 Excel 失败"))
        }
        let ocrRes = await batchRecognizeOcr(images: pages, pageBreak: false)
        switch ocrRes {
        case .failure(let err):
            return .failure(err)
        case .success(let structured):
            let table: RecognizedTable
            if let detected = structured.table, !detected.rows.isEmpty {
                table = detected
            } else {
                let fallbackLines = structured.formattedText
                    .components(separatedBy: .newlines)
                    .map { $0.trimmingCharacters(in: .whitespaces) }
                    .filter { !$0.isEmpty }
                let rows: [[String]] = fallbackLines.isEmpty
                    ? [["识别内容"], ["（未检测到有效表格内容）"]]
                    : [["识别内容"]] + fallbackLines.map { [$0] }
                table = RecognizedTable(rows: rows, columnCount: 1)
            }
            let xlsxData = OfficeOpenXmlExporter.buildXlsx(sheetName: sheetName, table: table)
            return .success((xlsxData, table))
        }
    }

    static func exportPagesToPptx(
        title: String,
        pages: [UIImage],
        quality: Int = 86,
        pageOcrBoxes: [[OcrLineBox]] = [],
        layoutMode: PptxLayoutMode = .imageOnly
    ) -> Result<Data, Error> {
        guard !pages.isEmpty else {
            return .failure(makeError(132, "导出演示文稿需要至少 1 张页面图像"))
        }
        let q = CGFloat(max(35, min(100, quality))) / 100.0
        var slides: [(data: Data, widthPx: Int, heightPx: Int)] = []
        slides.reserveCapacity(pages.count)
        for img in pages.prefix(50) {
            let norm = StudioImageEngine.normalizeOrientation(img, maxDimension: 2000)
            if layoutMode == .editableTextOnly {
                slides.append((
                    data: Data(),
                    widthPx: max(1, Int(norm.size.width.rounded())),
                    heightPx: max(1, Int(norm.size.height.rounded()))
                ))
            } else if let jpg = norm.jpegData(compressionQuality: q) {
                slides.append((
                    data: jpg,
                    widthPx: max(1, Int(norm.size.width.rounded())),
                    heightPx: max(1, Int(norm.size.height.rounded()))
                ))
            }
        }
        guard !slides.isEmpty else {
            return .failure(makeError(133, "页面图像编码失败，无法生成演示文稿"))
        }
        let pptxData = OfficeOpenXmlExporter.buildPptx(
            title: title,
            slideJpegs: slides,
            pageOcrBoxes: pageOcrBoxes,
            layoutMode: layoutMode
        )
        return .success(pptxData)
    }

    static func exportPagesToEditablePptx(
        title: String,
        pages: [UIImage],
        layoutMode: PptxLayoutMode = .editableOverlay,
        quality: Int = 86
    ) async -> Result<(Data, Int), Error> {
        guard !pages.isEmpty else {
            return .failure(makeError(132, "导出演示文稿需要至少 1 张页面图像"))
        }
        let capped = Array(pages.prefix(50))
        let pageBoxes: [[OcrLineBox]]
        if layoutMode == .imageOnly {
            pageBoxes = []
        } else {
            pageBoxes = await recognizePerPageOcrBoxes(images: capped)
        }
        let boxCount = pageBoxes.reduce(0) { $0 + $1.count }
        switch exportPagesToPptx(
            title: title,
            pages: capped,
            quality: quality,
            pageOcrBoxes: pageBoxes,
            layoutMode: layoutMode
        ) {
        case .success(let data):
            return .success((data, boxCount))
        case .failure(let err):
            return .failure(err)
        }
    }

    static func convertPdfToPptx(
        url: URL,
        title: String,
        quality: Int = 86,
        maxPages: Int = 30
    ) -> Result<(Data, Int), Error> {
        let pages = renderPdfPages(url: url, maxPages: maxPages, maxEdge: 1600)
        guard !pages.isEmpty else {
            return .failure(makeError(134, "无法读取 PDF 页面，转换 PPT 失败"))
        }
        switch exportPagesToPptx(title: title, pages: pages, quality: quality, pageOcrBoxes: [], layoutMode: .imageOnly) {
        case .success(let data):
            return .success((data, pages.count))
        case .failure(let err):
            return .failure(err)
        }
    }

    static func convertPdfToEditablePptx(
        url: URL,
        title: String,
        layoutMode: PptxLayoutMode = .editableOverlay,
        quality: Int = 86,
        maxPages: Int = 30
    ) async -> Result<(Data, Int, Int), Error> {
        let pages = renderPdfPages(url: url, maxPages: maxPages, maxEdge: 1600)
        guard !pages.isEmpty else {
            return .failure(makeError(134, "无法读取 PDF 页面，转换 PPT 失败"))
        }
        switch await exportPagesToEditablePptx(title: title, pages: pages, layoutMode: layoutMode, quality: quality) {
        case .success(let pair):
            return .success((pair.0, pages.count, pair.1))
        case .failure(let err):
            return .failure(err)
        }
    }

    static func encryptPdfWithPassword(
        url: URL,
        password: String
    ) -> Result<Data, Error> {
        let cleanPwd = password.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanPwd.isEmpty else {
            return .failure(makeError(135, "请先输入要设置的 PDF 打开密码"))
        }
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }

        guard let doc = PDFDocument(url: url), doc.pageCount > 0 else {
            return .failure(makeError(136, "无法读取所选 PDF 文档"))
        }
        let tmpURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("pinshot_enc_\(UUID().uuidString.prefix(8)).pdf")
        defer { try? FileManager.default.removeItem(at: tmpURL) }

        let ok = doc.write(
            to: tmpURL,
            withOptions: [
                .userPasswordOption: cleanPwd,
                .ownerPasswordOption: cleanPwd
            ]
        )
        guard ok, let data = try? Data(contentsOf: tmpURL), !data.isEmpty else {
            return .failure(makeError(137, "PDF 加密保护写出失败"))
        }
        return .success(data)
    }

    static func exportEncryptedPagesToPdf(
        pages: [UIImage],
        password: String,
        mode: PdfPageSizeMode = .a4Portrait,
        quality: Int = 86,
        watermarkText: String = ""
    ) -> Result<Data, Error> {
        let baseRes = exportPagesToPdf(pages: pages, mode: mode, quality: quality, watermarkText: watermarkText)
        let cleanPwd = password.trimmingCharacters(in: .whitespacesAndNewlines)
        if cleanPwd.isEmpty {
            return baseRes
        }
        switch baseRes {
        case .failure(let err):
            return .failure(err)
        case .success(let rawData):
            guard let doc = PDFDocument(data: rawData) else {
                return .failure(makeError(138, "无法加载已生成的 PDF 进行加密保护"))
            }
            let tmpURL = FileManager.default.temporaryDirectory
                .appendingPathComponent("pinshot_scan_enc_\(UUID().uuidString.prefix(8)).pdf")
            defer { try? FileManager.default.removeItem(at: tmpURL) }
            let ok = doc.write(
                to: tmpURL,
                withOptions: [
                    .userPasswordOption: cleanPwd,
                    .ownerPasswordOption: cleanPwd
                ]
            )
            guard ok, let encData = try? Data(contentsOf: tmpURL), !encData.isEmpty else {
                return .failure(makeError(139, "扫描 PDF 加密保护失败"))
            }
            return .success(encData)
        }
    }

    static func unlockPdfWithPassword(
        url: URL,
        password: String
    ) -> Result<Data, Error> {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }

        guard let doc = PDFDocument(url: url) else {
            return .failure(makeError(170, "无法读取所选 PDF 文档"))
        }
        let cleanPwd = password.trimmingCharacters(in: .whitespacesAndNewlines)
        if doc.isLocked {
            let unlocked = doc.unlock(withPassword: cleanPwd)
            if !unlocked || doc.isLocked {
                return .failure(makeError(171, "PDF 打开密码不正确，请核对后重试"))
            }
        }
        let outDoc = PDFDocument()
        for idx in 0..<doc.pageCount {
            if let page = doc.page(at: idx) {
                let copied = (page.copy() as? PDFPage) ?? page
                outDoc.insert(copied, at: outDoc.pageCount)
            }
        }
        guard outDoc.pageCount > 0, let unlockedData = outDoc.dataRepresentation() else {
            return .failure(makeError(172, "PDF 解锁导出失败"))
        }
        return .success(unlockedData)
    }

    static func convertTextToPdf(title: String, text: String) -> Data {
        let pageRect = CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
        let margin: CGFloat = 48.0
        let contentRect = CGRect(
            x: margin,
            y: margin,
            width: pageRect.width - margin * 2.0,
            height: pageRect.height - margin * 2.0
        )

        let fullAttr = NSMutableAttributedString()
        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        if !cleanTitle.isEmpty {
            let titlePara = NSMutableParagraphStyle()
            titlePara.paragraphSpacing = 14.0
            fullAttr.append(NSAttributedString(
                string: cleanTitle + "\n",
                attributes: [
                    .font: UIFont.boldSystemFont(ofSize: 18.0),
                    .foregroundColor: UIColor(red: 0.06, green: 0.09, blue: 0.16, alpha: 1.0),
                    .paragraphStyle: titlePara
                ]
            ))
        }

        let bodyPara = NSMutableParagraphStyle()
        bodyPara.lineSpacing = 5.0
        bodyPara.paragraphSpacing = 8.0
        fullAttr.append(NSAttributedString(
            string: text.isEmpty ? " " : text,
            attributes: [
                .font: UIFont.systemFont(ofSize: 12.0),
                .foregroundColor: UIColor(red: 0.12, green: 0.16, blue: 0.24, alpha: 1.0),
                .paragraphStyle: bodyPara
            ]
        ))

        let storage = NSTextStorage(attributedString: fullAttr)
        let layoutManager = NSLayoutManager()
        storage.addLayoutManager(layoutManager)

        let renderer = UIGraphicsPDFRenderer(bounds: pageRect)
        return renderer.pdfData { ctx in
            var glyphIndex = 0
            let totalGlyphs = layoutManager.numberOfGlyphs
            var pageCount = 0
            while glyphIndex < totalGlyphs && pageCount < 200 {
                let container = NSTextContainer(size: contentRect.size)
                container.lineFragmentPadding = 0
                layoutManager.addTextContainer(container)
                let range = layoutManager.glyphRange(for: container)
                if range.length == 0 { break }
                ctx.beginPage()
                UIColor.white.setFill()
                ctx.fill(pageRect)
                layoutManager.drawBackground(forGlyphRange: range, at: contentRect.origin)
                layoutManager.drawGlyphs(forGlyphRange: range, at: contentRect.origin)
                glyphIndex = NSMaxRange(range)
                pageCount += 1
            }
            if pageCount == 0 {
                ctx.beginPage()
                UIColor.white.setFill()
                ctx.fill(pageRect)
            }
        }
    }

    // MARK: - 5. Local Scanned Library & Converted Files Persistence

    static func loadScannedDocs() -> [ScannedDocumentRecord] {
        guard let data = UserDefaults.standard.data(forKey: scannedDocsKey) else { return [] }
        return (try? JSONDecoder().decode([ScannedDocumentRecord].self, from: data)) ?? []
    }

    static func saveScannedDocs(_ docs: [ScannedDocumentRecord]) {
        if let data = try? JSONEncoder().encode(Array(docs.prefix(200))) {
            UserDefaults.standard.set(data, forKey: scannedDocsKey)
        }
    }

    static func loadConvertedFiles() -> [ConvertedFileRecord] {
        guard let data = UserDefaults.standard.data(forKey: convertedFilesKey) else { return [] }
        return (try? JSONDecoder().decode([ConvertedFileRecord].self, from: data)) ?? []
    }

    static func saveConvertedFiles(_ files: [ConvertedFileRecord]) {
        if let data = try? JSONEncoder().encode(Array(files.prefix(200))) {
            UserDefaults.standard.set(data, forKey: convertedFilesKey)
        }
    }

    static func saveExportedFile(
        studio: StudioStore,
        data: Data,
        fileName: String,
        format: String,
        sourceTag: String
    ) -> ConvertedFileRecord {
        let safeName = sanitizeFileName(fileName, fallbackExt: format.lowercased())
        let dir = studio.exportsDir
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let dest = dir.appendingPathComponent(safeName)
        try? data.write(to: dest, options: .atomic)

        let nowMs = Int64(Date().timeIntervalSince1970 * 1000.0)
        let title = (safeName as NSString).deletingPathExtension
        let record = ConvertedFileRecord(
            id: "conv_\(nowMs)_\(UUID().uuidString.prefix(6))",
            title: title.isEmpty ? safeName : title,
            format: format.uppercased(),
            filePath: dest.path,
            sizeBytes: Int64(data.count),
            createdAtMs: nowMs,
            sourceTag: sourceTag
        )
        var existing = loadConvertedFiles().filter { $0.filePath != record.filePath }
        existing.insert(record, at: 0)
        saveConvertedFiles(existing)
        return record
    }

    // MARK: - 6. Cloud Drive / NAS Document Sources (Keychain-Backed) & Multi-Provider APIs

    static func loadDocCloudSources() -> [MediaSourceConfig] {
        guard let data = UserDefaults.standard.data(forKey: docCloudSourcesKey),
              let raw = try? JSONDecoder().decode([MediaSourceConfig].self, from: data) else {
            return []
        }
        return raw.map { src in
            let stored = KeychainSecretStore.getSecret(forKey: "doc_cloud_sec_\(src.id)")
            var copy = src
            copy.secret = stored.isEmpty ? src.secret : stored
            return copy
        }
    }

    static func saveDocCloudSources(_ sources: [MediaSourceConfig]) {
        let sanitized: [MediaSourceConfig] = sources.map { src in
            KeychainSecretStore.setSecret(src.secret, forKey: "doc_cloud_sec_\(src.id)")
            var copy = src
            copy.secret = ""
            copy.tmdbApiKey = ""
            return copy
        }
        if let data = try? JSONEncoder().encode(sanitized) {
            UserDefaults.standard.set(data, forKey: docCloudSourcesKey)
        }
    }

    static func deleteDocCloudSource(id: String) {
        KeychainSecretStore.removeSecret(forKey: "doc_cloud_sec_\(id)")
        removeOAuthTokenBundle(sourceId: id)
        let remaining = loadDocCloudSources().filter { $0.id != id }
        saveDocCloudSources(remaining)
    }

    static func mergedCloudSources(
        external: [MediaSourceConfig],
        docLocal: [MediaSourceConfig]
    ) -> [MediaSourceConfig] {
        var seen = Set<String>()
        var merged: [MediaSourceConfig] = []
        for src in docLocal + external {
            if seen.insert(src.id).inserted {
                merged.append(src)
            }
        }
        return merged
    }

    static func listCloudDriveDirectory(
        source: MediaSourceConfig,
        remoteDir: String = "/",
        remoteFolderId: String = ""
    ) async -> Result<[CloudDriveDocItem], Error> {
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
        let activeSource = await ensureFreshCloudSourceToken(source)

        switch activeSource.kind {
        case .localFiles:
            return listLocalDocumentsDirectory(source: activeSource, remoteDir: normDir)

        case .aliyunDrive:
            if CloudDriveOpenApiCodec.isAliyunWebDavBridge(endpoint: activeSource.endpoint) {
                return await listWebDavDirectory(source: activeSource, normDir: normDir)
            }
            return await listAliyunDriveDirectory(source: activeSource, normDir: normDir, hintFolderId: remoteFolderId)

        case .baiduNetdisk:
            return await listBaiduNetdiskDirectory(source: activeSource, normDir: normDir)

        case .oneDrive:
            return await listOneDriveDirectory(source: activeSource, normDir: normDir)

        case .quarkDrive:
            if DocUltimateV18Core.isQuarkNativeRestEndpoint(activeSource.endpoint) {
                return await listQuarkDriveDirectory(source: activeSource, normDir: normDir, hintFolderId: remoteFolderId)
            }
            return await listWebDavDirectory(source: activeSource, normDir: normDir)

        case .tianyiCloud:
            return await listTianyiCloudDirectory(source: activeSource, normDir: normDir, hintFolderId: remoteFolderId)

        case .drive115:
            return await list115DriveDirectory(source: activeSource, normDir: normDir, hintFolderId: remoteFolderId)

        case .googleDrive:
            return await listGoogleDriveDirectory(source: activeSource, normDir: normDir, hintFolderId: remoteFolderId)

        case .dropbox:
            return await listDropboxDirectory(source: activeSource, normDir: normDir)

        case .webDav, .cloudAlist:
            return await listWebDavDirectory(source: activeSource, normDir: normDir)

        case .smb:
            return await listSmbBridgeDirectory(source: activeSource, normDir: normDir)

        case .emby, .jellyfin:
            return await listEmbyJellyfinDocDirectory(source: activeSource, parentId: remoteFolderId)
        }
    }

    static func uploadFileToCloudDrive(
        source: MediaSourceConfig,
        remoteDir: String,
        fileName: String,
        data: Data,
        mimeType: String,
        remoteFolderId: String = ""
    ) async -> Result<String, Error> {
        let safeName = sanitizeFileName(fileName, fallbackExt: "bin")
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
        let remotePath = normDir == "/" ? "/\(safeName)" : "\(normDir)/\(safeName)"
        let activeSource = await ensureFreshCloudSourceToken(source)

        switch activeSource.kind {
        case .localFiles:
            guard let baseDir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else {
                return .failure(makeError(150, "无法访问本机文档目录"))
            }
            let targetDir = normDir == "/" ? baseDir : baseDir.appendingPathComponent(String(normDir.dropFirst()), isDirectory: true)
            do {
                try FileManager.default.createDirectory(at: targetDir, withIntermediateDirectories: true)
                let dest = targetDir.appendingPathComponent(safeName)
                try data.write(to: dest, options: .atomic)
                return .success(dest.path)
            } catch {
                return .failure(makeError(151, "写入本机目录失败：\(error.localizedDescription)"))
            }

        case .aliyunDrive:
            if CloudDriveOpenApiCodec.isAliyunWebDavBridge(endpoint: activeSource.endpoint) {
                return await uploadWebDavFile(source: activeSource, remotePath: remotePath, data: data, mimeType: mimeType)
            }
            return await uploadAliyunDriveFile(
                source: activeSource,
                normDir: normDir,
                fileName: safeName,
                data: data,
                hintFolderId: remoteFolderId
            )

        case .baiduNetdisk:
            return await uploadBaiduNetdiskFile(
                source: activeSource,
                remotePath: remotePath,
                fileName: safeName,
                data: data
            )

        case .oneDrive:
            return await uploadOneDriveFile(
                source: activeSource,
                remotePath: remotePath,
                data: data,
                mimeType: mimeType
            )

        case .quarkDrive:
            if DocUltimateV18Core.isQuarkNativeRestEndpoint(activeSource.endpoint) {
                return await uploadQuarkDriveFile(source: activeSource, remotePath: remotePath, fileName: safeName, data: data, parentId: remoteFolderId)
            }
            return await uploadWebDavFile(source: activeSource, remotePath: remotePath, data: data, mimeType: mimeType)

        case .tianyiCloud:
            return await uploadTianyiCloudFile(source: activeSource, remotePath: remotePath, fileName: safeName, data: data, mimeType: mimeType)

        case .drive115:
            return await upload115DriveFile(source: activeSource, remotePath: remotePath, fileName: safeName, data: data, parentId: remoteFolderId)

        case .googleDrive:
            return await uploadGoogleDriveFile(source: activeSource, remotePath: remotePath, fileName: safeName, data: data, mimeType: mimeType)

        case .dropbox:
            return await uploadDropboxFile(source: activeSource, remotePath: remotePath, data: data)

        case .webDav, .cloudAlist:
            return await uploadWebDavFile(source: activeSource, remotePath: remotePath, data: data, mimeType: mimeType)

        case .smb:
            return await uploadSmbBridgeFile(source: activeSource, remotePath: remotePath, data: data, mimeType: mimeType)

        case .emby, .jellyfin:
            return .failure(makeError(152, "Emby / Jellyfin 媒体库为只读分发源，支持直链下载文档；上传请使用云盘或 WebDAV 源"))
        }
    }

    static func downloadCloudDriveFile(
        studio: StudioStore,
        source: MediaSourceConfig,
        item: CloudDriveDocItem
    ) async -> Result<URL, Error> {
        guard !item.isDirectory else {
            return .failure(makeError(160, "所选项目是文件夹，请选择具体文档下载"))
        }
        let safeName = sanitizeFileName(item.name, fallbackExt: item.ext.isEmpty ? "bin" : item.ext)
        let dir = studio.exportsDir
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let dest = dir.appendingPathComponent("cloud_\(Int(Date().timeIntervalSince1970))_\(safeName)")
        let activeSource = await ensureFreshCloudSourceToken(source)

        switch activeSource.kind {
        case .localFiles:
            guard let baseDir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else {
                return .failure(makeError(161, "无法访问本机文档目录"))
            }
            let rel = DocScannerAlgorithms.normalizeRemoteDir(item.remotePath)
            let srcURL = rel == "/" ? baseDir : baseDir.appendingPathComponent(String(rel.dropFirst()))
            do {
                let bytes = try Data(contentsOf: srcURL)
                try bytes.write(to: dest, options: .atomic)
                return .success(dest)
            } catch {
                return .failure(makeError(162, "读取本机文件失败：\(error.localizedDescription)"))
            }

        case .aliyunDrive:
            if CloudDriveOpenApiCodec.isAliyunWebDavBridge(endpoint: activeSource.endpoint) {
                return await downloadWebDavFile(source: activeSource, item: item, dest: dest)
            }
            return await downloadAliyunDriveFile(source: activeSource, item: item, dest: dest)

        case .baiduNetdisk:
            return await downloadBaiduNetdiskFile(source: activeSource, item: item, dest: dest)

        case .oneDrive:
            return await downloadOneDriveFile(source: activeSource, item: item, dest: dest)

        case .quarkDrive:
            if DocUltimateV18Core.isQuarkNativeRestEndpoint(activeSource.endpoint) {
                return await downloadQuarkDriveFile(source: activeSource, item: item, dest: dest)
            }
            return await downloadWebDavFile(source: activeSource, item: item, dest: dest)

        case .tianyiCloud:
            return await downloadTianyiCloudFile(source: activeSource, item: item, dest: dest)

        case .drive115:
            return await download115DriveFile(source: activeSource, item: item, dest: dest)

        case .googleDrive:
            return await downloadGoogleDriveFile(source: activeSource, item: item, dest: dest)

        case .dropbox:
            return await downloadDropboxFile(source: activeSource, item: item, dest: dest)

        case .webDav, .cloudAlist:
            return await downloadWebDavFile(source: activeSource, item: item, dest: dest)

        case .smb:
            return await downloadSmbBridgeFile(source: activeSource, item: item, dest: dest)

        case .emby, .jellyfin:
            return await downloadEmbyJellyfinDocument(source: activeSource, item: item, dest: dest)
        }
    }

    // MARK: - WebDAV Operations

    private static func listWebDavDirectory(
        source: MediaSourceConfig,
        normDir: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let cleanEndpoint = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let (targetURL, basePathPrefix) = buildCloudWebDavURL(endpoint: cleanEndpoint, remotePath: normDir, trailingSlash: true) else {
            let hint = source.kind == .quarkDrive
                ? "请先填写夸克网盘的 OpenList / AList WebDAV 桥接地址（如 http://192.168.1.10:5244/dav）"
                : "网盘地址格式无效，请检查 http:// 或 https:// 配置"
            return .failure(makeError(141, hint))
        }

        var req = URLRequest(url: targetURL)
        req.httpMethod = "PROPFIND"
        req.setValue("1", forHTTPHeaderField: "Depth")
        req.setValue("application/xml; charset=utf-8", forHTTPHeaderField: "Content-Type")
        req.httpBody = Data(#"<?xml version="1.0" encoding="utf-8"?><D:propfind xmlns:D="DAV:"><D:prop><D:resourcetype/><D:getcontentlength/><D:getlastmodified/><D:getcontenttype/></D:prop></D:propfind>"#.utf8)
        applyBasicAuth(to: &req, source: source)

        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse,
                  (200...299).contains(http.statusCode) || http.statusCode == 207 else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(142, "读取网盘目录失败 (HTTP \(code))，请检查账号密码或目录权限"))
            }
            guard data.count <= maxWebDavXmlBytes else {
                return .failure(makeError(143, "网盘目录列表响应体积超出安全上限"))
            }
            let xml = String(data: data, encoding: .utf8) ?? ""
            let items = DocScannerAlgorithms.parseWebDavDocListXML(
                xml,
                sourceId: source.id,
                currentRemoteDir: normDir,
                basePathPrefix: basePathPrefix
            )
            return .success(items)
        } catch {
            return .failure(makeError(144, "连接网盘失败：\(error.localizedDescription)"))
        }
    }

    private static func uploadWebDavFile(
        source: MediaSourceConfig,
        remotePath: String,
        data: Data,
        mimeType: String
    ) async -> Result<String, Error> {
        let cleanEndpoint = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let (targetURL, _) = buildCloudWebDavURL(endpoint: cleanEndpoint, remotePath: remotePath, trailingSlash: false) else {
            return .failure(makeError(153, "网盘上传路径无效"))
        }

        var req = URLRequest(url: targetURL)
        req.httpMethod = "PUT"
        req.httpBody = data
        req.setValue(mimeType.isEmpty ? "application/octet-stream" : mimeType, forHTTPHeaderField: "Content-Type")
        applyBasicAuth(to: &req, source: source)

        do {
            let (_, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(154, "上传网盘失败 (HTTP \(code))，请检查写入权限"))
            }
            return .success(remotePath)
        } catch {
            return .failure(makeError(155, "上传网盘失败：\(error.localizedDescription)"))
        }
    }

    private static func downloadWebDavFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dest: URL
    ) async -> Result<URL, Error> {
        let cleanEndpoint = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let (targetURL, _) = buildCloudWebDavURL(endpoint: cleanEndpoint, remotePath: item.remotePath, trailingSlash: false) else {
            return .failure(makeError(164, "网盘文件地址无效"))
        }

        var req = URLRequest(url: targetURL)
        req.httpMethod = "GET"
        applyBasicAuth(to: &req, source: source)

        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(165, "下载网盘文件失败 (HTTP \(code))"))
            }
            guard data.count <= maxCloudDownloadBytes else {
                return .failure(makeError(166, "文件体积超过 80MB 移动端处理上限"))
            }
            try data.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(167, "下载网盘文件失败：\(error.localizedDescription)"))
        }
    }

    // MARK: - Aliyun Drive OpenAPI (openapi.alipan.com)

    private static func aliyunPostJson(
        baseURL: String,
        path: String,
        token: String,
        body: Data
    ) async -> Result<Data, Error> {
        guard let url = URL(string: "\(baseURL)\(path)") else {
            return .failure(makeError(180, "阿里云盘服务地址无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.httpBody = body
        req.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")

        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse else {
                return .failure(makeError(181, "阿里云盘未返回有效网络响应"))
            }
            if !(200...299).contains(http.statusCode) {
                if let apiErr = CloudDriveOpenApiCodec.parseAliyunApiError(data) {
                    return .failure(apiErr)
                }
                return .failure(makeError(182, "阿里云盘请求失败 (HTTP \(http.statusCode))"))
            }
            return .success(data)
        } catch {
            return .failure(makeError(183, "连接阿里云盘失败：\(error.localizedDescription)"))
        }
    }

    private static func resolveAliyunDriveId(
        source: MediaSourceConfig,
        baseURL: String,
        token: String
    ) async -> Result<String, Error> {
        let manual = source.username.trimmingCharacters(in: .whitespacesAndNewlines)
        if !manual.isEmpty {
            return .success(manual)
        }
        let infoRes = await aliyunPostJson(
            baseURL: baseURL,
            path: "/adrive/v1.0/user/getDriveInfo",
            token: token,
            body: Data("{}".utf8)
        )
        switch infoRes {
        case .failure(let err):
            return .failure(err)
        case .success(let data):
            switch CloudDriveOpenApiCodec.parseAliyunDriveInfoJSON(data) {
            case .success(let info):
                return .success(info.preferredDriveId)
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        }
    }

    private static func resolveAliyunFolderId(
        baseURL: String,
        token: String,
        driveId: String,
        normDir: String,
        hintFolderId: String,
        createIfMissing: Bool
    ) async -> Result<String, Error> {
        if !hintFolderId.isEmpty {
            return .success(hintFolderId)
        }
        if normDir == "/" {
            return .success("root")
        }
        let byPathBody = CloudDriveOpenApiCodec.buildAliyunGetByPathRequestBody(driveId: driveId, filePath: normDir)
        let byPathRes = await aliyunPostJson(
            baseURL: baseURL,
            path: "/adrive/v1.0/openFile/get_by_path",
            token: token,
            body: byPathBody
        )
        if case .success(let data) = byPathRes,
           case .success(let foundId) = CloudDriveOpenApiCodec.parseAliyunFileIdJSON(data) {
            return .success(foundId)
        }
        guard createIfMissing else {
            if case .failure(let err) = byPathRes { return .failure(err) }
            return .failure(makeError(184, "阿里云盘中未找到目录 \(normDir)"))
        }

        // Recursively create missing directory segments
        let segments = normDir.split(separator: "/").map(String.init).filter { !$0.isEmpty }
        var curParentId = "root"
        var curPath = ""
        for seg in segments {
            curPath += "/\(seg)"
            let probeBody = CloudDriveOpenApiCodec.buildAliyunGetByPathRequestBody(driveId: driveId, filePath: curPath)
            let probeRes = await aliyunPostJson(
                baseURL: baseURL,
                path: "/adrive/v1.0/openFile/get_by_path",
                token: token,
                body: probeBody
            )
            if case .success(let data) = probeRes,
               case .success(let existingId) = CloudDriveOpenApiCodec.parseAliyunFileIdJSON(data) {
                curParentId = existingId
                continue
            }
            let createBody = CloudDriveOpenApiCodec.buildAliyunCreateFolderRequestBody(
                driveId: driveId,
                parentFileId: curParentId,
                name: seg
            )
            let createRes = await aliyunPostJson(
                baseURL: baseURL,
                path: "/adrive/v1.0/openFile/create",
                token: token,
                body: createBody
            )
            switch createRes {
            case .failure(let err):
                return .failure(err)
            case .success(let data):
                switch CloudDriveOpenApiCodec.parseAliyunFileIdJSON(data) {
                case .success(let newId):
                    curParentId = newId
                case .failure(let apiErr):
                    return .failure(apiErr)
                }
            }
        }
        return .success(curParentId)
    }

    private static func listAliyunDriveDirectory(
        source: MediaSourceConfig,
        normDir: String,
        hintFolderId: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(185, "请先为阿里云盘填写访问令牌 (Access Token)"))
        }
        let baseURL = CloudDriveOpenApiCodec.resolveAliyunBaseURL(source.endpoint)
        let driveRes = await resolveAliyunDriveId(source: source, baseURL: baseURL, token: token)
        guard case .success(let driveId) = driveRes else {
            if case .failure(let err) = driveRes { return .failure(err) }
            return .failure(makeError(186, "无法获取阿里云盘空间 ID"))
        }

        let folderRes = await resolveAliyunFolderId(
            baseURL: baseURL,
            token: token,
            driveId: driveId,
            normDir: normDir,
            hintFolderId: hintFolderId,
            createIfMissing: false
        )
        guard case .success(let parentFileId) = folderRes else {
            if case .failure(let err) = folderRes { return .failure(err) }
            return .failure(makeError(187, "无法定位阿里云盘目录"))
        }

        let body = CloudDriveOpenApiCodec.buildAliyunListRequestBody(
            driveId: driveId,
            parentFileId: parentFileId,
            limit: 100
        )
        let listRes = await aliyunPostJson(
            baseURL: baseURL,
            path: "/adrive/v1.0/openFile/list",
            token: token,
            body: body
        )
        switch listRes {
        case .failure(let err):
            return .failure(err)
        case .success(let data):
            switch CloudDriveOpenApiCodec.parseAliyunFileListJSON(data, sourceId: source.id, currentRemoteDir: normDir) {
            case .success(let parsed):
                return .success(parsed.items)
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        }
    }

    private static func downloadAliyunDriveFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dest: URL
    ) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(188, "请先为阿里云盘填写访问令牌 (Access Token)"))
        }
        let baseURL = CloudDriveOpenApiCodec.resolveAliyunBaseURL(source.endpoint)
        let driveRes = await resolveAliyunDriveId(source: source, baseURL: baseURL, token: token)
        guard case .success(let driveId) = driveRes else {
            if case .failure(let err) = driveRes { return .failure(err) }
            return .failure(makeError(189, "无法获取阿里云盘空间 ID"))
        }

        var fileId = item.remoteFileId
        if fileId.isEmpty {
            let probeBody = CloudDriveOpenApiCodec.buildAliyunGetByPathRequestBody(driveId: driveId, filePath: item.remotePath)
            let probeRes = await aliyunPostJson(
                baseURL: baseURL,
                path: "/adrive/v1.0/openFile/get_by_path",
                token: token,
                body: probeBody
            )
            if case .success(let data) = probeRes,
               case .success(let resolvedId) = CloudDriveOpenApiCodec.parseAliyunFileIdJSON(data) {
                fileId = resolvedId
            }
        }
        guard !fileId.isEmpty else {
            return .failure(makeError(190, "未能获取阿里云盘文件标识，请刷新目录后重试"))
        }

        let dlReqBody = CloudDriveOpenApiCodec.buildAliyunDownloadUrlRequestBody(driveId: driveId, fileId: fileId)
        let dlUrlRes = await aliyunPostJson(
            baseURL: baseURL,
            path: "/adrive/v1.0/openFile/getDownloadUrl",
            token: token,
            body: dlReqBody
        )
        guard case .success(let urlJsonData) = dlUrlRes else {
            if case .failure(let err) = dlUrlRes { return .failure(err) }
            return .failure(makeError(191, "获取阿里云盘下载地址失败"))
        }
        let parsedUrl = CloudDriveOpenApiCodec.parseAliyunDownloadUrlJSON(urlJsonData)
        guard case .success(let urlStr) = parsedUrl, let downloadURL = URL(string: urlStr) else {
            if case .failure(let apiErr) = parsedUrl { return .failure(apiErr) }
            return .failure(makeError(192, "阿里云盘下载地址无效"))
        }

        var req = URLRequest(url: downloadURL)
        req.httpMethod = "GET"
        do {
            let (data, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(193, "下载阿里云盘文件失败 (HTTP \(code))"))
            }
            guard data.count <= maxCloudDownloadBytes else {
                return .failure(makeError(194, "文件体积超过 80MB 移动端处理上限"))
            }
            try data.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(195, "下载阿里云盘文件失败：\(error.localizedDescription)"))
        }
    }

    private static func uploadAliyunDriveFile(
        source: MediaSourceConfig,
        normDir: String,
        fileName: String,
        data: Data,
        hintFolderId: String
    ) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(196, "请先为阿里云盘填写访问令牌 (Access Token)"))
        }
        let baseURL = CloudDriveOpenApiCodec.resolveAliyunBaseURL(source.endpoint)
        let driveRes = await resolveAliyunDriveId(source: source, baseURL: baseURL, token: token)
        guard case .success(let driveId) = driveRes else {
            if case .failure(let err) = driveRes { return .failure(err) }
            return .failure(makeError(197, "无法获取阿里云盘空间 ID"))
        }

        let folderRes = await resolveAliyunFolderId(
            baseURL: baseURL,
            token: token,
            driveId: driveId,
            normDir: normDir,
            hintFolderId: hintFolderId,
            createIfMissing: true
        )
        guard case .success(let parentFileId) = folderRes else {
            if case .failure(let err) = folderRes { return .failure(err) }
            return .failure(makeError(198, "无法准备阿里云盘目标目录"))
        }

        let chunkSize = 10 * 1024 * 1024
        let partCount = max(1, (data.count + chunkSize - 1) / chunkSize)
        let sha1Hex = Insecure.SHA1.hash(data: data).map { String(format: "%02X", $0) }.joined()
        let createBody = CloudDriveOpenApiCodec.buildAliyunCreateUploadRequestBody(
            driveId: driveId,
            parentFileId: parentFileId,
            fileName: fileName,
            sizeBytes: Int64(data.count),
            partCount: partCount,
            sha1Hex: sha1Hex
        )
        let createRes = await aliyunPostJson(
            baseURL: baseURL,
            path: "/adrive/v1.0/openFile/create",
            token: token,
            body: createBody
        )
        guard case .success(let createData) = createRes else {
            if case .failure(let err) = createRes { return .failure(err) }
            return .failure(makeError(199, "创建阿里云盘上传任务失败"))
        }

        let sessionRes = CloudDriveOpenApiCodec.parseAliyunCreateUploadJSON(createData)
        guard case .success(let session) = sessionRes else {
            if case .failure(let apiErr) = sessionRes { return .failure(apiErr) }
            return .failure(makeError(200, "解析阿里云盘上传凭证失败"))
        }

        let remotePath = normDir == "/" ? "/\(fileName)" : "\(normDir)/\(fileName)"
        if session.rapidUpload {
            return .success(remotePath)
        }

        let sortedParts = session.parts.sorted { $0.partNumber < $1.partNumber }
        guard sortedParts.count >= partCount else {
            return .failure(makeError(201, "阿里云盘返回的分片上传地址不完整"))
        }

        for idx in 0..<partCount {
            let start = idx * chunkSize
            let end = min(data.count, start + chunkSize)
            let slice = start < end ? data.subdata(in: start..<end) : Data()
            guard let partURL = URL(string: sortedParts[idx].uploadUrl) else {
                return .failure(makeError(202, "阿里云盘分片上传地址无效"))
            }
            var putReq = URLRequest(url: partURL)
            putReq.httpMethod = "PUT"
            putReq.httpBody = slice
            do {
                let (_, putResp) = try await cdnSession.data(for: putReq)
                guard let http = putResp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                    let code = (putResp as? HTTPURLResponse)?.statusCode ?? -1
                    return .failure(makeError(203, "阿里云盘分片 \(idx + 1) 上传失败 (HTTP \(code))"))
                }
            } catch {
                return .failure(makeError(204, "阿里云盘数据上传中断：\(error.localizedDescription)"))
            }
        }

        let completeBody = CloudDriveOpenApiCodec.buildAliyunCompleteUploadRequestBody(
            driveId: driveId,
            fileId: session.fileId,
            uploadId: session.uploadId
        )
        let completeRes = await aliyunPostJson(
            baseURL: baseURL,
            path: "/adrive/v1.0/openFile/complete",
            token: token,
            body: completeBody
        )
        switch completeRes {
        case .success:
            return .success(remotePath)
        case .failure(let err):
            return .failure(err)
        }
    }

    // MARK: - Baidu Netdisk OpenAPI (pan.baidu.com/rest/2.0/xpan/* + d.pcs.baidu.com)

    private static func listBaiduNetdiskDirectory(
        source: MediaSourceConfig,
        normDir: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(210, "请先为百度网盘填写访问令牌 (Access Token)"))
        }
        guard let url = CloudDriveOpenApiCodec.buildBaiduListURL(
            baseEndpoint: source.endpoint,
            dir: normDir,
            accessToken: token,
            start: 0,
            limit: 100
        ) else {
            return .failure(makeError(211, "百度网盘目录查询地址无效"))
        }

        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.setValue("pan.baidu.com", forHTTPHeaderField: "User-Agent")

        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(212, "读取百度网盘目录失败 (HTTP \(code))"))
            }
            switch CloudDriveOpenApiCodec.parseBaiduFileListJSON(data, sourceId: source.id) {
            case .success(let items):
                return .success(items)
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        } catch {
            return .failure(makeError(213, "连接百度网盘失败：\(error.localizedDescription)"))
        }
    }

    private static func downloadBaiduNetdiskFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dest: URL
    ) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(214, "请先为百度网盘填写访问令牌 (Access Token)"))
        }

        var targetFsId = item.fsId
        if targetFsId <= 0, let parsed = Int64(item.remoteFileId), parsed > 0 {
            targetFsId = parsed
        }
        if targetFsId <= 0 {
            let parent = DocScannerAlgorithms.parentRemoteDir(item.remotePath)
            if case .success(let siblings) = await listBaiduNetdiskDirectory(source: source, normDir: parent),
               let matched = siblings.first(where: { $0.remotePath == item.remotePath && $0.fsId > 0 }) {
                targetFsId = matched.fsId
            }
        }
        guard targetFsId > 0 else {
            return .failure(makeError(215, "未能获取百度网盘文件编号，请刷新目录后重试"))
        }

        guard let metaURL = CloudDriveOpenApiCodec.buildBaiduFileMetasURL(
            baseEndpoint: source.endpoint,
            fsId: targetFsId,
            accessToken: token
        ) else {
            return .failure(makeError(216, "百度网盘文件查询地址无效"))
        }

        var metaReq = URLRequest(url: metaURL)
        metaReq.httpMethod = "GET"
        metaReq.setValue("pan.baidu.com", forHTTPHeaderField: "User-Agent")

        let dlink: String
        do {
            let (metaData, metaResp) = try await cloudSession.data(for: metaReq)
            guard let http = metaResp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (metaResp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(217, "查询百度网盘下载链接失败 (HTTP \(code))"))
            }
            switch CloudDriveOpenApiCodec.parseBaiduFileMetasDlinkJSON(metaData) {
            case .success(let link):
                dlink = link
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        } catch {
            return .failure(makeError(218, "查询百度网盘文件失败：\(error.localizedDescription)"))
        }

        guard let dlURL = CloudDriveOpenApiCodec.buildBaiduDlinkDownloadURL(dlink: dlink, accessToken: token) else {
            return .failure(makeError(219, "百度网盘下载地址格式无效"))
        }

        var dlReq = URLRequest(url: dlURL)
        dlReq.httpMethod = "GET"
        dlReq.setValue("pan.baidu.com", forHTTPHeaderField: "User-Agent")

        do {
            let (data, resp) = try await cdnSession.data(for: dlReq)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(220, "下载百度网盘文件失败 (HTTP \(code))"))
            }
            guard data.count <= maxCloudDownloadBytes else {
                return .failure(makeError(221, "文件体积超过 80MB 移动端处理上限"))
            }
            try data.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(222, "下载百度网盘文件失败：\(error.localizedDescription)"))
        }
    }

    private static func uploadBaiduNetdiskFile(
        source: MediaSourceConfig,
        remotePath: String,
        fileName: String,
        data: Data
    ) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(223, "请先为百度网盘填写访问令牌 (Access Token)"))
        }

        let sliceSize = 4 * 1024 * 1024
        var slices: [Data] = []
        if data.isEmpty {
            slices.append(Data())
        } else {
            var offset = 0
            while offset < data.count {
                let end = min(data.count, offset + sliceSize)
                slices.append(data.subdata(in: offset..<end))
                offset = end
            }
        }

        let md5List: [String] = slices.map { slice in
            Insecure.MD5.hash(data: slice).map { String(format: "%02x", $0) }.joined()
        }
        guard let blockListData = try? JSONSerialization.data(withJSONObject: md5List),
              let blockListJson = String(data: blockListData, encoding: .utf8) else {
            return .failure(makeError(224, "生成百度网盘分片校验列表失败"))
        }

        // Step 1: Precreate
        guard let precreateURL = CloudDriveOpenApiCodec.buildBaiduPrecreateURL(
            baseEndpoint: source.endpoint,
            accessToken: token
        ) else {
            return .failure(makeError(225, "百度网盘预上传地址无效"))
        }
        var preReq = URLRequest(url: precreateURL)
        preReq.httpMethod = "POST"
        preReq.setValue("application/x-www-form-urlencoded; charset=utf-8", forHTTPHeaderField: "Content-Type")
        preReq.setValue("pan.baidu.com", forHTTPHeaderField: "User-Agent")
        preReq.httpBody = CloudDriveOpenApiCodec.buildFormURLEncodedBody([
            ("path", remotePath),
            ("size", String(data.count)),
            ("isdir", "0"),
            ("autoinit", "1"),
            ("rtype", "1"),
            ("block_list", blockListJson)
        ])

        let session: BaiduPrecreateSession
        do {
            let (preData, preResp) = try await cloudSession.data(for: preReq)
            guard let http = preResp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (preResp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(226, "百度网盘预上传失败 (HTTP \(code))"))
            }
            switch CloudDriveOpenApiCodec.parseBaiduPrecreateJSON(preData) {
            case .success(let s):
                session = s
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        } catch {
            return .failure(makeError(227, "百度网盘预上传失败：\(error.localizedDescription)"))
        }

        if session.returnType == 2 {
            return .success(session.path.isEmpty ? remotePath : session.path)
        }
        guard !session.uploadId.isEmpty else {
            return .failure(makeError(228, "百度网盘未返回上传会话编号"))
        }

        // Step 2: Upload each needed slice to d.pcs.baidu.com/rest/2.0/pcs/superfile2
        let targetIndices = session.blockList.isEmpty ? Array(0..<slices.count) : session.blockList
        for partSeq in targetIndices {
            guard partSeq >= 0, partSeq < slices.count else { continue }
            guard let sliceURL = CloudDriveOpenApiCodec.buildBaiduSuperfileUploadURL(
                remotePath: remotePath,
                uploadId: session.uploadId,
                partSeq: partSeq,
                accessToken: token
            ) else {
                return .failure(makeError(229, "百度网盘分片上传地址无效"))
            }
            let boundary = "PinShotBoundary-\(UUID().uuidString.replacingOccurrences(of: "-", with: ""))"
            var formBody = Data()
            formBody.append(Data("--\(boundary)\r\n".utf8))
            formBody.append(Data("Content-Disposition: form-data; name=\"file\"; filename=\"\(fileName)\"\r\n".utf8))
            formBody.append(Data("Content-Type: application/octet-stream\r\n\r\n".utf8))
            formBody.append(slices[partSeq])
            formBody.append(Data("\r\n--\(boundary)--\r\n".utf8))

            var sliceReq = URLRequest(url: sliceURL)
            sliceReq.httpMethod = "POST"
            sliceReq.httpBody = formBody
            sliceReq.setValue("multipart/form-data; boundary=\(boundary)", forHTTPHeaderField: "Content-Type")
            sliceReq.setValue("pan.baidu.com", forHTTPHeaderField: "User-Agent")

            do {
                let (_, sliceResp) = try await cdnSession.data(for: sliceReq)
                guard let http = sliceResp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                    let code = (sliceResp as? HTTPURLResponse)?.statusCode ?? -1
                    return .failure(makeError(230, "百度网盘分片 \(partSeq + 1) 上传失败 (HTTP \(code))"))
                }
            } catch {
                return .failure(makeError(231, "百度网盘分片上传失败：\(error.localizedDescription)"))
            }
        }

        // Step 3: Create / Finalize
        guard let createURL = CloudDriveOpenApiCodec.buildBaiduCreateURL(
            baseEndpoint: source.endpoint,
            accessToken: token
        ) else {
            return .failure(makeError(232, "百度网盘合并文件地址无效"))
        }
        var createReq = URLRequest(url: createURL)
        createReq.httpMethod = "POST"
        createReq.setValue("application/x-www-form-urlencoded; charset=utf-8", forHTTPHeaderField: "Content-Type")
        createReq.setValue("pan.baidu.com", forHTTPHeaderField: "User-Agent")
        createReq.httpBody = CloudDriveOpenApiCodec.buildFormURLEncodedBody([
            ("path", remotePath),
            ("size", String(data.count)),
            ("isdir", "0"),
            ("uploadid", session.uploadId),
            ("rtype", "1"),
            ("block_list", blockListJson)
        ])

        do {
            let (createData, createResp) = try await cloudSession.data(for: createReq)
            guard let http = createResp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (createResp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(233, "百度网盘合并提交失败 (HTTP \(code))"))
            }
            switch CloudDriveOpenApiCodec.parseBaiduCreateFileJSON(createData) {
            case .success(let finalPath):
                return .success(finalPath.isEmpty ? remotePath : finalPath)
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        } catch {
            return .failure(makeError(234, "百度网盘合并提交失败：\(error.localizedDescription)"))
        }
    }

    // MARK: - Private Helpers

    static func makeError(_ code: Int, _ message: String) -> NSError {
        NSError(domain: "PinShotDocScanner", code: code, userInfo: [NSLocalizedDescriptionKey: message])
    }

    private static func rotateImage(_ image: UIImage, degrees: Int) -> UIImage {
        let rot = ((degrees % 360) + 360) % 360
        guard rot != 0 else { return image }
        let swapDims = rot == 90 || rot == 270
        let newSize = swapDims ? CGSize(width: image.size.height, height: image.size.width) : image.size
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = true
        return UIGraphicsImageRenderer(size: newSize, format: fmt).image { ctx in
            let cg = ctx.cgContext
            UIColor.white.setFill()
            cg.fill(CGRect(origin: .zero, size: newSize))
            cg.translateBy(x: newSize.width * 0.5, y: newSize.height * 0.5)
            cg.rotate(by: CGFloat(rot) * .pi / 180.0)
            image.draw(in: CGRect(x: -image.size.width * 0.5, y: -image.size.height * 0.5, width: image.size.width, height: image.size.height))
        }
    }

    private static func drawSignatureStrokes(_ strokes: [[NormPoint]], canvasSize: CGSize) {
        let ink = UIColor(red: 0.08, green: 0.13, blue: 0.28, alpha: 0.96)
        ink.setStroke()
        // Stamp signature cleanly in the bottom-right signature area of the scanned document
        let sigRect = CGRect(
            x: canvasSize.width * 0.56,
            y: canvasSize.height * 0.78,
            width: canvasSize.width * 0.38,
            height: canvasSize.height * 0.16
        )
        let width = max(2.8, min(canvasSize.width, canvasSize.height) * 0.0042)
        for stroke in strokes where stroke.count >= 2 {
            let path = UIBezierPath()
            path.lineWidth = width
            path.lineCapStyle = .round
            path.lineJoinStyle = .round
            path.move(to: CGPoint(
                x: sigRect.minX + stroke[0].x * sigRect.width,
                y: sigRect.minY + stroke[0].y * sigRect.height
            ))
            for pt in stroke.dropFirst() {
                path.addLine(to: CGPoint(
                    x: sigRect.minX + pt.x * sigRect.width,
                    y: sigRect.minY + pt.y * sigRect.height
                ))
            }
            path.stroke()
        }
    }

    private static func drawDocumentWatermark(_ text: String, in cg: CGContext, canvasSize: CGSize) {
        let fontSize = max(18.0, min(52.0, min(canvasSize.width, canvasSize.height) / 26.0))
        let attrs: [NSAttributedString.Key: Any] = [
            .font: UIFont.systemFont(ofSize: fontSize, weight: .semibold),
            .foregroundColor: UIColor(red: 0.22, green: 0.28, blue: 0.38, alpha: 0.18)
        ]
        let nsText = text as NSString
        let textSize = nsText.size(withAttributes: attrs)
        cg.saveGState()
        cg.translateBy(x: canvasSize.width * 0.5, y: canvasSize.height * 0.5)
        cg.rotate(by: -0.45)
        cg.translateBy(x: -canvasSize.width * 0.5, y: -canvasSize.height * 0.5)
        let stepX = max(220.0, textSize.width + 120.0)
        let stepY = max(140.0, textSize.height * 4.5)
        var y = -canvasSize.height * 0.35
        while y < canvasSize.height * 1.35 {
            var x = -canvasSize.width * 0.35
            while x < canvasSize.width * 1.35 {
                nsText.draw(at: CGPoint(x: x, y: y), withAttributes: attrs)
                x += stepX
            }
            y += stepY
        }
        cg.restoreGState()
    }

    private static func applyWatermarkOnly(to image: UIImage, text: String) -> UIImage {
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = true
        return UIGraphicsImageRenderer(size: image.size, format: fmt).image { ctx in
            image.draw(in: CGRect(origin: .zero, size: image.size))
            drawDocumentWatermark(text, in: ctx.cgContext, canvasSize: image.size)
        }
    }

    static func sanitizeFileName(_ raw: String, fallbackExt: String) -> String {
        let bad = CharacterSet(charactersIn: "\\/:*?\"<>|\r\n")
        let cleaned = raw
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .components(separatedBy: bad)
            .joined(separator: "_")
        if cleaned.isEmpty {
            return "PinShot_Doc_\(Int(Date().timeIntervalSince1970)).\(fallbackExt)"
        }
        return cleaned
    }

    private static func applyBasicAuth(to request: inout URLRequest, source: MediaSourceConfig) {
        if !source.username.isEmpty || !source.secret.isEmpty {
            let raw = Data("\(source.username):\(source.secret)".utf8).base64EncodedString()
            request.setValue("Basic \(raw)", forHTTPHeaderField: "Authorization")
        }
    }

    private static func buildCloudWebDavURL(
        endpoint: String,
        remotePath: String,
        trailingSlash: Bool
    ) -> (URL, String)? {
        guard let baseURL = URL(string: endpoint),
              let scheme = baseURL.scheme?.lowercased(),
              scheme == "http" || scheme == "https" else {
            return nil
        }
        let basePath = baseURL.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let norm = DocScannerAlgorithms.normalizeRemoteDir(remotePath)
        let combined: String
        if basePath.isEmpty {
            combined = norm
        } else if norm == "/" {
            combined = "/\(basePath)"
        } else if norm.lowercased() == "/\(basePath.lowercased())" || norm.lowercased().hasPrefix("/\(basePath.lowercased())/") {
            combined = norm
        } else {
            combined = "/\(basePath)\(norm)"
        }
        guard let url = MediaSourceScraper.buildWebDavURL(baseEndpoint: endpoint, path: combined, trailingSlash: trailingSlash) else {
            return nil
        }
        return (url, basePath)
    }

    private static func listLocalDocumentsDirectory(
        source: MediaSourceConfig,
        remoteDir: String
    ) -> Result<[CloudDriveDocItem], Error> {
        guard let baseDir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else {
            return .failure(makeError(145, "无法读取本机文档目录"))
        }
        let targetDir = remoteDir == "/" ? baseDir : baseDir.appendingPathComponent(String(remoteDir.dropFirst()), isDirectory: true)
        do {
            let urls = try FileManager.default.contentsOfDirectory(
                at: targetDir,
                includingPropertiesForKeys: [.isDirectoryKey, .fileSizeKey, .contentModificationDateKey],
                options: [.skipsHiddenFiles]
            )
            let items: [CloudDriveDocItem] = urls.enumerated().compactMap { idx, fileURL -> CloudDriveDocItem? in
                let vals = try? fileURL.resourceValues(forKeys: [.isDirectoryKey, .fileSizeKey, .contentModificationDateKey])
                let isDir = vals?.isDirectory ?? false
                let name = fileURL.lastPathComponent
                let ext = isDir ? "" : fileURL.pathExtension.lowercased()
                let relPath = remoteDir == "/" ? "/\(name)" : "\(remoteDir)/\(name)"
                let size = Int64(vals?.fileSize ?? 0)
                let modMs = Int64((vals?.contentModificationDate?.timeIntervalSince1970 ?? 0) * 1000.0)
                let mime = isDir ? "inode/directory" : (UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream")
                return CloudDriveDocItem(
                    id: "\(source.id)_loc_\(idx)_\(name)",
                    sourceId: source.id,
                    name: name,
                    remotePath: relPath,
                    isDirectory: isDir,
                    sizeBytes: size,
                    modifiedMs: modMs,
                    mimeType: mime,
                    ext: ext
                )
            }
            return .success(DocScannerAlgorithms.filterCloudDocs(items, filter: .all, query: ""))
        } catch {
            return .failure(makeError(146, "读取本机目录失败：\(error.localizedDescription)"))
        }
    }

    // MARK: - 7. v1.18 Direct Connectors: Emby / Jellyfin, SMB Bridge, Quark, Tianyi, 115, Google Drive, Dropbox

    private static func listEmbyJellyfinDocDirectory(
        source: MediaSourceConfig,
        parentId: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let token = source.secret.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let usersURL = URL(string: "\(base)/Users") else {
            return .failure(makeError(240, "Emby / Jellyfin 服务器地址无效"))
        }
        var uReq = URLRequest(url: usersURL)
        uReq.httpMethod = "GET"
        if !token.isEmpty { uReq.setValue(token, forHTTPHeaderField: "X-Emby-Token") }
        do {
            let (uData, uResp) = try await cloudSession.data(for: uReq)
            guard let http = uResp as? HTTPURLResponse, (200...299).contains(http.statusCode),
                  let users = try? JSONSerialization.jsonObject(with: uData) as? [[String: Any]],
                  let userId = users.first?["Id"] as? String,
                  let listURL = MediaSourceScraper.buildEmbyDocBrowseURL(baseEndpoint: base, userId: userId, parentId: parentId) else {
                return .failure(makeError(241, "连接 Emby / Jellyfin 失败，请核对地址与 API Key"))
            }
            var lReq = URLRequest(url: listURL)
            lReq.httpMethod = "GET"
            if !token.isEmpty { lReq.setValue(token, forHTTPHeaderField: "X-Emby-Token") }
            let (lData, lResp) = try await cloudSession.data(for: lReq)
            guard let lHttp = lResp as? HTTPURLResponse, (200...299).contains(lHttp.statusCode) else {
                return .failure(makeError(242, "读取 Emby / Jellyfin 资源列表失败"))
            }
            return .success(DocUltimateV18Core.parseEmbyDocItemsJSON(lData, sourceId: source.id))
        } catch {
            return .failure(makeError(243, "连接 Emby / Jellyfin 失败：\(error.localizedDescription)"))
        }
    }

    private static func downloadEmbyJellyfinDocument(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dest: URL
    ) async -> Result<URL, Error> {
        let token = source.secret.trimmingCharacters(in: .whitespacesAndNewlines)
        let itemId = item.remoteFileId.isEmpty ? item.id.replacingOccurrences(of: "\(source.id)_emby_", with: "") : item.remoteFileId
        guard let dlURL = MediaSourceScraper.buildEmbyDownloadURL(
            baseEndpoint: source.endpoint,
            itemId: itemId,
            apiKey: token
        ) else {
            return .failure(makeError(244, "Emby / Jellyfin 下载地址构建失败，请核对服务器配置与项目 ID"))
        }
        var req = URLRequest(url: dlURL)
        req.httpMethod = "GET"
        if !token.isEmpty {
            req.setValue(token, forHTTPHeaderField: "X-Emby-Token")
        }
        do {
            let (data, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(245, "从 Emby / Jellyfin 下载文件失败 (HTTP \(code))"))
            }
            guard data.count <= maxCloudDownloadBytes else {
                return .failure(makeError(246, "文件体积超过 80MB 移动端处理上限"))
            }
            try data.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(247, "下载 Emby / Jellyfin 文件失败：\(error.localizedDescription)"))
        }
    }

    private static func resolveSmbHttpBridgeEndpoint(_ source: MediaSourceConfig) -> String? {
        let ep = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        if ep.lowercased().hasPrefix("http://") || ep.lowercased().hasPrefix("https://") {
            return ep
        }
        // Derive optional NAS WebDAV bridge from smb://host/share -> http://host:5005/share
        let norm = MediaSourceScraper.normalizeSmbURL(ep)
        guard norm.lowercased().hasPrefix("smb://") else { return nil }
        let body = String(norm.dropFirst(6)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let segs = body.split(separator: "/").map(String.init)
        guard let host = segs.first, !host.isEmpty else { return nil }
        let rest = segs.dropFirst().joined(separator: "/")
        return rest.isEmpty ? "http://\(host):5005" : "http://\(host):5005/\(rest)"
    }

    private static func listSmbBridgeDirectory(
        source: MediaSourceConfig,
        normDir: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let ep = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        // 1) Local mounted FileProvider / Apple Files fallback
        if ep.hasPrefix("/") || ep.hasPrefix("file://") {
            let baseURL = ep.hasPrefix("file://") ? (URL(string: ep) ?? URL(fileURLWithPath: ep)) : URL(fileURLWithPath: ep)
            let target = normDir == "/" ? baseURL : baseURL.appendingPathComponent(String(normDir.dropFirst()), isDirectory: true)
            let scoped = target.startAccessingSecurityScopedResource()
            defer { if scoped { target.stopAccessingSecurityScopedResource() } }
            if let urls = try? FileManager.default.contentsOfDirectory(at: target, includingPropertiesForKeys: [.isDirectoryKey, .fileSizeKey], options: [.skipsHiddenFiles]) {
                let items: [CloudDriveDocItem] = urls.enumerated().map { idx, u in
                    let vals = try? u.resourceValues(forKeys: [.isDirectoryKey, .fileSizeKey])
                    let isDir = vals?.isDirectory ?? false
                    let name = u.lastPathComponent
                    let ext = isDir ? "" : u.pathExtension.lowercased()
                    return CloudDriveDocItem(
                        id: "\(source.id)_smb_\(idx)_\(name)",
                        sourceId: source.id,
                        name: name,
                        remotePath: normDir == "/" ? "/\(name)" : "\(normDir)/\(name)",
                        isDirectory: isDir,
                        sizeBytes: Int64(vals?.fileSize ?? 0),
                        modifiedMs: 0,
                        mimeType: isDir ? "inode/directory" : CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(name),
                        ext: ext,
                        remoteFileId: u.path
                    )
                }
                return .success(items)
            }
        }
        // 2) Explicit HTTP / WebDAV endpoint configured on SMB source
        if ep.lowercased().hasPrefix("http://") || ep.lowercased().hasPrefix("https://") {
            return await listWebDavDirectory(source: source, normDir: normDir)
        }
        // 3) Direct SMB2 over TCP port 445 via Network.framework NWConnection
        #if canImport(Network)
        if case .success(let spec) = Smb2WireCodecV18.parseSmbEndpoint(
            endpoint: ep,
            usernameHint: source.username,
            rootPathHint: ""
        ) {
            let directRes = await IosSmb2NetworkClient.listDirectory(
                spec: spec,
                password: source.secret,
                sourceId: source.id,
                normDir: normDir
            )
            if case .success = directRes {
                return directRes
            }
            // Optional NAS WebDAV port 5005 fallback if TCP 445 is blocked on current network
            if let bridge = resolveSmbHttpBridgeEndpoint(source) {
                var bridgedSource = source
                bridgedSource.endpoint = bridge
                let fallback = await listWebDavDirectory(source: bridgedSource, normDir: normDir)
                if case .success = fallback { return fallback }
            }
            return directRes
        }
        #endif
        if let bridge = resolveSmbHttpBridgeEndpoint(source) {
            var bridgedSource = source
            bridgedSource.endpoint = bridge
            return await listWebDavDirectory(source: bridgedSource, normDir: normDir)
        }
        return .failure(makeError(248, "请输入有效的 SMB 局域网地址（如 smb://192.168.1.10/Documents）或从系统「文件」打开挂载目录"))
    }

    private static func uploadSmbBridgeFile(
        source: MediaSourceConfig,
        remotePath: String,
        data: Data,
        mimeType: String
    ) async -> Result<String, Error> {
        let ep = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        if ep.hasPrefix("/") || ep.hasPrefix("file://") {
            let baseURL = ep.hasPrefix("file://") ? (URL(string: ep) ?? URL(fileURLWithPath: ep)) : URL(fileURLWithPath: ep)
            let dest = baseURL.appendingPathComponent(String(DocScannerAlgorithms.normalizeRemoteDir(remotePath).dropFirst()))
            let scoped = baseURL.startAccessingSecurityScopedResource()
            defer { if scoped { baseURL.stopAccessingSecurityScopedResource() } }
            do {
                try FileManager.default.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
                try data.write(to: dest, options: .atomic)
                return .success(dest.path)
            } catch {
                return .failure(makeError(249, "写入 SMB 挂载目录失败：\(error.localizedDescription)"))
            }
        }
        if ep.lowercased().hasPrefix("http://") || ep.lowercased().hasPrefix("https://") {
            return await uploadWebDavFile(source: source, remotePath: remotePath, data: data, mimeType: mimeType)
        }
        #if canImport(Network)
        if case .success(let spec) = Smb2WireCodecV18.parseSmbEndpoint(
            endpoint: ep,
            usernameHint: source.username,
            rootPathHint: ""
        ) {
            let directRes = await IosSmb2NetworkClient.writeFile(
                spec: spec,
                password: source.secret,
                remotePath: remotePath,
                data: data
            )
            if case .success = directRes {
                return directRes
            }
            if let bridge = resolveSmbHttpBridgeEndpoint(source) {
                var bridgedSource = source
                bridgedSource.endpoint = bridge
                let fallback = await uploadWebDavFile(source: bridgedSource, remotePath: remotePath, data: data, mimeType: mimeType)
                if case .success = fallback { return fallback }
            }
            return directRes
        }
        #endif
        if let bridge = resolveSmbHttpBridgeEndpoint(source) {
            var bridgedSource = source
            bridgedSource.endpoint = bridge
            return await uploadWebDavFile(source: bridgedSource, remotePath: remotePath, data: data, mimeType: mimeType)
        }
        return .failure(makeError(250, "SMB 写入失败，请确认主机/共享名/账号密码及 TCP 445 局域网访问权限"))
    }

    private static func downloadSmbBridgeFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dest: URL
    ) async -> Result<URL, Error> {
        // 1) Direct FileProvider / mounted local file path fallback
        if !item.remoteFileId.isEmpty && item.remoteFileId.hasPrefix("/") && FileManager.default.fileExists(atPath: item.remoteFileId) {
            let srcURL = URL(fileURLWithPath: item.remoteFileId)
            let scoped = srcURL.startAccessingSecurityScopedResource()
            defer { if scoped { srcURL.stopAccessingSecurityScopedResource() } }
            do {
                let bytes = try Data(contentsOf: srcURL)
                try bytes.write(to: dest, options: .atomic)
                return .success(dest)
            } catch {
                return .failure(makeError(251, "读取 SMB 共享文件失败：\(error.localizedDescription)"))
            }
        }
        let ep = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        if ep.lowercased().hasPrefix("http://") || ep.lowercased().hasPrefix("https://") {
            return await downloadWebDavFile(source: source, item: item, dest: dest)
        }
        // 2) Direct SMB2 over TCP port 445 via Network.framework NWConnection
        #if canImport(Network)
        if case .success(let spec) = Smb2WireCodecV18.parseSmbEndpoint(
            endpoint: ep,
            usernameHint: source.username,
            rootPathHint: ""
        ) {
            let directRes = await IosSmb2NetworkClient.downloadFile(
                spec: spec,
                password: source.secret,
                remotePath: item.remotePath,
                dest: dest,
                maxBytes: maxCloudDownloadBytes
            )
            if case .success = directRes {
                return directRes
            }
            if let bridge = resolveSmbHttpBridgeEndpoint(source) {
                var bridgedSource = source
                bridgedSource.endpoint = bridge
                let fallback = await downloadWebDavFile(source: bridgedSource, item: item, dest: dest)
                if case .success = fallback { return fallback }
            }
            return directRes
        }
        #endif
        // 3) HTTP / WebDAV NAS bridge download
        if let bridge = resolveSmbHttpBridgeEndpoint(source) {
            var bridgedSource = source
            bridgedSource.endpoint = bridge
            return await downloadWebDavFile(source: bridgedSource, item: item, dest: dest)
        }
        return .failure(makeError(252, "无法通过 SMB2 (TCP 445) 拉取该文档，请检查主机地址与共享权限"))
    }

    // --- Quark Drive Native REST ---

    private static func listQuarkDriveDirectory(
        source: MediaSourceConfig,
        normDir: String,
        hintFolderId: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else { return .failure(makeError(255, "请先完成夸克网盘授权或填写访问令牌")) }
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://drive-pc.quark.cn" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let pdir = hintFolderId.isEmpty ? "0" : hintFolderId
        guard let url = URL(string: "\(base)/1/clouddrive/file/sort?pr=ucpro&fr=pc&pdir_fid=\(pdir)&_page=1&_size=100&_sort=file_type:asc,updated_at:desc") else {
            return .failure(makeError(256, "夸克网盘接口地址无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        if token.contains("=") { req.setValue(token, forHTTPHeaderField: "Cookie") }
        else { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(257, "读取夸克网盘目录失败"))
            }
            return DocUltimateV18Core.parseQuarkListJSON(data, sourceId: source.id, currentDir: normDir)
        } catch {
            return .failure(makeError(258, "连接夸克网盘失败：\(error.localizedDescription)"))
        }
    }

    private static func downloadQuarkDriveFile(source: MediaSourceConfig, item: CloudDriveDocItem, dest: URL) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://drive-pc.quark.cn" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard !token.isEmpty, !item.remoteFileId.isEmpty, let url = URL(string: "\(base)/1/clouddrive/file/download?pr=ucpro&fr=pc") else {
            return .failure(makeError(259, "夸克网盘文件标识或令牌无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        if token.contains("=") { req.setValue(token, forHTTPHeaderField: "Cookie") }
        else { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["fids": [item.remoteFileId]])
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
                  let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let arr = root["data"] as? [[String: Any]],
                  let dlStr = arr.first?["download_url"] as? String,
                  let dlURL = URL(string: dlStr) else {
                return .failure(makeError(260, "获取夸克网盘直链失败"))
            }
            var dlReq = URLRequest(url: dlURL)
            if token.contains("=") { dlReq.setValue(token, forHTTPHeaderField: "Cookie") }
            else { dlReq.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
            let (bytes, dlResp) = try await cdnSession.data(for: dlReq)
            guard let dHttp = dlResp as? HTTPURLResponse, (200...299).contains(dHttp.statusCode), bytes.count <= maxCloudDownloadBytes else {
                return .failure(makeError(261, "下载夸克网盘文档失败"))
            }
            try bytes.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(262, "下载夸克网盘文档失败：\(error.localizedDescription)"))
        }
    }

    private static func uploadQuarkDriveFile(source: MediaSourceConfig, remotePath: String, fileName: String, data: Data, parentId: String) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://drive-pc.quark.cn" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard !token.isEmpty, let preURL = URL(string: "\(base)/1/clouddrive/file/upload/pre?pr=ucpro&fr=pc") else {
            return .failure(makeError(263, "夸克网盘上传配置无效"))
        }
        var req = URLRequest(url: preURL)
        req.httpMethod = "POST"
        req.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        if token.contains("=") { req.setValue(token, forHTTPHeaderField: "Cookie") }
        else { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        req.httpBody = try? JSONSerialization.data(withJSONObject: [
            "pdir_fid": parentId.isEmpty ? "0" : parentId,
            "file_name": fileName,
            "size": data.count,
            "format_type": CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(fileName)
        ])
        do {
            let (preData, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
                  let root = try? JSONSerialization.jsonObject(with: preData) as? [String: Any],
                  let d = root["data"] as? [String: Any],
                  let uploadUrlStr = (d["upload_url"] as? String) ?? (d["put_url"] as? String),
                  let putURL = URL(string: uploadUrlStr) else {
                return .failure(makeError(264, "夸克网盘预上传初始化失败"))
            }
            var putReq = URLRequest(url: putURL)
            putReq.httpMethod = "PUT"
            putReq.httpBody = data
            let (_, pResp) = try await cdnSession.data(for: putReq)
            guard let pHttp = pResp as? HTTPURLResponse, (200...299).contains(pHttp.statusCode) else {
                return .failure(makeError(265, "上传至夸克网盘失败"))
            }
            return .success(remotePath)
        } catch {
            return .failure(makeError(266, "上传至夸克网盘失败：\(error.localizedDescription)"))
        }
    }

    // --- Tianyi Cloud Native REST ---

    private static func listTianyiCloudDirectory(source: MediaSourceConfig, normDir: String, hintFolderId: String) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else { return .failure(makeError(267, "请先完成天翼云盘授权或填写访问令牌")) }
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://api.cloud.189.cn" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let fid = hintFolderId.isEmpty ? "-11" : hintFolderId
        guard let url = URL(string: "\(base)/open/file/listFiles.action?folderId=\(fid)&pageNum=1&pageSize=100") else {
            return .failure(makeError(268, "天翼云盘目录地址无效"))
        }
        var req = URLRequest(url: url)
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(269, "读取天翼云盘目录失败"))
            }
            return DocUltimateV18Core.parseTianyiListJSON(data, sourceId: source.id, currentDir: normDir)
        } catch {
            return .failure(makeError(270, "连接天翼云盘失败：\(error.localizedDescription)"))
        }
    }

    private static func downloadTianyiCloudFile(source: MediaSourceConfig, item: CloudDriveDocItem, dest: URL) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://api.cloud.189.cn" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard !token.isEmpty, !item.remoteFileId.isEmpty,
              let url = URL(string: "\(base)/open/file/getFileDownloadUrl.action?fileId=\(item.remoteFileId)") else {
            return .failure(makeError(271, "天翼云盘文件 ID 或令牌无效"))
        }
        var req = URLRequest(url: url)
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
                  let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let dlStr = (root["fileDownloadUrl"] as? String) ?? ((root["data"] as? [String: Any])?["url"] as? String),
                  let dlURL = URL(string: dlStr) else {
                return .failure(makeError(272, "获取天翼云盘下载地址失败"))
            }
            let (bytes, dlResp) = try await cdnSession.data(from: dlURL)
            guard let dHttp = dlResp as? HTTPURLResponse, (200...299).contains(dHttp.statusCode), bytes.count <= maxCloudDownloadBytes else {
                return .failure(makeError(273, "下载天翼云盘文档失败"))
            }
            try bytes.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(274, "下载天翼云盘文档失败：\(error.localizedDescription)"))
        }
    }

    private static func uploadTianyiCloudFile(source: MediaSourceConfig, remotePath: String, fileName: String, data: Data, mimeType: String) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://api.cloud.189.cn" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard !token.isEmpty, let url = URL(string: "\(base)/open/file/upload?fileName=\(fileName.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? fileName)") else {
            return .failure(makeError(275, "天翼云盘上传地址无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "PUT"
        req.httpBody = data
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue(mimeType.isEmpty ? "application/octet-stream" : mimeType, forHTTPHeaderField: "Content-Type")
        do {
            let (_, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(276, "上传至天翼云盘失败"))
            }
            return .success(remotePath)
        } catch {
            return .failure(makeError(277, "上传至天翼云盘失败：\(error.localizedDescription)"))
        }
    }

    // --- 115 Drive Native REST ---

    private static func list115DriveDirectory(source: MediaSourceConfig, normDir: String, hintFolderId: String) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else { return .failure(makeError(278, "请先完成 115 网盘授权或填写访问令牌")) }
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://proapi.115.com" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let cid = hintFolderId.isEmpty ? "0" : hintFolderId
        guard let url = URL(string: "\(base)/open/ufile/files?cid=\(cid)&limit=100&offset=0&show_dir=1") else {
            return .failure(makeError(279, "115 网盘目录地址无效"))
        }
        var req = URLRequest(url: url)
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(280, "读取 115 网盘目录失败"))
            }
            return DocUltimateV18Core.parse115ListJSON(data, sourceId: source.id, currentDir: normDir)
        } catch {
            return .failure(makeError(281, "连接 115 网盘失败：\(error.localizedDescription)"))
        }
    }

    private static func download115DriveFile(source: MediaSourceConfig, item: CloudDriveDocItem, dest: URL) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://proapi.115.com" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard !token.isEmpty, !item.remoteFileId.isEmpty, let url = URL(string: "\(base)/open/ufile/downurl") else {
            return .failure(makeError(282, "115 网盘文件提取码或令牌无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/x-www-form-urlencoded; charset=utf-8", forHTTPHeaderField: "Content-Type")
        req.httpBody = CloudDriveOpenApiCodec.buildFormURLEncodedBody([("pick_code", item.remoteFileId)])
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
                  let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let dataDict = root["data"] as? [String: Any],
                  let firstEntry = dataDict.values.first as? [String: Any],
                  let urlObj = firstEntry["url"] as? [String: Any],
                  let dlStr = urlObj["url"] as? String,
                  let dlURL = URL(string: dlStr) else {
                return .failure(makeError(283, "获取 115 网盘下载地址失败"))
            }
            let (bytes, dlResp) = try await cdnSession.data(from: dlURL)
            guard let dHttp = dlResp as? HTTPURLResponse, (200...299).contains(dHttp.statusCode), bytes.count <= maxCloudDownloadBytes else {
                return .failure(makeError(284, "下载 115 网盘文档失败"))
            }
            try bytes.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(285, "下载 115 网盘文档失败：\(error.localizedDescription)"))
        }
    }

    private static func upload115DriveFile(source: MediaSourceConfig, remotePath: String, fileName: String, data: Data, parentId: String) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://proapi.115.com" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard !token.isEmpty, let url = URL(string: "\(base)/open/upload/init") else {
            return .failure(makeError(286, "115 网盘上传地址无效"))
        }
        let sha1Hex = Insecure.SHA1.hash(data: data).map { String(format: "%02X", $0) }.joined()
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/x-www-form-urlencoded; charset=utf-8", forHTTPHeaderField: "Content-Type")
        req.httpBody = CloudDriveOpenApiCodec.buildFormURLEncodedBody([
            ("file_name", fileName),
            ("file_size", String(data.count)),
            ("target", "U_1_\(parentId.isEmpty ? "0" : parentId)"),
            ("fileid", sha1Hex)
        ])
        do {
            let (_, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(287, "上传至 115 网盘失败"))
            }
            return .success(remotePath)
        } catch {
            return .failure(makeError(288, "上传至 115 网盘失败：\(error.localizedDescription)"))
        }
    }

    // --- Google Drive v3 Native REST ---

    private static func listGoogleDriveDirectory(source: MediaSourceConfig, normDir: String, hintFolderId: String) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else { return .failure(makeError(289, "请先完成 Google Drive 授权或填写访问令牌")) }
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://www.googleapis.com/drive/v3" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let parent = hintFolderId.isEmpty ? "root" : hintFolderId
        guard var comps = URLComponents(string: "\(base)/files") else { return .failure(makeError(290, "Google Drive 地址无效")) }
        comps.queryItems = [
            URLQueryItem(name: "q", value: "'\(parent)' in parents and trashed = false"),
            URLQueryItem(name: "fields", value: "files(id,name,mimeType,size,modifiedTime)"),
            URLQueryItem(name: "pageSize", value: "100")
        ]
        guard let url = comps.url else { return .failure(makeError(290, "Google Drive 查询构造失败")) }
        var req = URLRequest(url: url)
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(291, "读取 Google Drive 目录失败"))
            }
            return DocUltimateV18Core.parseGoogleDriveFilesJSON(data, sourceId: source.id, currentDir: normDir)
        } catch {
            return .failure(makeError(292, "连接 Google Drive 失败：\(error.localizedDescription)"))
        }
    }

    private static func downloadGoogleDriveFile(source: MediaSourceConfig, item: CloudDriveDocItem, dest: URL) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://www.googleapis.com/drive/v3" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard !token.isEmpty, !item.remoteFileId.isEmpty,
              let url = URL(string: "\(base)/files/\(item.remoteFileId)?alt=media") else {
            return .failure(makeError(293, "Google Drive 文件 ID 或令牌无效"))
        }
        var req = URLRequest(url: url)
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        do {
            let (bytes, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode), bytes.count <= maxCloudDownloadBytes else {
                return .failure(makeError(294, "下载 Google Drive 文件失败"))
            }
            try bytes.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(295, "下载 Google Drive 文件失败：\(error.localizedDescription)"))
        }
    }

    private static func uploadGoogleDriveFile(source: MediaSourceConfig, remotePath: String, fileName: String, data: Data, mimeType: String) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty, let url = URL(string: "https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart") else {
            return .failure(makeError(296, "Google Drive 上传配置无效"))
        }
        let boundary = "PinShotGDrive-\(UUID().uuidString.replacingOccurrences(of: "-", with: ""))"
        let meta = (try? JSONSerialization.data(withJSONObject: ["name": fileName])) ?? Data("{}".utf8)
        var body = Data()
        body.append(Data("--\(boundary)\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n".utf8))
        body.append(meta)
        body.append(Data("\r\n--\(boundary)\r\nContent-Type: \(mimeType.isEmpty ? "application/octet-stream" : mimeType)\r\n\r\n".utf8))
        body.append(data)
        body.append(Data("\r\n--\(boundary)--\r\n".utf8))
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.httpBody = body
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("multipart/related; boundary=\(boundary)", forHTTPHeaderField: "Content-Type")
        do {
            let (_, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(297, "上传至 Google Drive 失败"))
            }
            return .success(remotePath)
        } catch {
            return .failure(makeError(298, "上传至 Google Drive 失败：\(error.localizedDescription)"))
        }
    }

    // --- Dropbox API v2 Native REST ---

    private static func listDropboxDirectory(source: MediaSourceConfig, normDir: String) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else { return .failure(makeError(301, "请先完成 Dropbox 授权或填写访问令牌")) }
        let base = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "https://api.dropboxapi.com/2" : source.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard let url = URL(string: "\(base)/files/list_folder") else { return .failure(makeError(302, "Dropbox 地址无效")) }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        let dbxPath = normDir == "/" ? "" : normDir
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["path": dbxPath, "limit": 100])
        do {
            let (data, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(303, "读取 Dropbox 目录失败"))
            }
            return DocUltimateV18Core.parseDropboxListFolderJSON(data, sourceId: source.id, currentDir: normDir)
        } catch {
            return .failure(makeError(304, "连接 Dropbox 失败：\(error.localizedDescription)"))
        }
    }

    private static func downloadDropboxFile(source: MediaSourceConfig, item: CloudDriveDocItem, dest: URL) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty, let url = URL(string: "https://content.dropboxapi.com/2/files/download") else {
            return .failure(makeError(305, "Dropbox 下载配置无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        if let argData = try? JSONSerialization.data(withJSONObject: ["path": item.remotePath]),
           let argStr = String(data: argData, encoding: .utf8) {
            req.setValue(argStr, forHTTPHeaderField: "Dropbox-API-Arg")
        }
        do {
            let (bytes, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode), bytes.count <= maxCloudDownloadBytes else {
                return .failure(makeError(306, "下载 Dropbox 文件失败"))
            }
            try bytes.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(307, "下载 Dropbox 文件失败：\(error.localizedDescription)"))
        }
    }

    private static func uploadDropboxFile(source: MediaSourceConfig, remotePath: String, data: Data) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty, let url = URL(string: "https://content.dropboxapi.com/2/files/upload") else {
            return .failure(makeError(308, "Dropbox 上传配置无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.httpBody = data
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
        if let argData = try? JSONSerialization.data(withJSONObject: ["path": remotePath, "mode": "overwrite", "autorename": true]),
           let argStr = String(data: argData, encoding: .utf8) {
            req.setValue(argStr, forHTTPHeaderField: "Dropbox-API-Arg")
        }
        do {
            let (_, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                return .failure(makeError(309, "上传至 Dropbox 失败"))
            }
            return .success(remotePath)
        } catch {
            return .failure(makeError(310, "上传至 Dropbox 失败：\(error.localizedDescription)"))
        }
    }

    // MARK: - 8. v1.18 Book Curve Dewarp, Finger Removal & Legacy/Modern PDF Helpers

    static func dewarpBookCurveImage(_ image: UIImage) -> (image: UIImage, flattened: Bool) {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1800)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return (norm, false) }
        let res = DocUltimateV18Core.dewarpCurvedBookPageV18(RgbaBufferV17(rgba: [UInt8](rgba), width: w, height: h))
        let outImg = StudioImageEngine.image(fromRgba: Data(res.dewarped.rgba), width: res.dewarped.width, height: res.dewarped.height) ?? norm
        return (outImg, res.flattened)
    }

    static func removeEdgeFingersFromImage(_ image: UIImage) -> (image: UIImage, removedPixels: Int) {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1800)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return (norm, 0) }
        let res = DocUltimateV18Core.removeEdgeFingersV18(RgbaBufferV17(rgba: [UInt8](rgba), width: w, height: h))
        let outImg = StudioImageEngine.image(fromRgba: Data(res.cleaned.rgba), width: res.cleaned.width, height: res.cleaned.height) ?? norm
        return (outImg, res.detectedFingerPixels)
    }

    static func unlockModernPdfFile(url: URL, password: String) -> Result<PdfUnlockResultV18, Error> {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let raw = try? Data(contentsOf: url) else {
            return .failure(makeError(330, "无法读取所选 PDF 文件"))
        }
        return DocUltimateV18Core.unlockModernPdfV18(raw, password: password)
    }

    static func convertLegacyOrRichDocumentToPdf(url: URL) -> Result<Data, Error> {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let raw = try? Data(contentsOf: url) else {
            return .failure(makeError(331, "无法读取所选办公/富文本文档"))
        }
        return DocUltimateV18Core.convertDocumentToPdfV18(data: raw, fileName: url.lastPathComponent)
    }

    static func convertPdfFileToRichDoc(url: URL, target: RichDocTargetFormatV18) -> Result<Data, Error> {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let raw = try? Data(contentsOf: url) else {
            return .failure(makeError(332, "无法读取所选 PDF 文件"))
        }
        let title = (url.lastPathComponent as NSString).deletingPathExtension
        return DocUltimateV18Core.convertPdfToRichDocV18(pdfData: raw, targetFormat: target, title: title)
    }
}

#if canImport(Network)
private final class IosSmb2ConnectionSession: @unchecked Sendable {
    private let connection: NWConnection
    private let queue = DispatchQueue(label: "cn.fwpt.pinshot.smb2.tcp")
    private var messageId: UInt64 = 0
    private(set) var sessionId: UInt64 = 0
    private(set) var treeId: UInt32 = 0
    private(set) var maxReadSize: Int = 65536
    private(set) var maxWriteSize: Int = 65536

    init(host: String, port: UInt16) {
        let nwHost = NWEndpoint.Host(host)
        let nwPort = NWEndpoint.Port(rawValue: port) ?? .init(integerLiteral: 445)
        self.connection = NWConnection(host: nwHost, port: nwPort, using: .tcp)
    }

    func close() {
        connection.stateUpdateHandler = nil
        connection.cancel()
    }

    func nextMessageId() -> UInt64 {
        defer { messageId &+= 1 }
        return messageId
    }

    func connect(timeoutSec: Double = 8.0) async throws {
        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            let lock = NSLock()
            var finished = false
            func finish(_ res: Result<Void, Error>) {
                lock.lock()
                let shouldResume = !finished
                finished = true
                lock.unlock()
                guard shouldResume else { return }
                switch res {
                case .success: cont.resume()
                case .failure(let err): cont.resume(throwing: err)
                }
            }

            connection.stateUpdateHandler = { state in
                switch state {
                case .ready:
                    finish(.success(()))
                case .failed(let err):
                    finish(.failure(DocScannerNativeEngine.makeError(930, "SMB2 TCP 445 连接失败：\(err.localizedDescription)")))
                case .cancelled:
                    finish(.failure(DocScannerNativeEngine.makeError(931, "SMB2 连接已取消")))
                default:
                    break
                }
            }
            connection.start(queue: queue)
            queue.asyncAfter(deadline: .now() + timeoutSec) { [weak self] in
                lock.lock()
                let timedOut = !finished
                lock.unlock()
                if timedOut {
                    self?.connection.cancel()
                    finish(.failure(DocScannerNativeEngine.makeError(932, "连接局域网 SMB2 服务器超时（TCP 445），请确认设备处于同一局域网并允许本地网络权限")))
                }
            }
        }
    }

    private func sendBytes(_ data: Data) async throws {
        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            let lock = NSLock()
            var finished = false
            connection.send(content: data, completion: .contentProcessed { err in
                lock.lock()
                let shouldResume = !finished
                finished = true
                lock.unlock()
                guard shouldResume else { return }
                if let err {
                    cont.resume(throwing: DocScannerNativeEngine.makeError(933, "发送 SMB2 请求失败：\(err.localizedDescription)"))
                } else {
                    cont.resume()
                }
            })
        }
    }

    private func receiveExactBytes(_ length: Int) async throws -> Data {
        var accumulated = Data()
        accumulated.reserveCapacity(length)
        while accumulated.count < length {
            let remaining = length - accumulated.count
            let chunk: Data = try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Data, Error>) in
                let lock = NSLock()
                var finished = false
                connection.receive(minimumIncompleteLength: 1, maximumLength: remaining) { content, _, isComplete, err in
                    lock.lock()
                    let shouldResume = !finished
                    finished = true
                    lock.unlock()
                    guard shouldResume else { return }
                    if let err {
                        cont.resume(throwing: DocScannerNativeEngine.makeError(934, "接收 SMB2 响应中断：\(err.localizedDescription)"))
                    } else if let content, !content.isEmpty {
                        cont.resume(returning: content)
                    } else if isComplete {
                        cont.resume(throwing: DocScannerNativeEngine.makeError(935, "SMB2 服务器已关闭连接"))
                    } else {
                        cont.resume(throwing: DocScannerNativeEngine.makeError(936, "SMB2 空数据响应"))
                    }
                }
            }
            accumulated.append(chunk)
        }
        return accumulated
    }

    func transact(_ smb2Request: Data) async throws -> Data {
        let framed = Smb2WireCodecV18.wrapNetBiosFrame(smb2Request)
        try await sendBytes(framed)
        for _ in 0..<8 {
            let hdr4 = try await receiveExactBytes(4)
            let payloadLen = try Smb2WireCodecV18.parseNetBiosPayloadLength(hdr4).get()
            let packet = try await receiveExactBytes(payloadLen)
            if case .success(let parsedHdr) = Smb2WireCodecV18.parseHeader(packet), parsedHdr.isAsyncPending {
                continue
            }
            return packet
        }
        throw DocScannerNativeEngine.makeError(937, "SMB2 异步等待超过最大重试次数")
    }

    func handshakeAndConnectShare(spec: SmbEndpointSpecV18, password: String) async throws {
        try await connect()

        // 1. Negotiate (0x0202 / 0x0210)
        let negReq = Smb2WireCodecV18.buildNegotiateRequest(messageId: nextMessageId(), dialects: [0x0202, 0x0210])
        let negResp = try await transact(negReq)
        let negInfo = try Smb2WireCodecV18.parseNegotiateResponse(negResp).get()
        self.maxReadSize = max(16384, min(1024 * 1024, Int(negInfo.maxReadSize)))
        self.maxWriteSize = max(16384, min(1024 * 1024, Int(negInfo.maxWriteSize)))

        // 2. NTLMSSP Session Setup Step 1
        let type1 = Smb2WireCodecV18.buildNtlmNegotiateType1(wrapSpnego: true)
        let ss1Req = Smb2WireCodecV18.buildSessionSetupRequest(messageId: nextMessageId(), sessionId: 0, securityBlob: type1)
        let ss1Resp = try await transact(ss1Req)
        let ss1 = try Smb2WireCodecV18.parseSessionSetupResponse(ss1Resp).get()
        self.sessionId = ss1.sessionId

        if ss1.requiresMoreProcessing {
            let challenge = try Smb2WireCodecV18.parseNtlmChallenge(ss1.securityBuffer).get()
            let type3 = Smb2WireCodecV18.buildNtlmAuthenticateType3(
                challenge: challenge,
                username: spec.username,
                password: password,
                domain: spec.domain,
                wrapSpnego: true
            )
            let ss2Req = Smb2WireCodecV18.buildSessionSetupRequest(
                messageId: nextMessageId(),
                sessionId: self.sessionId,
                securityBlob: type3
            )
            let ss2Resp = try await transact(ss2Req)
            let ss2 = try Smb2WireCodecV18.parseSessionSetupResponse(ss2Resp).get()
            if ss2.requiresMoreProcessing {
                throw DocScannerNativeEngine.makeError(938, "SMB2 会话认证未完成，请核对账号与密码")
            }
            if ss2.sessionId != 0 {
                self.sessionId = ss2.sessionId
            }
        }

        // 3. Tree Connect (\\host\share)
        let tcReq = Smb2WireCodecV18.buildTreeConnectRequest(
            messageId: nextMessageId(),
            sessionId: self.sessionId,
            uncSharePath: spec.uncSharePath
        )
        let tcResp = try await transact(tcReq)
        self.treeId = try Smb2WireCodecV18.parseTreeConnectResponse(tcResp).get()
    }
}

enum IosSmb2NetworkClient {
    static func listDirectory(
        spec: SmbEndpointSpecV18,
        password: String,
        sourceId: String,
        normDir: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let session = IosSmb2ConnectionSession(host: spec.host, port: spec.port)
        defer { session.close() }
        do {
            try await session.handshakeAndConnectShare(spec: spec, password: password)
            let relDir = Smb2WireCodecV18.toSmbRelativePath(baseSubPath: spec.baseSubPath, remotePath: normDir == "/" ? "" : normDir)
            let createReq = Smb2WireCodecV18.buildCreateRequest(
                messageId: session.nextMessageId(),
                sessionId: session.sessionId,
                treeId: session.treeId,
                relativePath: relDir,
                isDirectory: true
            )
            let createResp = try await session.transact(createReq)
            let opened = try Smb2WireCodecV18.parseCreateResponse(createResp).get()

            var allEntries: [Smb2DirectoryEntryV18] = []
            var firstQuery = true
            for _ in 0..<64 {
                let qReq = Smb2WireCodecV18.buildQueryDirectoryRequest(
                    messageId: session.nextMessageId(),
                    sessionId: session.sessionId,
                    treeId: session.treeId,
                    fileId: opened.fileId,
                    pattern: "*",
                    restartScan: firstQuery
                )
                firstQuery = false
                let qResp = try await session.transact(qReq)
                let batch = try Smb2WireCodecV18.parseQueryDirectoryResponse(qResp).get()
                if batch.isEmpty { break }
                allEntries.append(contentsOf: batch)
                if allEntries.count >= 2000 { break }
            }

            let closeReq = Smb2WireCodecV18.buildCloseRequest(
                messageId: session.nextMessageId(),
                sessionId: session.sessionId,
                treeId: session.treeId,
                fileId: opened.fileId
            )
            _ = try? await session.transact(closeReq)

            let cleanNorm = DocScannerAlgorithms.normalizeRemoteDir(normDir)
            let items: [CloudDriveDocItem] = allEntries.enumerated().map { idx, entry in
                let ext = entry.isDirectory ? "" : (entry.name as NSString).pathExtension.lowercased()
                let rPath = cleanNorm == "/" ? "/\(entry.name)" : "\(cleanNorm)/\(entry.name)"
                return CloudDriveDocItem(
                    id: "\(sourceId)_smb2_\(idx)_\(entry.name)",
                    sourceId: sourceId,
                    name: entry.name,
                    remotePath: rPath,
                    isDirectory: entry.isDirectory,
                    sizeBytes: entry.sizeBytes,
                    modifiedMs: entry.lastWriteTimeMs,
                    mimeType: entry.isDirectory ? "inode/directory" : CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(entry.name),
                    ext: ext,
                    remoteFileId: rPath
                )
            }
            return .success(items)
        } catch {
            return .failure(error)
        }
    }

    static func downloadFile(
        spec: SmbEndpointSpecV18,
        password: String,
        remotePath: String,
        dest: URL,
        maxBytes: Int
    ) async -> Result<URL, Error> {
        let session = IosSmb2ConnectionSession(host: spec.host, port: spec.port)
        defer { session.close() }
        do {
            try await session.handshakeAndConnectShare(spec: spec, password: password)
            let relPath = Smb2WireCodecV18.toSmbRelativePath(baseSubPath: spec.baseSubPath, remotePath: remotePath)
            let createReq = Smb2WireCodecV18.buildCreateRequest(
                messageId: session.nextMessageId(),
                sessionId: session.sessionId,
                treeId: session.treeId,
                relativePath: relPath,
                isDirectory: false
            )
            let createResp = try await session.transact(createReq)
            let opened = try Smb2WireCodecV18.parseCreateResponse(createResp).get()
            guard opened.endOfFile <= Int64(maxBytes) else {
                let cReq = Smb2WireCodecV18.buildCloseRequest(messageId: session.nextMessageId(), sessionId: session.sessionId, treeId: session.treeId, fileId: opened.fileId)
                _ = try? await session.transact(cReq)
                return .failure(DocScannerNativeEngine.makeError(939, "SMB2 文件体积超过 80MB 移动端处理上限"))
            }

            let totalExpected = Int(max(0, opened.endOfFile))
            let chunkLen = max(16384, min(65536, session.maxReadSize))
            var buffer = Data(capacity: max(1024, totalExpected))
            var offset: UInt64 = 0
            while buffer.count < totalExpected || (totalExpected == 0 && offset == 0) {
                let toRead = totalExpected > 0 ? min(chunkLen, totalExpected - buffer.count) : chunkLen
                if toRead <= 0 { break }
                let rReq = Smb2WireCodecV18.buildReadRequest(
                    messageId: session.nextMessageId(),
                    sessionId: session.sessionId,
                    treeId: session.treeId,
                    fileId: opened.fileId,
                    offset: offset,
                    length: UInt32(toRead)
                )
                let rResp = try await session.transact(rReq)
                let chunk = try Smb2WireCodecV18.parseReadResponse(rResp).get()
                if chunk.isEmpty { break }
                buffer.append(chunk)
                offset &+= UInt64(chunk.count)
                if buffer.count > maxBytes {
                    throw DocScannerNativeEngine.makeError(940, "SMB2 下载流超出 80MB 安全上限")
                }
                if totalExpected == 0 && chunk.count < toRead { break }
            }

            let closeReq = Smb2WireCodecV18.buildCloseRequest(
                messageId: session.nextMessageId(),
                sessionId: session.sessionId,
                treeId: session.treeId,
                fileId: opened.fileId
            )
            _ = try? await session.transact(closeReq)

            try buffer.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(error)
        }
    }

    static func writeFile(
        spec: SmbEndpointSpecV18,
        password: String,
        remotePath: String,
        data: Data
    ) async -> Result<String, Error> {
        let session = IosSmb2ConnectionSession(host: spec.host, port: spec.port)
        defer { session.close() }
        do {
            try await session.handshakeAndConnectShare(spec: spec, password: password)
            let relPath = Smb2WireCodecV18.toSmbRelativePath(baseSubPath: spec.baseSubPath, remotePath: remotePath)
            let createReq = Smb2WireCodecV18.buildCreateRequest(
                messageId: session.nextMessageId(),
                sessionId: session.sessionId,
                treeId: session.treeId,
                relativePath: relPath,
                isDirectory: false,
                forWrite: true
            )
            let createResp = try await session.transact(createReq)
            let opened = try Smb2WireCodecV18.parseCreateResponse(createResp).get()

            let chunkLen = max(16384, min(65536, session.maxWriteSize))
            var offset = 0
            if data.isEmpty {
                let wReq = Smb2WireCodecV18.buildWriteRequest(
                    messageId: session.nextMessageId(),
                    sessionId: session.sessionId,
                    treeId: session.treeId,
                    fileId: opened.fileId,
                    offset: 0,
                    chunk: Data()
                )
                _ = try await session.transact(wReq)
            } else {
                while offset < data.count {
                    let end = min(data.count, offset + chunkLen)
                    let slice = data.subdata(in: offset..<end)
                    let wReq = Smb2WireCodecV18.buildWriteRequest(
                        messageId: session.nextMessageId(),
                        sessionId: session.sessionId,
                        treeId: session.treeId,
                        fileId: opened.fileId,
                        offset: UInt64(offset),
                        chunk: slice
                    )
                    let wResp = try await session.transact(wReq)
                    let written = try Smb2WireCodecV18.parseWriteResponse(wResp).get()
                    offset += max(1, written)
                }
            }

            let closeReq = Smb2WireCodecV18.buildCloseRequest(
                messageId: session.nextMessageId(),
                sessionId: session.sessionId,
                treeId: session.treeId,
                fileId: opened.fileId
            )
            _ = try? await session.transact(closeReq)
            return .success(remotePath)
        } catch {
            return .failure(error)
        }
    }
}
#endif
