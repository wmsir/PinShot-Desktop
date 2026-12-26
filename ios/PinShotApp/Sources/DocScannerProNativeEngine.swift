#if canImport(AuthenticationServices)
import AuthenticationServices
#endif
import Foundation
import PDFKit
import PinShotCore
import UIKit
import UniformTypeIdentifiers

#if canImport(AuthenticationServices)
@MainActor
private final class DocOAuthWebSessionPresenter: NSObject, ASWebAuthenticationPresentationContextProviding {
    private var activeSession: ASWebAuthenticationSession?

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        if let keyWin = scenes.flatMap(\.windows).first(where: { $0.isKeyWindow }) {
            return keyWin
        }
        if let anyWin = scenes.flatMap(\.windows).first {
            return anyWin
        }
        if let firstScene = scenes.first {
            return ASPresentationAnchor(windowScene: firstScene)
        }
        return ASPresentationAnchor()
    }

    func startAuthorization(url: URL, callbackScheme: String) async -> Result<URL, Error> {
        await withCheckedContinuation { continuation in
            let lock = NSLock()
            var finished = false
            let session = ASWebAuthenticationSession(url: url, callbackURLScheme: callbackScheme) { callbackURL, error in
                lock.lock()
                let shouldResume = !finished
                finished = true
                lock.unlock()
                guard shouldResume else { return }
                if let cb = callbackURL {
                    continuation.resume(returning: .success(cb))
                } else {
                    let msg = error?.localizedDescription ?? "已取消云盘登录授权"
                    continuation.resume(returning: .failure(DocScannerNativeEngine.makeError(310, msg)))
                }
            }
            session.presentationContextProvider = self
            session.prefersEphemeralWebBrowserSession = false
            self.activeSession = session
            if !session.start() {
                lock.lock()
                let shouldResume = !finished
                finished = true
                lock.unlock()
                if shouldResume {
                    continuation.resume(returning: .failure(DocScannerNativeEngine.makeError(311, "无法拉起系统安全网页授权会话")))
                }
            }
        }
    }
}
#endif

extension DocScannerNativeEngine {
    private static let vaultCheckpointPrefix = "pinshot_doc_vault_cp_v1_"

    // MARK: - 1. Book Scan Mode Native Wrappers (2-Page Spine Split, 3D Decurve & Edge Finger Eraser)

