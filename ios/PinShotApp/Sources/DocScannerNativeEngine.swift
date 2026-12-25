import Foundation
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

enum DocScannerNativeEngine {
    private static let scannedDocsKey = "pinshot_doc_scanner_docs_v1"
    private static let convertedFilesKey = "pinshot_doc_converter_files_v1"
    private static let maxWebDavXmlBytes = 8 * 1024 * 1024
    private static let maxCloudDownloadBytes = 80 * 1024 * 1024

    private static let cloudSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 25
        cfg.timeoutIntervalForResource = 90
        return URLSession(configuration: cfg, delegate: DocCloudSameOriginRedirectDelegate(), delegateQueue: nil)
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

                let rawText = boxes.map(\.text).joined(separator: "\n")
                let reconstructed = DocScannerAlgorithms.reconstructParagraphs(lines: boxes)
                let formatted = DocScannerAlgorithms.cleanAndFormatOcrText(reconstructed)
                let table = DocScannerAlgorithms.reconstructTableFromBoxes(lines: boxes)
                let fields = DocScannerAlgorithms.extractStructuredFields(text: rawText + "\n" + formatted)
                let chars = formatted.filter { !$0.isWhitespace && !$0.isNewline }.count

                return .success(OcrStructuredResult(
                    rawText: rawText,
                    formattedText: formatted,
                    lines: boxes,
                    table: table,
                    extractedFields: fields,
                    charCount: chars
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

        for (idx, img) in images.enumerated() {
            let res = await recognizeStructuredOcr(image: img)
            switch res {
            case .failure(let err):
                return .failure(err)
            case .success(let pageRes):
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
                            mergedTable = RecognizedTable(rows: existing.rows + pageTable.rows, columnCount: existing.columnCount)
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
            charCount: charCount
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

    static func convertPdfToDocx(
        url: URL,
        title: String,
        embedOriginalImages: Bool = false
    ) async -> Result<(Data, OcrStructuredResult), Error> {
        let pages = renderPdfPages(url: url, maxPages: 30, maxEdge: 1600)
        guard !pages.isEmpty else {
            return .failure(makeError(130, "无法读取 PDF 页面，转换 Word 失败"))
        }

        let ocrRes = await batchRecognizeOcr(images: pages, pageBreak: true)
        var structured: OcrStructuredResult
        switch ocrRes {
        case .success(let res):
            structured = res
        case .failure(let err):
            return .failure(err)
        }

        // If OCR returned empty on a vector PDF, fallback to embedded PDF text
        if structured.formattedText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            let accessed = url.startAccessingSecurityScopedResource()
            let fallbackText = PDFDocument(url: url)?.string ?? ""
            if accessed { url.stopAccessingSecurityScopedResource() }
            let cleaned = DocScannerAlgorithms.cleanAndFormatOcrText(fallbackText)
            if !cleaned.isEmpty {
                structured = OcrStructuredResult(
                    rawText: fallbackText,
                    formattedText: cleaned,
                    lines: [],
                    table: structured.table,
                    extractedFields: DocScannerAlgorithms.extractStructuredFields(text: cleaned),
                    charCount: cleaned.filter { !$0.isWhitespace && !$0.isNewline }.count
                )
            }
        }

        let paragraphs = structured.formattedText
            .components(separatedBy: .newlines)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
        let tables: [RecognizedTable] = structured.table.map { [$0] } ?? []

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
            tables: tables,
            embeddedPageJpegs: embedded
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
        quality: Int = 86
    ) -> Result<Data, Error> {
        guard !pages.isEmpty else {
            return .failure(makeError(132, "导出演示文稿需要至少 1 张页面图像"))
        }
        let q = CGFloat(max(35, min(100, quality))) / 100.0
        var slides: [(data: Data, widthPx: Int, heightPx: Int)] = []
        slides.reserveCapacity(pages.count)
        for img in pages.prefix(50) {
            let norm = StudioImageEngine.normalizeOrientation(img, maxDimension: 2000)
            if let jpg = norm.jpegData(compressionQuality: q) {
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
        let pptxData = OfficeOpenXmlExporter.buildPptx(title: title, slideJpegs: slides)
        return .success(pptxData)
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
        switch exportPagesToPptx(title: title, pages: pages, quality: quality) {
        case .success(let data):
            return .success((data, pages.count))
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

    // MARK: - 6. Cloud Drive / NAS WebDAV Document Browser, Upload & Download

    static func listCloudDriveDirectory(
        source: MediaSourceConfig,
        remoteDir: String = "/"
    ) async -> Result<[CloudDriveDocItem], Error> {
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)

        if source.kind == .localFiles {
            return listLocalDocumentsDirectory(source: source, remoteDir: normDir)
        }
        guard source.kind == .webDav || source.kind == .cloudAlist else {
            return .failure(makeError(140, "当前网盘文档库支持 WebDAV / 网盘聚合（OpenList / AList）与本机文件源，请在网盘配置中添加 WebDAV 地址"))
        }

        let cleanEndpoint = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let (targetURL, basePathPrefix) = buildCloudWebDavURL(endpoint: cleanEndpoint, remotePath: normDir, trailingSlash: true) else {
            return .failure(makeError(141, "网盘地址格式无效，请检查 http:// 或 https:// 配置"))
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

    static func uploadFileToCloudDrive(
        source: MediaSourceConfig,
        remoteDir: String,
        fileName: String,
        data: Data,
        mimeType: String
    ) async -> Result<String, Error> {
        let safeName = sanitizeFileName(fileName, fallbackExt: "bin")
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
        let remotePath = normDir == "/" ? "/\(safeName)" : "\(normDir)/\(safeName)"

        if source.kind == .localFiles {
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
        }

        guard source.kind == .webDav || source.kind == .cloudAlist else {
            return .failure(makeError(152, "当前网盘源暂不支持上传，请选择 WebDAV 或网盘聚合源"))
        }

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

        if source.kind == .localFiles {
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
        }

        guard source.kind == .webDav || source.kind == .cloudAlist else {
            return .failure(makeError(163, "当前网盘源暂不支持文档下载"))
        }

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

    // MARK: - Private Helpers

    private static func makeError(_ code: Int, _ message: String) -> NSError {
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

    private static func sanitizeFileName(_ raw: String, fallbackExt: String) -> String {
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
}