    static func splitBookSpread(
        image: UIImage,
        applyDecurve: Bool = true,
        eraseFingers: Bool = true,
        filter: ScanEnhanceFilter = .bookCurveClean
    ) -> (left: UIImage, right: UIImage) {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 2200)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm), w >= 16, h >= 16 else {
            return (norm, norm)
        }

        let cleanedSpread = eraseFingers
            ? DocScannerAlgorithms.eraseEdgeFingersRgba(rgba: rgba, width: w, height: h)
            : rgba
        let split = DocScannerAlgorithms.splitBookSpreadRgba(rgba: cleanedSpread, width: w, height: h)

        var leftRgba = split.leftRgba
        var rightRgba = split.rightRgba
        if applyDecurve {
            leftRgba = DocScannerAlgorithms.decurveBookPageRgba(
                rgba: leftRgba,
                width: split.leftWidth,
                height: split.height,
                isRightPage: false
            )
            rightRgba = DocScannerAlgorithms.decurveBookPageRgba(
                rgba: rightRgba,
                width: split.rightWidth,
                height: split.height,
                isRightPage: true
            )
        }
        if filter != .original {
            leftRgba = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
                rgba: leftRgba,
                width: split.leftWidth,
                height: split.height,
                filter: filter
            )
            rightRgba = DocScannerAlgorithms.applyScanEnhanceFilterRgba(
                rgba: rightRgba,
                width: split.rightWidth,
                height: split.height,
                filter: filter
            )
        }

        let leftImg = StudioImageEngine.image(fromRgba: leftRgba, width: split.leftWidth, height: split.height) ?? norm
        let rightImg = StudioImageEngine.image(fromRgba: rightRgba, width: split.rightWidth, height: split.height) ?? norm
        return (leftImg, rightImg)
    }

    static func decurveAndCleanBookPage(
        image: UIImage,
        isRightPage: Bool = false,
        eraseFingers: Bool = true,
        filter: ScanEnhanceFilter = .bookCurveClean
    ) -> UIImage {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 2000)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return norm }
        var work = eraseFingers
            ? DocScannerAlgorithms.eraseEdgeFingersRgba(rgba: rgba, width: w, height: h)
            : rgba
        work = DocScannerAlgorithms.decurveBookPageRgba(rgba: work, width: w, height: h, isRightPage: isRightPage)
        if filter != .original {
            work = DocScannerAlgorithms.applyScanEnhanceFilterRgba(rgba: work, width: w, height: h, filter: filter)
        }
        return StudioImageEngine.image(fromRgba: work, width: w, height: h) ?? norm
    }

    // MARK: - 2. Offline Reverse Office (.docx / .xlsx / .pptx) -> High-DPI Multi-Page PDF Generator

    static func convertOfficeFileToPdf(url: URL, titleOverride: String = "") -> Result<(Data, Int), Error> {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }

        guard let data = try? Data(contentsOf: url), !data.isEmpty else {
            return .failure(makeError(260, "无法读取所选办公文档"))
        }
        let fallbackTitle = titleOverride.isEmpty ? url.deletingPathExtension().lastPathComponent : titleOverride
        return convertOfficeDataToPdf(data: data, fileExtension: url.pathExtension, title: fallbackTitle)
    }

    static func convertOfficeDataToPdf(data: Data, fileExtension: String, title: String) -> Result<(Data, Int), Error> {
        switch OfficeOpenXmlParser.parseOfficeArchive(data: data, fileExtension: fileExtension, fallbackTitle: title) {
        case .failure(let err):
            return .failure(err)
        case .success(let parsed):
            return renderParsedOfficeDocumentToPdf(parsed)
        }
    }

    static func renderParsedOfficeDocumentToPdf(_ doc: ParsedOfficeDocument) -> Result<(Data, Int), Error> {
        switch doc.format {
        case .docx:
            let (pdf, pages) = renderDocxToPdf(doc)
            return .success((pdf, pages))
        case .xlsx:
            let (pdf, pages) = renderXlsxToPdf(doc)
            return .success((pdf, pages))
        case .pptx:
            let (pdf, pages) = renderPptxToPdf(doc)
            return .success((pdf, pages))
        }
    }

    private static func renderDocxToPdf(_ doc: ParsedOfficeDocument) -> (Data, Int) {
        let pageRect = CGRect(x: 0, y: 0, width: 595.28, height: 841.89) // A4
        let margin: CGFloat = 44.0
        let contentW = pageRect.width - margin * 2.0
        let bottomLimit = pageRect.height - margin
        let cols = doc.columnCount >= 2 ? 2 : 1
        let colGap: CGFloat = 22.0
        let colW: CGFloat = cols == 2 ? ((contentW - colGap) * 0.5) : contentW

        var pageCount = 0
        let renderer = UIGraphicsPDFRenderer(bounds: pageRect)
        let pdfData = renderer.pdfData { ctx in
            var curCol = 0
            var cursorY: CGFloat = margin

            func beginNewPage() {
                ctx.beginPage()
                pageCount += 1
                UIColor.white.setFill()
                ctx.fill(pageRect)
                curCol = 0
                cursorY = margin
            }

            func advanceOrBreak(neededHeight: CGFloat, fullWidthBlock: Bool) -> CGFloat {
                if pageCount == 0 {
                    beginNewPage()
                }
                if fullWidthBlock && curCol > 0 {
                    beginNewPage()
                }
                if cursorY + neededHeight > bottomLimit {
                    if !fullWidthBlock && cols == 2 && curCol == 0 {
                        curCol = 1
                        cursorY = margin
                    } else {
                        beginNewPage()
                    }
                }
                return margin + CGFloat(curCol) * (colW + colGap)
            }

            beginNewPage()

            for block in doc.docxBlocks {
                switch block {
                case .heading(let level, let text):
                    let fontSize: CGFloat = level == 1 ? 18.0 : 14.5
                    let paraStyle = NSMutableParagraphStyle()
                    paraStyle.lineSpacing = 4.0
                    let attrs: [NSAttributedString.Key: Any] = [
                        .font: UIFont.boldSystemFont(ofSize: fontSize),
                        .foregroundColor: UIColor(red: 0.06, green: 0.11, blue: 0.24, alpha: 1.0),
                        .paragraphStyle: paraStyle
                    ]
                    let ns = text as NSString
                    let box = ns.boundingRect(with: CGSize(width: colW, height: 2000), options: [.usesLineFragmentOrigin, .usesFontLeading], attributes: attrs, context: nil)
                    let h = ceil(box.height) + 10.0
                    let x = advanceOrBreak(neededHeight: h, fullWidthBlock: level == 1 && cols == 2)
                    let drawW = (level == 1 && cols == 2) ? contentW : colW
                    ns.draw(in: CGRect(x: x, y: cursorY, width: drawW, height: ceil(box.height) + 4.0), withAttributes: attrs)
                    cursorY += h

                case .paragraph(let text, let bold):
                    let paraStyle = NSMutableParagraphStyle()
                    paraStyle.lineSpacing = 4.5
                    let attrs: [NSAttributedString.Key: Any] = [
                        .font: bold ? UIFont.boldSystemFont(ofSize: 11.5) : UIFont.systemFont(ofSize: 11.5),
                        .foregroundColor: UIColor(red: 0.10, green: 0.14, blue: 0.22, alpha: 1.0),
                        .paragraphStyle: paraStyle
                    ]
                    let ns = text as NSString
                    let box = ns.boundingRect(with: CGSize(width: colW, height: 4000), options: [.usesLineFragmentOrigin, .usesFontLeading], attributes: attrs, context: nil)
                    let h = min(bottomLimit - margin, ceil(box.height) + 8.0)
                    let x = advanceOrBreak(neededHeight: h, fullWidthBlock: false)
                    ns.draw(in: CGRect(x: x, y: cursorY, width: colW, height: h), withAttributes: attrs)
                    cursorY += h

                case .formula(let expr):
                    let attrs: [NSAttributedString.Key: Any] = [
                        .font: UIFont.italicSystemFont(ofSize: 12.5),
                        .foregroundColor: UIColor(red: 0.08, green: 0.22, blue: 0.52, alpha: 1.0)
                    ]
                    let ns = expr as NSString
                    let box = ns.boundingRect(with: CGSize(width: colW - 20, height: 400), options: [.usesLineFragmentOrigin], attributes: attrs, context: nil)
                    let h = ceil(box.height) + 16.0
                    let x = advanceOrBreak(neededHeight: h, fullWidthBlock: false)
                    let bgRect = CGRect(x: x, y: cursorY, width: colW, height: h - 4.0)
                    UIColor(red: 0.95, green: 0.97, blue: 1.0, alpha: 1.0).setFill()
                    UIBezierPath(roundedRect: bgRect, cornerRadius: 6).fill()
                    ns.draw(in: CGRect(x: x + 10, y: cursorY + 6, width: colW - 20, height: ceil(box.height) + 2), withAttributes: attrs)
                    cursorY += h

                case .table(let table):
                    if curCol > 0 { beginNewPage() }
                    cursorY = drawPdfTableFlow(
                        table: table,
                        startX: margin,
                        startY: cursorY,
                        availWidth: contentW,
                        bottomLimit: bottomLimit,
                        ctx: ctx,
                        onNewPage: { beginNewPage() }
                    ) + 10.0

                case .image(let imgData):
                    guard let uiImg = UIImage(data: imgData) else { continue }
                    let maxW = colW
                    let maxH: CGFloat = 340.0
                    let scale = min(maxW / max(1, uiImg.size.width), maxH / max(1, uiImg.size.height))
                    let dw = uiImg.size.width * scale
                    let dh = uiImg.size.height * scale
                    let x = advanceOrBreak(neededHeight: dh + 10.0, fullWidthBlock: false)
                    uiImg.draw(in: CGRect(x: x + (colW - dw) * 0.5, y: cursorY, width: dw, height: dh))
                    cursorY += dh + 10.0
                }
            }
        }
        return (pdfData, max(1, pageCount))
    }

    private static func renderXlsxToPdf(_ doc: ParsedOfficeDocument) -> (Data, Int) {
        let pageRect = CGRect(x: 0, y: 0, width: 841.89, height: 595.28) // A4 Landscape for wide spreadsheets
        let margin: CGFloat = 36.0
        let contentW = pageRect.width - margin * 2.0
        let bottomLimit = pageRect.height - margin
        var pageCount = 0

        let renderer = UIGraphicsPDFRenderer(bounds: pageRect)
        let pdfData = renderer.pdfData { ctx in
            func beginSheetPage(sheetTitle: String) -> CGFloat {
                ctx.beginPage()
                pageCount += 1
                UIColor.white.setFill()
                ctx.fill(pageRect)
                let headerAttrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.boldSystemFont(ofSize: 13.0),
                    .foregroundColor: UIColor(red: 0.08, green: 0.14, blue: 0.28, alpha: 1.0)
                ]
                (sheetTitle as NSString).draw(at: CGPoint(x: margin, y: margin), withAttributes: headerAttrs)
                return margin + 24.0
            }

            for sheet in doc.xlsxSheets {
                var y = beginSheetPage(sheetTitle: "\(doc.title) · \(sheet.name)")
                y = drawPdfTableFlow(
                    table: sheet.table,
                    startX: margin,
                    startY: y,
                    availWidth: contentW,
                    bottomLimit: bottomLimit,
                    ctx: ctx,
                    onNewPage: { _ = beginSheetPage(sheetTitle: "\(doc.title) · \(sheet.name)（续表）") },
                    resetYAfterBreak: margin + 24.0
                )
                _ = y
            }
            if pageCount == 0 {
                _ = beginSheetPage(sheetTitle: doc.title)
            }
        }
        return (pdfData, max(1, pageCount))
    }

    private static func drawPdfTableFlow(
        table: RecognizedTable,
        startX: CGFloat,
        startY: CGFloat,
        availWidth: CGFloat,
        bottomLimit: CGFloat,
        ctx: UIGraphicsPDFRendererContext,
        onNewPage: () -> Void,
        resetYAfterBreak: CGFloat = 44.0
    ) -> CGFloat {
        guard !table.rows.isEmpty else { return startY }
        let cols = max(1, max(table.columnCount, table.rows.map(\.count).max() ?? 1))
        let colW = availWidth / CGFloat(cols)
        let rowH: CGFloat = 24.0
        let spans = OfficeOpenXmlExporter.sanitizeTableMergedSpans(table.mergedSpans, rowCount: table.rows.count, colCount: cols)
        var y = startY

        let borderColor = UIColor(red: 0.78, green: 0.83, blue: 0.90, alpha: 1.0)
        let headerBg = UIColor(red: 0.89, green: 0.92, blue: 0.96, alpha: 1.0)
        let zebraBg = UIColor(red: 0.97, green: 0.98, blue: 0.995, alpha: 1.0)

        for (rIdx, row) in table.rows.enumerated() {
            if y + rowH > bottomLimit {
                onNewPage()
                y = resetYAfterBreak
            }
            let padded = row + Array(repeating: "", count: max(0, cols - row.count))
            let isHeader = rIdx == 0

            for cIdx in 0..<cols {
                let x = startX + CGFloat(cIdx) * colW
                if let sp = spans.first(where: {
                    rIdx >= $0.startRow && rIdx < ($0.startRow + $0.rowSpan)
                        && cIdx >= $0.startCol && cIdx < ($0.startCol + $0.colSpan)
                }) {
                    if rIdx != sp.startRow || cIdx != sp.startCol {
                        continue
                    }
                    let w = colW * CGFloat(sp.colSpan)
                    let h = min(bottomLimit - y, rowH * CGFloat(sp.rowSpan))
                    let cellRect = CGRect(x: x, y: y, width: w, height: h)
                    (isHeader ? headerBg : (rIdx % 2 == 0 ? zebraBg : UIColor.white)).setFill()
                    ctx.fill(cellRect)
                    borderColor.setStroke()
                    let bp = UIBezierPath(rect: cellRect)
                    bp.lineWidth = 0.7
                    bp.stroke()
                    drawTableCellText(padded[cIdx], in: cellRect, bold: isHeader || sp.colSpan > 2)
                } else {
                    let cellRect = CGRect(x: x, y: y, width: colW, height: rowH)
                    (isHeader ? headerBg : (rIdx % 2 == 0 ? zebraBg : UIColor.white)).setFill()
                    ctx.fill(cellRect)
                    borderColor.setStroke()
                    let bp = UIBezierPath(rect: cellRect)
                    bp.lineWidth = 0.7
                    bp.stroke()
                    drawTableCellText(padded[cIdx], in: cellRect, bold: isHeader)
                }
            }
            y += rowH
        }
        return y
    }

    private static func drawTableCellText(_ text: String, in rect: CGRect, bold: Bool) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let para = NSMutableParagraphStyle()
        para.lineBreakMode = .byTruncatingTail
        let attrs: [NSAttributedString.Key: Any] = [
            .font: bold ? UIFont.boldSystemFont(ofSize: 9.5) : UIFont.systemFont(ofSize: 9.5),
            .foregroundColor: UIColor(red: 0.08, green: 0.12, blue: 0.20, alpha: 1.0),
            .paragraphStyle: para
        ]
        let inset = rect.insetBy(dx: 5.0, dy: 4.5)
        if inset.width > 2 && inset.height > 2 {
            (trimmed as NSString).draw(in: inset, withAttributes: attrs)
        }
    }

    private static func renderPptxToPdf(_ doc: ParsedOfficeDocument) -> (Data, Int) {
        let slideRect = CGRect(x: 0, y: 0, width: 960.0, height: 540.0) // 16:9 High-DPI Slide
        let slides = doc.pptxSlides
        let renderer = UIGraphicsPDFRenderer(bounds: slideRect)
        let pdfData = renderer.pdfData { ctx in
            if slides.isEmpty {
                ctx.beginPage()
                UIColor.white.setFill()
                ctx.fill(slideRect)
                return
            }
            for slide in slides {
                ctx.beginPage()
                UIColor.white.setFill()
                ctx.fill(slideRect)

                if let bgData = slide.backgroundImageData, let bgImg = UIImage(data: bgData) {
                    let scale = min(slideRect.width / max(1, bgImg.size.width), slideRect.height / max(1, bgImg.size.height))
                    let dw = bgImg.size.width * scale
                    let dh = bgImg.size.height * scale
                    bgImg.draw(in: CGRect(
                        x: (slideRect.width - dw) * 0.5,
                        y: (slideRect.height - dh) * 0.5,
                        width: dw,
                        height: dh
                    ))
                }

                for box in slide.textBoxes {
                    let rect = CGRect(
                        x: CGFloat(box.normX) * slideRect.width,
                        y: CGFloat(box.normY) * slideRect.height,
                        width: CGFloat(box.normW) * slideRect.width,
                        height: CGFloat(box.normH) * slideRect.height
                    )
                    if slide.backgroundImageData != nil {
                        UIColor(white: 1.0, alpha: 0.88).setFill()
                        UIBezierPath(roundedRect: rect, cornerRadius: 4).fill()
                    }
                    let fontPt = CGFloat(max(9.0, min(46.0, box.fontPt * 0.88)))
                    let attrs: [NSAttributedString.Key: Any] = [
                        .font: box.bold ? UIFont.boldSystemFont(ofSize: fontPt) : UIFont.systemFont(ofSize: fontPt),
                        .foregroundColor: UIColor(red: 0.06, green: 0.09, blue: 0.16, alpha: 1.0)
                    ]
                    (box.text as NSString).draw(in: rect.insetBy(dx: 4, dy: 2), withAttributes: attrs)
                }
            }
        }
        return (pdfData, max(1, slides.count))
    }

    // MARK: - 3. Visual PDF Page Editor & Vector Circular / Oval Official Red Seal Stamp

    static func renderOfficialSealPreview(
        config: OfficialSealConfig,
        size: CGSize = CGSize(width: 240, height: 240)
    ) -> UIImage {
        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 2.0
        fmt.opaque = false
        return UIGraphicsImageRenderer(size: size, format: fmt).image { ctx in
            let inset = CGRect(origin: .zero, size: size).insetBy(dx: 8, dy: 8)
            drawOfficialSeal(config: config, in: inset, cg: ctx.cgContext)
        }
    }

    static func drawOfficialSeal(config: OfficialSealConfig, in rect: CGRect, cg: CGContext) {
        guard rect.width >= 16, rect.height >= 16 else { return }
        cg.saveGState()
        defer { cg.restoreGState() }

        let sealColor = UIColor(pinHex: config.colorHex, fallback: UIColor(red: 0.85, green: 0.16, blue: 0.13, alpha: 0.92))
            .withAlphaComponent(0.90)
        sealColor.setStroke()
        sealColor.setFill()

        if config.shape == .circular {
            let side = min(rect.width, rect.height)
            let square = CGRect(
                x: rect.midX - side * 0.5,
                y: rect.midY - side * 0.5,
                width: side,
                height: side
            )
            let radius = side * 0.46
            let center = CGPoint(x: square.midX, y: square.midY)

            // Outer official ring
            let ringWidth = max(2.2, side * 0.036)
            let outer = UIBezierPath(arcCenter: center, radius: radius, startAngle: 0, endAngle: .pi * 2, clockwise: true)
            outer.lineWidth = ringWidth
            outer.stroke()

            // Center five-pointed star ★
            if config.includeStar {
                drawFivePointStar(center: center, outerRadius: side * 0.145, color: sealColor, cg: cg)
            }

            // Curved top arc company/unit header text
            let arcChars = Array(config.topArcText.trimmingCharacters(in: .whitespacesAndNewlines))
            if !arcChars.isEmpty {
                let textRadius = radius * 0.75
                let fontSize = max(8.0, min(side * 0.115, (side * 1.15) / CGFloat(max(6, arcChars.count))))
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.boldSystemFont(ofSize: fontSize),
                    .foregroundColor: sealColor
                ]
                let totalSpan = min(.pi * 1.36, CGFloat(max(1, arcChars.count - 1)) * 0.24)
                let startAngle = -.pi * 0.5 - totalSpan * 0.5
                let step = arcChars.count > 1 ? (totalSpan / CGFloat(arcChars.count - 1)) : 0.0

                for (idx, ch) in arcChars.enumerated() {
                    let angle: CGFloat = arcChars.count == 1 ? (-CGFloat.pi * 0.5) : (startAngle + CGFloat(idx) * step)
                    let px = center.x + textRadius * CoreGraphics.cos(angle)
                    let py = center.y + textRadius * CoreGraphics.sin(angle)
                    let s = String(ch) as NSString
                    let sz = s.size(withAttributes: attrs)
                    cg.saveGState()
                    cg.translateBy(x: px, y: py)
                    cg.rotate(by: angle + .pi * 0.5)
                    s.draw(at: CGPoint(x: -sz.width * 0.5, y: -sz.height * 0.5), withAttributes: attrs)
                    cg.restoreGState()
                }
            }

            // Center / bottom horizontal seal text
            let sub = config.bottomSubText.trimmingCharacters(in: .whitespacesAndNewlines)
            if !sub.isEmpty {
                let subFont = UIFont.boldSystemFont(ofSize: max(7.5, side * 0.095))
                let attrs: [NSAttributedString.Key: Any] = [.font: subFont, .foregroundColor: sealColor]
                let ns = sub as NSString
                let sz = ns.size(withAttributes: attrs)
                ns.draw(at: CGPoint(x: center.x - sz.width * 0.5, y: center.y + side * 0.19), withAttributes: attrs)
            }
            let mid = config.centerText.trimmingCharacters(in: .whitespacesAndNewlines)
            if !mid.isEmpty && !config.includeStar {
                let midFont = UIFont.boldSystemFont(ofSize: max(9.0, side * 0.13))
                let attrs: [NSAttributedString.Key: Any] = [.font: midFont, .foregroundColor: sealColor]
                let ns = mid as NSString
                let sz = ns.size(withAttributes: attrs)
                ns.draw(at: CGPoint(x: center.x - sz.width * 0.5, y: center.y - sz.height * 0.5), withAttributes: attrs)
            }
        } else {
            // Oval financial / review stamp (4:2.7 aspect)
            let w = rect.width * 0.94
            let h = min(rect.height * 0.92, w * 0.68)
            let ovalRect = CGRect(x: rect.midX - w * 0.5, y: rect.midY - h * 0.5, width: w, height: h)
            let outer = UIBezierPath(ovalIn: ovalRect)
            outer.lineWidth = max(2.0, min(w, h) * 0.04)
            outer.stroke()

            let inner = UIBezierPath(ovalIn: ovalRect.insetBy(dx: max(3.5, w * 0.035), dy: max(3.5, h * 0.045)))
            inner.lineWidth = max(1.0, min(w, h) * 0.015)
            inner.stroke()

            let topStr = config.topArcText.trimmingCharacters(in: .whitespacesAndNewlines)
            if !topStr.isEmpty {
                let para = NSMutableParagraphStyle()
                para.alignment = .center
                let fSize = max(7.5, min(h * 0.14, (w * 0.76) / CGFloat(max(5, topStr.count))))
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.boldSystemFont(ofSize: fSize),
                    .foregroundColor: sealColor,
                    .paragraphStyle: para
                ]
                (topStr as NSString).draw(
                    in: CGRect(x: ovalRect.minX + w * 0.12, y: ovalRect.minY + h * 0.18, width: w * 0.76, height: h * 0.24),
                    withAttributes: attrs
                )
            }

            let centerStr = config.centerText.trimmingCharacters(in: .whitespacesAndNewlines)
            if !centerStr.isEmpty {
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.boldSystemFont(ofSize: max(9.5, h * 0.20)),
                    .foregroundColor: sealColor
                ]
                let ns = centerStr as NSString
                let sz = ns.size(withAttributes: attrs)
                ns.draw(at: CGPoint(x: ovalRect.midX - sz.width * 0.5, y: ovalRect.midY - sz.height * 0.45), withAttributes: attrs)
            }

            let botStr = config.bottomSubText.trimmingCharacters(in: .whitespacesAndNewlines)
            if !botStr.isEmpty {
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.boldSystemFont(ofSize: max(7.0, h * 0.13)),
                    .foregroundColor: sealColor
                ]
                let ns = botStr as NSString
                let sz = ns.size(withAttributes: attrs)
                ns.draw(at: CGPoint(x: ovalRect.midX - sz.width * 0.5, y: ovalRect.maxY - h * 0.29), withAttributes: attrs)
            }
        }
    }

    private static func drawFivePointStar(center: CGPoint, outerRadius: CGFloat, color: UIColor, cg: CGContext) {
        let innerRadius = outerRadius * 0.382
        let path = UIBezierPath()
        for i in 0..<10 {
            let r: CGFloat = (i % 2 == 0) ? outerRadius : innerRadius
            let angle: CGFloat = -CGFloat.pi * 0.5 + CGFloat(i) * (CGFloat.pi / 5.0)
            let pt = CGPoint(x: center.x + r * CoreGraphics.cos(angle), y: center.y + r * CoreGraphics.sin(angle))
            if i == 0 { path.move(to: pt) } else { path.addLine(to: pt) }
        }
        path.close()
        color.setFill()
        path.fill()
    }

    static func exportVisuallyEditedPdf(
        sourceURL: URL,
        pageDescriptors: [PdfEditablePageDescriptor]
    ) -> Result<Data, Error> {
        let accessed = sourceURL.startAccessingSecurityScopedResource()
        defer { if accessed { sourceURL.stopAccessingSecurityScopedResource() } }

        guard let srcDoc = PDFDocument(url: sourceURL), srcDoc.pageCount > 0 else {
            return .failure(makeError(270, "无法读取源 PDF 文档"))
        }
        guard !pageDescriptors.isEmpty else {
            return .failure(makeError(271, "请至少保留 1 页 PDF 页面"))
        }

        let defaultBounds = CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
        let renderer = UIGraphicsPDFRenderer(bounds: defaultBounds)
        var writtenPages = 0

        let pdfData = renderer.pdfData { ctx in
            for desc in pageDescriptors {
                guard desc.sourcePageIndex >= 0,
                      desc.sourcePageIndex < srcDoc.pageCount,
                      let origPage = srcDoc.page(at: desc.sourcePageIndex),
                      let pageCopy = (origPage.copy() as? PDFPage) ?? srcDoc.page(at: desc.sourcePageIndex) else {
                    continue
                }
                let baseRot = ((pageCopy.rotation % 360) + 360) % 360
                let extraRot = ((desc.extraRotationDeg % 360) + 360) % 360
                let totalRot = (baseRot + extraRot) % 360
                pageCopy.rotation = totalRot

                let media = pageCopy.bounds(for: .mediaBox)
                let swap = (totalRot == 90 || totalRot == 270)
                let dispW = max(72.0, swap ? media.height : media.width)
                let dispH = max(72.0, swap ? media.width : media.height)
                let pageRect = CGRect(x: 0, y: 0, width: dispW, height: dispH)

                ctx.beginPage(withBounds: pageRect, pageInfo: [:])
                writtenPages += 1
                let cg = ctx.cgContext

                UIColor.white.setFill()
                cg.fill(pageRect)

                // Draw underlying vector PDF page rotated cleanly into top-left UIKit coordinates
                cg.saveGState()
                cg.translateBy(x: 0, y: dispH)
                cg.scaleBy(x: 1.0, y: -1.0)
                cg.concatenate(pageCopy.transform(for: .mediaBox))
                pageCopy.draw(with: .mediaBox, to: cg)
                cg.restoreGState()

                // Draw visual markups (whiteout+text, highlight, underline, vector official red seal)
                for markup in desc.markups {
                    let rect = CGRect(
                        x: CGFloat(markup.normX) * dispW,
                        y: CGFloat(markup.normY) * dispH,
                        width: max(8.0, CGFloat(markup.normW) * dispW),
                        height: max(6.0, CGFloat(markup.normH) * dispH)
                    )
                    switch markup.kind {
                    case .whiteoutReplace:
                        UIColor.white.setFill()
                        UIBezierPath(rect: rect).fill()
                        let txt = markup.replacementText.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !txt.isEmpty {
                            let ink = UIColor(pinHex: markup.colorHex, fallback: .black)
                            let attrs: [NSAttributedString.Key: Any] = [
                                .font: UIFont.systemFont(ofSize: CGFloat(markup.fontSizePt), weight: .medium),
                                .foregroundColor: ink
                            ]
                            (txt as NSString).draw(in: rect.insetBy(dx: 2, dy: 1), withAttributes: attrs)
                        }

                    case .highlight:
                        let hl = UIColor(pinHex: markup.colorHex, fallback: .systemYellow).withAlphaComponent(0.36)
                        hl.setFill()
                        UIBezierPath(roundedRect: rect, cornerRadius: 2).fill()

                    case .underline:
                        let ul = UIColor(pinHex: markup.colorHex, fallback: .systemRed)
                        ul.setStroke()
                        let line = UIBezierPath()
                        line.lineWidth = max(1.8, min(4.0, rect.height * 0.14))
                        line.move(to: CGPoint(x: rect.minX, y: rect.maxY - 1.0))
                        line.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY - 1.0))
                        line.stroke()

                    case .officialSeal:
                        let cfg = markup.sealConfig ?? OfficialSealConfig()
                        drawOfficialSeal(config: cfg, in: rect, cg: cg)
                    }
                }
            }
        }

        guard writtenPages > 0, !pdfData.isEmpty else {
            return .failure(makeError(272, "导出精编 PDF 失败"))
        }
        return .success(pdfData)
    }

    // MARK: - 4. Cloud OAuth 2.0 PKCE + Keychain Refresh Token Auto-Renewal + OneDrive + /PinShot-DocVault/ Sync

    private static func oauthBundleKeychainKey(sourceId: String) -> String {
        "doc_cloud_oauth_bundle_\(sourceId)"
    }

    static func loadOAuthTokenBundle(sourceId: String) -> CloudOAuthTokenBundle? {
        let jsonStr = KeychainSecretStore.getSecret(forKey: oauthBundleKeychainKey(sourceId: sourceId))
        guard !jsonStr.isEmpty, let data = jsonStr.data(using: .utf8) else { return nil }
        return try? JSONDecoder().decode(CloudOAuthTokenBundle.self, from: data)
    }

    static func saveOAuthTokenBundle(_ bundle: CloudOAuthTokenBundle, forSourceId sourceId: String) {
        if let data = try? JSONEncoder().encode(bundle),
           let str = String(data: data, encoding: .utf8) {
            KeychainSecretStore.setSecret(str, forKey: oauthBundleKeychainKey(sourceId: sourceId))
        }
        KeychainSecretStore.setSecret(bundle.accessToken, forKey: "doc_cloud_sec_\(sourceId)")
    }

    static func removeOAuthTokenBundle(sourceId: String) {
        KeychainSecretStore.removeSecret(forKey: oauthBundleKeychainKey(sourceId: sourceId))
    }

    static func prepareBrowserOAuthSession(
        provider: CloudOAuthProvider,
        clientId: String,
        redirectUri: String = CloudOAuthPkceCodec.defaultRedirectUri
    ) -> Result<(authorizeURL: URL, state: String, codeVerifier: String), Error> {
        let cleanClientId = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanClientId.isEmpty else {
            return .failure(makeError(312, "请先填写开放平台应用的客户端应用 ID"))
        }
        let verifier = CloudOAuthPkceCodec.generateCodeVerifier()
        let challenge = CloudOAuthPkceCodec.computeCodeChallengeS256(verifier: verifier)
        let state = UUID().uuidString.replacingOccurrences(of: "-", with: "")
        guard let authURL = DocUltimateV18Core.buildOAuthAuthorizeURL(
            provider: provider,
            clientId: cleanClientId,
            redirectUri: redirectUri,
            state: state,
            codeChallenge: challenge
        ) else {
            return .failure(makeError(313, "无法构建云盘安全授权链接"))
        }
        return .success((authURL, state, verifier))
    }

    static func completeOAuthCodeExchange(
        provider: CloudOAuthProvider,
        clientId: String,
        clientSecret: String = "",
        rawCodeOrCallbackUrl: String,
        expectedState: String = "",
        codeVerifier: String,
        redirectUri: String = CloudOAuthPkceCodec.defaultRedirectUri,
        sourceId: String = ""
    ) async -> Result<CloudOAuthTokenBundle, Error> {
        switch CloudOAuthPkceCodec.extractAuthorizationCodeFromInput(rawCodeOrCallbackUrl, expectedState: expectedState) {
        case .failure(let apiErr):
            return .failure(apiErr)
        case .success(let code):
            return await exchangeOAuthCodeForTokens(
                provider: provider,
                clientId: clientId.trimmingCharacters(in: .whitespacesAndNewlines),
                clientSecret: clientSecret.trimmingCharacters(in: .whitespacesAndNewlines),
                code: code,
                redirectUri: redirectUri,
                codeVerifier: codeVerifier,
                sourceId: sourceId
            )
        }
    }

    @MainActor
    static func authorizeCloudDriveWithPkce(
        provider: CloudOAuthProvider,
        clientId: String,
        clientSecret: String = "",
        redirectUri: String = CloudOAuthPkceCodec.defaultRedirectUri,
        sourceId: String
    ) async -> Result<CloudOAuthTokenBundle, Error> {
        let cleanClientId = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanClientId.isEmpty else {
            return .failure(makeError(312, "请先填写云盘开放平台应用的客户端应用 ID"))
        }
        let verifier = CloudOAuthPkceCodec.generateCodeVerifier()
        let challenge = CloudOAuthPkceCodec.computeCodeChallengeS256(verifier: verifier)
        let state = UUID().uuidString.replacingOccurrences(of: "-", with: "")

        guard let authURL = DocUltimateV18Core.buildOAuthAuthorizeURL(
            provider: provider,
            clientId: cleanClientId,
            redirectUri: redirectUri,
            state: state,
            codeChallenge: challenge
        ) else {
            return .failure(makeError(313, "无法构建云盘安全授权链接"))
        }

        #if canImport(AuthenticationServices)
        let scheme = URL(string: redirectUri)?.scheme ?? CloudOAuthPkceCodec.defaultCallbackScheme
        let presenter = DocOAuthWebSessionPresenter()
        let callbackRes = await presenter.startAuthorization(url: authURL, callbackScheme: scheme)

        switch callbackRes {
        case .failure(let err):
            return .failure(err)
        case .success(let callbackURL):
            switch CloudOAuthPkceCodec.extractAuthorizationCode(from: callbackURL, expectedState: state) {
            case .failure(let apiErr):
                return .failure(apiErr)
            case .success(let code):
                return await exchangeOAuthCodeForTokens(
                    provider: provider,
                    clientId: cleanClientId,
                    clientSecret: clientSecret,
                    code: code,
                    redirectUri: redirectUri,
                    codeVerifier: verifier,
                    sourceId: sourceId
                )
            }
        }
        #else
        return .failure(makeError(311, "当前系统环境不支持内嵌授权会话，请使用浏览器打开授权页并粘贴授权码"))
        #endif
    }

    static func exchangeOAuthCodeForTokens(
        provider: CloudOAuthProvider,
        clientId: String,
        clientSecret: String = "",
        code: String,
        redirectUri: String = CloudOAuthPkceCodec.defaultRedirectUri,
        codeVerifier: String,
        sourceId: String
    ) async -> Result<CloudOAuthTokenBundle, Error> {
        guard let spec = CloudOAuthPkceCodec.buildTokenExchangeRequest(
            provider: provider,
            clientId: clientId,
            clientSecret: clientSecret,
            code: code,
            redirectUri: redirectUri,
            codeVerifier: codeVerifier
        ) else {
            return .failure(makeError(314, "构建授权码换取令牌请求失败"))
        }

        var req = URLRequest(url: spec.url)
        req.httpMethod = spec.method
        if spec.method == "POST" {
            req.httpBody = spec.body
            req.setValue(spec.contentType, forHTTPHeaderField: "Content-Type")
        }

        do {
            let (data, _) = try await cloudSession.data(for: req)
            switch CloudOAuthPkceCodec.parseOAuthTokenResponse(
                data,
                provider: provider,
                clientId: clientId,
                clientSecret: clientSecret,
                redirectUri: redirectUri
            ) {
            case .success(let bundle):
                if !sourceId.isEmpty {
                    saveOAuthTokenBundle(bundle, forSourceId: sourceId)
                }
                return .success(bundle)
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        } catch {
            return .failure(makeError(315, "换取云盘令牌网络请求失败：\(error.localizedDescription)"))
        }
    }

    static func refreshCloudOAuthToken(
        sourceId: String,
        bundle: CloudOAuthTokenBundle
    ) async -> Result<CloudOAuthTokenBundle, Error> {
        guard !bundle.refreshToken.isEmpty,
              let spec = CloudOAuthPkceCodec.buildTokenRefreshRequest(
                provider: bundle.provider,
                clientId: bundle.clientId,
                clientSecret: bundle.clientSecret,
                refreshToken: bundle.refreshToken
              ) else {
            return .failure(makeError(316, "当前云盘源未配置可用的刷新令牌"))
        }

        var req = URLRequest(url: spec.url)
        req.httpMethod = spec.method
        if spec.method == "POST" {
            req.httpBody = spec.body
            req.setValue(spec.contentType, forHTTPHeaderField: "Content-Type")
        }

        do {
            let (data, _) = try await cloudSession.data(for: req)
            switch CloudOAuthPkceCodec.parseOAuthTokenResponse(
                data,
                provider: bundle.provider,
                clientId: bundle.clientId,
                clientSecret: bundle.clientSecret,
                redirectUri: bundle.redirectUri,
                fallbackRefreshToken: bundle.refreshToken
            ) {
            case .success(let renewed):
                saveOAuthTokenBundle(renewed, forSourceId: sourceId)
                return .success(renewed)
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        } catch {
            return .failure(makeError(317, "自动刷新云盘令牌失败：\(error.localizedDescription)"))
        }
    }

    /// Automatically checks Keychain OAuth bundle before cloud operations and renews expired access tokens via refresh_token.
    static func ensureFreshCloudSourceToken(_ source: MediaSourceConfig) async -> MediaSourceConfig {
        guard CloudOAuthProvider.from(sourceKind: source.kind) != nil,
              let bundle = loadOAuthTokenBundle(sourceId: source.id) else {
            return source
        }
        var updated = source
        if bundle.isExpiringSoon() && !bundle.refreshToken.isEmpty && !bundle.clientId.isEmpty {
            if case .success(let renewed) = await refreshCloudOAuthToken(sourceId: source.id, bundle: bundle) {
                updated.secret = renewed.accessToken
                return updated
            }
        }
        if !bundle.accessToken.isEmpty {
            updated.secret = bundle.accessToken
        }
        return updated
    }

    // MARK: Microsoft Graph OneDrive Directory / Download / Upload

    static func listOneDriveDirectory(
        source: MediaSourceConfig,
        normDir: String
    ) async -> Result<[CloudDriveDocItem], Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(320, "请先为 OneDrive 完成安全授权登录或填写访问令牌"))
        }
        guard let url = CloudDriveOpenApiCodec.buildOneDriveChildrenURL(baseEndpoint: source.endpoint, remoteDir: normDir) else {
            return .failure(makeError(321, "OneDrive 目录地址无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")

        do {
            let (data, resp) = try await cloudSession.data(for: req)
            if let http = resp as? HTTPURLResponse, http.statusCode == 404 {
                return .success([])
            }
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                if case .failure(let e) = CloudDriveOpenApiCodec.parseOneDriveChildrenJSON(data, sourceId: source.id, currentRemoteDir: normDir) {
                    return .failure(e)
                }
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(322, "读取 OneDrive 目录失败 (HTTP \(code))"))
            }
            switch CloudDriveOpenApiCodec.parseOneDriveChildrenJSON(data, sourceId: source.id, currentRemoteDir: normDir) {
            case .success(let items):
                return .success(items)
            case .failure(let apiErr):
                return .failure(apiErr)
            }
        } catch {
            return .failure(makeError(323, "连接 OneDrive 失败：\(error.localizedDescription)"))
        }
    }

    static func uploadOneDriveFile(
        source: MediaSourceConfig,
        remotePath: String,
        data: Data,
        mimeType: String
    ) async -> Result<String, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(324, "请先为 OneDrive 完成安全授权登录或填写访问令牌"))
        }
        guard let url = CloudDriveOpenApiCodec.buildOneDriveUploadContentURL(baseEndpoint: source.endpoint, remoteFilePath: remotePath) else {
            return .failure(makeError(325, "OneDrive 上传路径无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "PUT"
        req.httpBody = data
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue(mimeType.isEmpty ? "application/octet-stream" : mimeType, forHTTPHeaderField: "Content-Type")

        do {
            let (_, resp) = try await cloudSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(326, "上传至 OneDrive 失败 (HTTP \(code))"))
            }
            return .success(remotePath)
        } catch {
            return .failure(makeError(327, "上传至 OneDrive 失败：\(error.localizedDescription)"))
        }
    }

    static func downloadOneDriveFile(
        source: MediaSourceConfig,
        item: CloudDriveDocItem,
        dest: URL
    ) async -> Result<URL, Error> {
        let token = CloudDriveOpenApiCodec.normalizeBearerToken(source.secret)
        guard !token.isEmpty else {
            return .failure(makeError(328, "请先为 OneDrive 完成安全授权登录或填写访问令牌"))
        }
        guard let url = CloudDriveOpenApiCodec.buildOneDriveDownloadContentURL(
            baseEndpoint: source.endpoint,
            itemId: item.remoteFileId,
            remotePath: item.remotePath
        ) else {
            return .failure(makeError(329, "OneDrive 文件下载地址无效"))
        }
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")

        do {
            let (data, resp) = try await cdnSession.data(for: req)
            guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                return .failure(makeError(330, "下载 OneDrive 文件失败 (HTTP \(code))"))
            }
            guard data.count <= maxCloudDownloadBytes else {
                return .failure(makeError(331, "文件体积超过 80MB 移动端处理上限"))
            }
            try data.write(to: dest, options: .atomic)
            return .success(dest)
        } catch {
            return .failure(makeError(332, "下载 OneDrive 文件失败：\(error.localizedDescription)"))
        }
    }

    // MARK: 1-Tap Bidirectional /PinShot-DocVault/ Document Sync

    static func syncDocVaultBidirectional(
        studio: StudioStore,
        source: MediaSourceConfig,
        vaultRemoteDir: String = DocVaultSyncPlanner.defaultVaultDir
    ) async -> Result<DocVaultSyncReport, Error> {
        guard source.kind.supportsDocCloudBrowse else {
            return .failure(makeError(340, "当前数据源不支持双向文档库同步，请选择阿里云盘、百度网盘、OneDrive 或 WebDAV 源"))
        }
        let normVault = DocScannerAlgorithms.normalizeRemoteDir(vaultRemoteDir)
        let localVaultURL = studio.rootDir.appendingPathComponent("PinShot-DocVault", isDirectory: true)
        try? FileManager.default.createDirectory(at: localVaultURL, withIntermediateDirectories: true)

        // Seed any recent converted files into local PinShot-DocVault if not yet present
        for rec in loadConvertedFiles().prefix(40) {
            let srcURL = URL(fileURLWithPath: rec.filePath)
            guard FileManager.default.fileExists(atPath: srcURL.path) else { continue }
            let dstURL = localVaultURL.appendingPathComponent(srcURL.lastPathComponent)
            if !FileManager.default.fileExists(atPath: dstURL.path) {
                try? FileManager.default.copyItem(at: srcURL, to: dstURL)
            }
        }

        // Ensure WebDAV directory exists if syncing against WebDAV
        if source.kind.isWebDavCompatible {
            await ensureWebDavDirectoryExists(source: source, normDir: normVault)
        }

        let remoteItems: [CloudDriveDocItem]
        switch await listCloudDriveDirectory(source: source, remoteDir: normVault) {
        case .success(let items):
            remoteItems = items
        case .failure:
            // Remote /PinShot-DocVault may not exist yet prior to first upload
            remoteItems = []
        }

        // Scan local PinShot-DocVault files
        let localURLs = (try? FileManager.default.contentsOfDirectory(
            at: localVaultURL,
            includingPropertiesForKeys: [.isDirectoryKey, .fileSizeKey, .contentModificationDateKey],
            options: [.skipsHiddenFiles]
        )) ?? []

        var localMetas: [VaultSyncFileMeta] = []
        for fURL in localURLs {
            let vals = try? fURL.resourceValues(forKeys: [.isDirectoryKey, .fileSizeKey, .contentModificationDateKey])
            if vals?.isDirectory == true { continue }
            let sz = Int64(vals?.fileSize ?? 0)
            let modMs = Int64((vals?.contentModificationDate?.timeIntervalSince1970 ?? 0) * 1000.0)
            let ext = fURL.pathExtension.lowercased()
            let mime = UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
            localMetas.append(VaultSyncFileMeta(
                fileName: fURL.lastPathComponent,
                localPath: fURL.path,
                sizeBytes: sz,
                modifiedMs: modMs,
                mimeType: mime
            ))
        }

        let cpKey = "\(vaultCheckpointPrefix)\(source.id)"
        var checkpoints: [String: VaultSyncCheckpoint] = [:]
        if let rawCp = UserDefaults.standard.data(forKey: cpKey),
           let decoded = try? JSONDecoder().decode([String: VaultSyncCheckpoint].self, from: rawCp) {
            checkpoints = decoded
        }

        let plan = DocVaultSyncPlanner.planBidirectionalSync(
            localFiles: localMetas,
            remoteItems: remoteItems,
            checkpoints: checkpoints,
            vaultRemoteDir: normVault
        )

        var uploaded = 0
        var downloaded = 0
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000.0)

        for up in plan.toUpload {
            guard let bytes = try? Data(contentsOf: URL(fileURLWithPath: up.localPath)) else { continue }
            let res = await uploadFileToCloudDrive(
                source: source,
                remoteDir: normVault,
                fileName: up.fileName,
                data: bytes,
                mimeType: up.mimeType
            )
            if case .success = res {
                uploaded += 1
                checkpoints[up.fileName] = VaultSyncCheckpoint(
                    fileName: up.fileName,
                    localModifiedMs: up.modifiedMs,
                    remoteModifiedMs: nowMs,
                    sizeBytes: up.sizeBytes
                )
            }
        }

        var updatedConverted = loadConvertedFiles()
        var convertedDirty = false

        for dl in plan.toDownload {
            let dlRes = await downloadCloudDriveFile(studio: studio, source: source, item: dl)
            if case .success(let tmpURL) = dlRes, let bytes = try? Data(contentsOf: tmpURL) {
                let vaultFileURL = localVaultURL.appendingPathComponent(dl.name)
                try? bytes.write(to: vaultFileURL, options: .atomic)
                try? FileManager.default.removeItem(at: tmpURL)
                downloaded += 1

                let localAttrs = try? FileManager.default.attributesOfItem(atPath: vaultFileURL.path)
                let locMod = Int64(((localAttrs?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? Date().timeIntervalSince1970) * 1000.0)
                checkpoints[dl.name] = VaultSyncCheckpoint(
                    fileName: dl.name,
                    localModifiedMs: locMod,
                    remoteModifiedMs: dl.modifiedMs > 0 ? dl.modifiedMs : nowMs,
                    sizeBytes: Int64(bytes.count)
                )

                if !updatedConverted.contains(where: { $0.filePath == vaultFileURL.path }) {
                    let ext = vaultFileURL.pathExtension.isEmpty ? "DOC" : vaultFileURL.pathExtension.uppercased()
                    updatedConverted.insert(ConvertedFileRecord(
                        id: "vault_\(nowMs)_\(UUID().uuidString.prefix(5))",
                        title: vaultFileURL.deletingPathExtension().lastPathComponent,
                        format: ext,
                        filePath: vaultFileURL.path,
                        sizeBytes: Int64(bytes.count),
                        createdAtMs: nowMs,
                        sourceTag: "云端文档库同步"
                    ), at: 0)
                    convertedDirty = true
                }
            }
        }

        if convertedDirty {
            saveConvertedFiles(updatedConverted)
        }
        if let cpData = try? JSONEncoder().encode(checkpoints) {
            UserDefaults.standard.set(cpData, forKey: cpKey)
        }

        return .success(DocVaultSyncReport(
            vaultRemoteDir: normVault,
            uploadedCount: uploaded,
            downloadedCount: downloaded,
            upToDateCount: plan.skippedUpToDate.count,
            syncedAtMs: nowMs
        ))
    }

    private static func ensureWebDavDirectoryExists(source: MediaSourceConfig, normDir: String) async {
        let ep = source.endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let url = MediaSourceScraper.buildWebDavURL(baseEndpoint: ep, path: normDir, trailingSlash: true) else { return }
        var req = URLRequest(url: url)
        req.httpMethod = "MKCOL"
        if !source.username.isEmpty || !source.secret.isEmpty {
            let raw = Data("\(source.username):\(source.secret)".utf8).base64EncodedString()
            req.setValue("Basic \(raw)", forHTTPHeaderField: "Authorization")
        }
        _ = try? await cloudSession.data(for: req)
    }

    // MARK: - 5. Four Vertical Pro Tools Native Helpers

    static func extractTextAndLinesFromDocument(url: URL) async -> Result<(text: String, lines: [OcrLineBox]), Error> {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }

        let ext = url.pathExtension.lowercased()
        if ext == "pdf" {
            let vectorText = (PDFDocument(url: url)?.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if vectorText.count >= 24 {
                return .success((vectorText, []))
            }
            let pages = renderPdfPages(url: url, maxPages: 12, maxEdge: 1600)
            guard !pages.isEmpty else {
                return .failure(makeError(350, "无法读取所选 PDF 文档"))
            }
            switch await batchRecognizeOcr(images: pages, pageBreak: false) {
            case .success(let res):
                let combined = res.rawText.isEmpty ? res.formattedText : res.rawText
                return .success((combined, res.lines))
            case .failure(let err):
                return .failure(err)
            }
        } else if ["docx", "xlsx", "pptx"].contains(ext), let data = try? Data(contentsOf: url) {
            if case .success(let parsed) = OfficeOpenXmlParser.parseOfficeArchive(data: data, fileExtension: ext) {
                var parts: [String] = []
                for b in parsed.docxBlocks {
                    switch b {
                    case .heading(_, let t), .paragraph(let t, _), .formula(let t): parts.append(t)
                    case .table(let tbl): parts.append(contentsOf: tbl.rows.map { $0.joined(separator: " ") })
                    case .image: break
                    }
                }
                for sh in parsed.xlsxSheets {
                    parts.append(contentsOf: sh.table.rows.map { $0.joined(separator: " ") })
                }
                for sl in parsed.pptxSlides {
                    parts.append(contentsOf: sl.textBoxes.map(\.text))
                }
                return .success((parts.joined(separator: "\n"), []))
            }
        }

        if let data = try? Data(contentsOf: url), let img = UIImage(data: data) {
            switch await recognizeStructuredOcr(image: img) {
            case .success(let res):
                return .success((res.rawText + "\n" + res.formattedText, res.lines))
            case .failure(let err):
                return .failure(err)
            }
        }
        return .failure(makeError(351, "无法读取该文档或图片"))
    }

    static func parseBatchInvoices(urls: [URL], images: [UIImage]) async -> InvoiceBatchSummary {
        var rawRecords: [ElectronicInvoiceRecord] = []
        for url in urls {
            if case .success(let pair) = await extractTextAndLinesFromDocument(url: url) {
                rawRecords.append(InvoiceBatchAnalyzer.parseElectronicInvoice(
                    text: pair.text,
                    sourceFileName: url.lastPathComponent
                ))
            }
        }
        for (idx, img) in images.enumerated() {
            if case .success(let ocr) = await recognizeStructuredOcr(image: img) {
                rawRecords.append(InvoiceBatchAnalyzer.parseElectronicInvoice(
                    text: ocr.rawText + "\n" + ocr.formattedText,
                    sourceFileName: "发票图片_\(idx + 1).jpg"
                ))
            }
        }
        return InvoiceBatchAnalyzer.analyzeBatch(rawRecords)
    }

    static func renderContractDiffPdfReport(
        _ report: ContractDiffReport,
        titleA: String = "基准原版合同",
        titleB: String = "待核验比对合同"
    ) -> Data {
        let pageRect = CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
        let margin: CGFloat = 42.0
        let contentRect = CGRect(x: margin, y: margin, width: pageRect.width - margin * 2.0, height: pageRect.height - margin * 2.0)

        let fullAttr = NSMutableAttributedString()
        let hPara = NSMutableParagraphStyle()
        hPara.paragraphSpacing = 8.0

        fullAttr.append(NSAttributedString(
            string: "合同防篡改逐字比对报告\n",
            attributes: [
                .font: UIFont.boldSystemFont(ofSize: 18.0),
                .foregroundColor: UIColor(red: 0.06, green: 0.09, blue: 0.16, alpha: 1.0),
                .paragraphStyle: hPara
            ]
        ))

        let summaryLine = String(
            format: "基准文档：%@  |  比对文档：%@\n全文一致性：%.1f%%  ·  修改 %d 处  ·  新增 %d 字  ·  删除 %d 字\n\n",
            titleA, titleB, report.similarityPct, report.modifiedCount, report.addedCharCount, report.removedCharCount
        )
        fullAttr.append(NSAttributedString(
            string: summaryLine,
            attributes: [
                .font: UIFont.systemFont(ofSize: 11.0, weight: .medium),
                .foregroundColor: UIColor(red: 0.28, green: 0.34, blue: 0.44, alpha: 1.0)
            ]
        ))

        if !report.riskAlerts.isEmpty {
            fullAttr.append(NSAttributedString(
                string: "重点风险变动提醒：\n",
                attributes: [
                    .font: UIFont.boldSystemFont(ofSize: 12.5),
                    .foregroundColor: UIColor(red: 0.72, green: 0.33, blue: 0.04, alpha: 1.0)
                ]
            ))
            for alert in report.riskAlerts {
                fullAttr.append(NSAttributedString(
                    string: "• \(alert)\n",
                    attributes: [
                        .font: UIFont.systemFont(ofSize: 11.0, weight: .semibold),
                        .foregroundColor: UIColor(red: 0.65, green: 0.26, blue: 0.04, alpha: 1.0)
                    ]
                ))
            }
            fullAttr.append(NSAttributedString(string: "\n"))
        }

        let bodyPara = NSMutableParagraphStyle()
        bodyPara.lineSpacing = 4.5
        bodyPara.paragraphSpacing = 6.0

        for seg in report.segments {
            switch seg.kind {
            case .unchanged:
                fullAttr.append(NSAttributedString(
                    string: seg.newText,
                    attributes: [
                        .font: UIFont.systemFont(ofSize: 11.5),
                        .foregroundColor: UIColor(red: 0.10, green: 0.14, blue: 0.22, alpha: 1.0),
                        .paragraphStyle: bodyPara
                    ]
                ))
            case .removed:
                fullAttr.append(NSAttributedString(
                    string: seg.oldText,
                    attributes: [
                        .font: UIFont.boldSystemFont(ofSize: 11.5),
                        .foregroundColor: UIColor(red: 0.73, green: 0.11, blue: 0.11, alpha: 1.0),
                        .backgroundColor: UIColor(red: 0.99, green: 0.89, blue: 0.89, alpha: 1.0),
                        .strikethroughStyle: NSUnderlineStyle.single.rawValue,
                        .paragraphStyle: bodyPara
                    ]
                ))
            case .added:
                fullAttr.append(NSAttributedString(
                    string: seg.newText,
                    attributes: [
                        .font: UIFont.boldSystemFont(ofSize: 11.5),
                        .foregroundColor: UIColor(red: 0.08, green: 0.50, blue: 0.24, alpha: 1.0),
                        .backgroundColor: UIColor(red: 0.86, green: 0.98, blue: 0.90, alpha: 1.0),
                        .underlineStyle: NSUnderlineStyle.single.rawValue,
                        .paragraphStyle: bodyPara
                    ]
                ))
            case .modified:
                fullAttr.append(NSAttributedString(
                    string: "[原:\(seg.oldText) → 改:\(seg.newText)]",
                    attributes: [
                        .font: UIFont.boldSystemFont(ofSize: 11.5),
                        .foregroundColor: UIColor(red: 0.68, green: 0.32, blue: 0.03, alpha: 1.0),
                        .backgroundColor: UIColor(red: 0.996, green: 0.95, blue: 0.78, alpha: 1.0),
                        .paragraphStyle: bodyPara
                    ]
                ))
            }
        }

        let storage = NSTextStorage(attributedString: fullAttr)
        let layoutManager = NSLayoutManager()
        storage.addLayoutManager(layoutManager)

        let renderer = UIGraphicsPDFRenderer(bounds: pageRect)
        return renderer.pdfData { ctx in
            var glyphIndex = 0
            let totalGlyphs = layoutManager.numberOfGlyphs
            var pages = 0
            while glyphIndex < totalGlyphs && pages < 120 {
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
                pages += 1
            }
            if pages == 0 {
                ctx.beginPage()
                UIColor.white.setFill()
                ctx.fill(pageRect)
            }
        }
    }

    static func detectPhotoObjects(
        image: UIImage,
        preset: ObjectCountPreset,
        sensitivity: Double
    ) -> [DetectedCountMarker] {
        let norm = StudioImageEngine.normalizeOrientation(image, maxDimension: 1200)
        guard let (rgba, w, h) = StudioImageEngine.rgbaData(from: norm) else { return [] }
        return PhotoObjectCounterEngine.detectObjectsRgba(
            rgba: rgba,
            width: w,
            height: h,
            preset: preset,
            sensitivity: sensitivity
        )
    }

    static func renderObjectCountProofImage(
        base: UIImage,
        markers: [DetectedCountMarker],
        preset: ObjectCountPreset
    ) -> UIImage {
        let norm = StudioImageEngine.normalizeOrientation(base, maxDimension: 2000)
        let sz = norm.size
        let bannerH = max(44.0, sz.height * 0.065)
        let canvasSize = CGSize(width: sz.width, height: sz.height + bannerH)
        let minSide = min(sz.width, sz.height)

        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = 1.0
        fmt.opaque = true
        return UIGraphicsImageRenderer(size: canvasSize, format: fmt).image { ctx in
            let cg = ctx.cgContext
            norm.draw(in: CGRect(x: 0, y: 0, width: sz.width, height: sz.height))

            for m in markers {
                let cx = CGFloat(m.normX) * sz.width
                let cy = CGFloat(m.normY) * sz.height
                let rad = max(12.0, min(36.0, CGFloat(m.normRadius) * minSide * 0.85))
                let badgeRect = CGRect(x: cx - rad, y: cy - rad, width: rad * 2.0, height: rad * 2.0)

                let fill = m.isManual
                    ? UIColor(red: 0.96, green: 0.62, blue: 0.04, alpha: 0.90)
                    : UIColor(red: 0.09, green: 0.52, blue: 0.96, alpha: 0.88)
                fill.setFill()
                let circle = UIBezierPath(ovalIn: badgeRect)
                circle.fill()
                UIColor.white.setStroke()
                circle.lineWidth = max(1.8, rad * 0.14)
                circle.stroke()

                let label = "\(m.index)" as NSString
                let fontSize = max(9.5, rad * (m.index >= 100 ? 0.78 : 0.96))
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.boldSystemFont(ofSize: fontSize),
                    .foregroundColor: UIColor.white
                ]
                let tSize = label.size(withAttributes: attrs)
                label.draw(at: CGPoint(x: cx - tSize.width * 0.5, y: cy - tSize.height * 0.5), withAttributes: attrs)
            }

            // Bottom proof summary footer bar
            let footerRect = CGRect(x: 0, y: sz.height, width: sz.width, height: bannerH)
            UIColor(red: 0.06, green: 0.09, blue: 0.16, alpha: 1.0).setFill()
            cg.fill(footerRect)

            let df = DateFormatter()
            df.dateFormat = "yyyy-MM-dd HH:mm"
            let summary = "瞬贴拍照计数核验单 · \(preset.label) · 共计 \(markers.count) 个 · \(df.string(from: Date()))" as NSString
            let fAttrs: [NSAttributedString.Key: Any] = [
                .font: UIFont.boldSystemFont(ofSize: max(13.0, bannerH * 0.36)),
                .foregroundColor: UIColor.white
            ]
            let fSize = summary.size(withAttributes: fAttrs)
            summary.draw(
                at: CGPoint(x: 18.0, y: sz.height + (bannerH - fSize.height) * 0.5),
                withAttributes: fAttrs
            )
        }
    }
}
