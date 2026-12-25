import PhotosUI
import PinShotCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

// MARK: - 1. Math & Chemical Formula Recognition Card (Embedded in OcrTableTabView)

struct FormulaRecognitionCardView: View {
    @Binding var formulas: [RecognizedFormula]
    let isTwoColumnLayout: Bool
    let onNotify: (String) -> Void

    @State private var manualExpr: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("数学公式与化学方程式识别（\(formulas.count) 项）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Spacer()
                if isTwoColumnLayout {
                    Text("双栏排版已识别")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(StudioTheme.success)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(StudioTheme.success.opacity(0.16))
                        .clipShape(Capsule())
                }
            }

            Text("自动解析分式、上下标、根式、积分、矩阵与化学反应方程式，导出 Word 时自动嵌入原生可编辑公式。")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)

            HStack(spacing: 8) {
                TextField("输入或粘贴公式/化学方程式，如 (a+b)/(c+d) 或 2H2 + O2 = 2H2O", text: $manualExpr)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                    .autocorrectionDisabled()
                    .textInputAutocapitalization(.never)

                Button("解析添加") {
                    let trimmed = manualExpr.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !trimmed.isEmpty else { return }
                    let parsed = MathChemFormulaRecognizer.recognizeFormula(from: trimmed)
                    formulas.insert(parsed, at: 0)
                    manualExpr = ""
                    onNotify("已解析为\(parsed.kind.label)，可复制 LaTeX / MathML 或导出 Word")
                }
                .disabled(manualExpr.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            }

            if !formulas.isEmpty {
                ForEach(formulas) { item in
                    formulaRow(item)
                }
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func formulaRow(_ item: RecognizedFormula) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(item.kind.label)
                    .font(.system(size: 10, weight: .bold))
                    .foregroundStyle(item.kind == .chemistry ? StudioTheme.success : StudioTheme.brandText)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background((item.kind == .chemistry ? StudioTheme.success : StudioTheme.brandPrimary).opacity(0.16))
                    .clipShape(Capsule())

                Text(item.rawExpression)
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                    .lineLimit(1)

                Spacer()

                Button(role: .destructive) {
                    formulas.removeAll { $0.id == item.id }
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.caption)
                        .foregroundStyle(StudioTheme.textMuted)
                }
                .accessibilityLabel("移除该公式")
            }

            Text(item.latex)
                .font(.caption2.monospaced())
                .foregroundStyle(StudioTheme.brandText)
                .textSelection(.enabled)
                .padding(7)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(StudioTheme.stage)
                .clipShape(RoundedRectangle(cornerRadius: 7))

            HStack(spacing: 8) {
                Button {
                    UIPasteboard.general.string = item.latex
                    onNotify("已复制 LaTeX 公式代码")
                } label: {
                    Label("复制 LaTeX", systemImage: "doc.on.clipboard")
                        .font(.caption2.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.mini)

                Button {
                    UIPasteboard.general.string = item.mathML
                    onNotify("已复制 MathML 公式代码")
                } label: {
                    Label("复制 MathML", systemImage: "curlybraces")
                        .font(.caption2.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }
        }
        .padding(9)
        .background(StudioTheme.elevated)
        .clipShape(RoundedRectangle(cornerRadius: 10))
    }
}

// MARK: - 2. Interactive Visual PDF Page Editor & Official Red Seal Sheet

struct VisualPdfPageEditorSheet: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var studio: StudioStore

    let sourceURL: URL
    let documentStem: String
    let onSaved: (ConvertedFileRecord, URL) -> Void
    let onNotify: (String) -> Void

    @State private var rawPageThumbs: [UIImage] = []
    @State private var descriptors: [PdfEditablePageDescriptor] = []
    @State private var selectedIdx: Int = 0
    @State private var activeTool: PdfVisualMarkupKind = .whiteoutReplace
    @State private var replacementText: String = ""
    @State private var replacementFontPt: Double = 13.0
    @State private var highlightHex: String = "#FACC15"
    @State private var underlineHex: String = "#DC2626"
    @State private var sealConfig = OfficialSealConfig()
    @State private var dragStart: CGPoint? = nil
    @State private var dragCurrent: CGPoint? = nil
    @State private var loading: Bool = true
    @State private var saving: Bool = false

    private var currentDesc: PdfEditablePageDescriptor? {
        guard selectedIdx >= 0, selectedIdx < descriptors.count else { return nil }
        return descriptors[selectedIdx]
    }

    private var currentBaseImage: UIImage? {
        guard let desc = currentDesc,
              desc.sourcePageIndex >= 0,
              desc.sourcePageIndex < rawPageThumbs.count else { return nil }
        return rawPageThumbs[desc.sourcePageIndex]
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 8) {
                if loading {
                    Spacer()
                    ProgressView("正在载入 PDF 可视化页面…")
                        .foregroundStyle(StudioTheme.textMuted)
                    Spacer()
                } else if let baseImg = currentBaseImage, let desc = currentDesc {
                    pageCanvasSection(baseImg: baseImg, desc: desc)
                    toolOptionsPanel
                    thumbnailReorderBar
                } else {
                    Spacer()
                    Text("未能读取该 PDF 文档页面")
                        .foregroundStyle(StudioTheme.textMuted)
                    Spacer()
                }
            }
            .padding(.vertical, 6)
            .background(StudioTheme.canvas)
            .navigationTitle("PDF 页面精编与电子红章")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") { dismiss() }
                        .disabled(saving)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(saving ? "保存中…" : "导出 PDF") {
                        saveEditedPdf()
                    }
                    .disabled(loading || saving || descriptors.isEmpty)
                }
            }
            .task {
                loadPages()
            }
        }
        .preferredColorScheme(.dark)
    }

    private func pageCanvasSection(baseImg: UIImage, desc: PdfEditablePageDescriptor) -> some View {
        GeometryReader { geo in
            let rot = ((desc.extraRotationDeg % 360) + 360) % 360
            let swap = (rot == 90 || rot == 270)
            let logicalSize = swap
                ? CGSize(width: baseImg.size.height, height: baseImg.size.width)
                : baseImg.size
            let fitRect = calcAspectFitRect(content: logicalSize, container: geo.size)

            ZStack(alignment: .topLeading) {
                StudioTheme.stage

                Image(uiImage: baseImg)
                    .resizable()
                    .frame(
                        width: swap ? fitRect.height : fitRect.width,
                        height: swap ? fitRect.width : fitRect.height
                    )
                    .rotationEffect(.degrees(Double(rot)))
                    .frame(width: fitRect.width, height: fitRect.height)
                    .position(x: fitRect.midX, y: fitRect.midY)

                ForEach(desc.markups) { item in
                    markupOverlayView(item: item, fitRect: fitRect)
                }

                if let s = dragStart, let c = dragCurrent {
                    let r = CGRect(
                        x: min(s.x, c.x),
                        y: min(s.y, c.y),
                        width: max(4, abs(c.x - s.x)),
                        height: max(4, abs(c.y - s.y))
                    )
                    Rectangle()
                        .fill(StudioTheme.brandPrimary.opacity(0.20))
                        .overlay(Rectangle().stroke(StudioTheme.brandText, lineWidth: 1.5))
                        .frame(width: r.width, height: r.height)
                        .position(x: r.midX, y: r.midY)
                }
            }
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { val in
                        dragStart = val.startLocation
                        dragCurrent = val.location
                    }
                    .onEnded { val in
                        commitGestureMarkup(start: val.startLocation, end: val.location, fitRect: fitRect)
                        dragStart = nil
                        dragCurrent = nil
                    }
            )
        }
        .frame(maxHeight: .infinity)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .padding(.horizontal, 10)
    }

    @ViewBuilder
    private func markupOverlayView(item: PdfVisualMarkupItem, fitRect: CGRect) -> some View {
        let w = max(8, CGFloat(item.normW) * fitRect.width)
        let h = max(6, CGFloat(item.normH) * fitRect.height)
        let cx = fitRect.minX + CGFloat(item.normX) * fitRect.width + w * 0.5
        let cy = fitRect.minY + CGFloat(item.normY) * fitRect.height + h * 0.5

        switch item.kind {
        case .whiteoutReplace:
            ZStack(alignment: .leading) {
                Rectangle().fill(Color.white)
                Text(item.replacementText)
                    .font(.system(size: max(8, CGFloat(item.fontSizePt) * 0.78), weight: .medium))
                    .foregroundStyle(Color.black)
                    .padding(.horizontal, 2)
            }
            .frame(width: w, height: h)
            .position(x: cx, y: cy)

        case .highlight:
            RoundedRectangle(cornerRadius: 2)
                .fill(Color.yellow.opacity(0.38))
                .frame(width: w, height: h)
                .position(x: cx, y: cy)

        case .underline:
            VStack(spacing: 0) {
                Spacer()
                Rectangle()
                    .fill(Color.red)
                    .frame(height: 2.2)
            }
            .frame(width: w, height: h)
            .position(x: cx, y: cy)

        case .officialSeal:
            let sealImg = DocScannerNativeEngine.renderOfficialSealPreview(
                config: item.sealConfig ?? sealConfig,
                size: CGSize(width: 200, height: 200)
            )
            Image(uiImage: sealImg)
                .resizable()
                .scaledToFit()
                .frame(width: w, height: h)
                .position(x: cx, y: cy)
        }
    }

    private var toolOptionsPanel: some View {
        VStack(alignment: .leading, spacing: 8) {
            Picker("标注工具", selection: $activeTool) {
                ForEach(PdfVisualMarkupKind.allCases, id: \.rawValue) { k in
                    Text(k.label).tag(k)
                }
            }
            .pickerStyle(.segmented)

            if activeTool == .whiteoutReplace {
                HStack(spacing: 8) {
                    TextField("涂改覆盖后填入的新文字（留空仅涂白擦除）", text: $replacementText)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption)
                    Stepper("字号 \(Int(replacementFontPt))", value: $replacementFontPt, in: 8...32, step: 1)
                        .font(.caption2)
                        .fixedSize()
                }
                Text("在页面文字上拖动框选，即可用白色涂改层遮盖旧字并写入新文字。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            } else if activeTool == .officialSeal {
                HStack(spacing: 6) {
                    Picker("印章形状", selection: $sealConfig.shape) {
                        ForEach(OfficialSealShape.allCases, id: \.rawValue) { s in
                            Text(s.label).tag(s)
                        }
                    }
                    .pickerStyle(.segmented)
                    .frame(width: 156)

                    Toggle("五角星", isOn: $sealConfig.includeStar)
                        .font(.caption2)
                }
                HStack(spacing: 6) {
                    TextField("印章抬头单位名称", text: $sealConfig.topArcText)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption2)
                    TextField("副标题/用途", text: $sealConfig.bottomSubText)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption2)
                        .frame(width: 96)
                }
                Text("轻点页面任意位置即可盖下高清矢量电子红章。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            } else {
                Text(activeTool == .highlight ? "在目标段落上横向拖动即可添加半透明荧光高亮标记。" : "在目标文字上横向拖动即可添加醒目下划线。")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            }

            HStack(spacing: 8) {
                Button("撤销批注") {
                    guard selectedIdx < descriptors.count, !descriptors[selectedIdx].markups.isEmpty else { return }
                    descriptors[selectedIdx].markups.removeLast()
                }
                .disabled(currentDesc?.markups.isEmpty ?? true)
                .buttonStyle(.bordered)
                .controlSize(.mini)

                Button("清空本页批注") {
                    guard selectedIdx < descriptors.count else { return }
                    descriptors[selectedIdx].markups.removeAll()
                }
                .disabled(currentDesc?.markups.isEmpty ?? true)
                .buttonStyle(.bordered)
                .controlSize(.mini)

                Spacer()

                Button("前移页") { movePage(delta: -1) }
                    .disabled(selectedIdx <= 0)
                    .buttonStyle(.bordered)
                    .controlSize(.mini)

                Button("后移页") { movePage(delta: 1) }
                    .disabled(selectedIdx >= descriptors.count - 1)
                    .buttonStyle(.bordered)
                    .controlSize(.mini)

                Button("旋转90°") {
                    guard selectedIdx < descriptors.count else { return }
                    descriptors[selectedIdx].extraRotationDeg = (descriptors[selectedIdx].extraRotationDeg + 90) % 360
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)

                Button("删页", role: .destructive) {
                    deleteCurrentPage()
                }
                .disabled(descriptors.count <= 1)
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }
        }
        .padding(10)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .padding(.horizontal, 10)
    }

    private var thumbnailReorderBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(Array(descriptors.enumerated()), id: \.element.id) { idx, desc in
                    let isSel = idx == selectedIdx
                    Button {
                        selectedIdx = idx
                    } label: {
                        VStack(spacing: 2) {
                            if desc.sourcePageIndex < rawPageThumbs.count {
                                Image(uiImage: rawPageThumbs[desc.sourcePageIndex])
                                    .resizable()
                                    .scaledToFill()
                                    .rotationEffect(.degrees(Double(desc.extraRotationDeg)))
                                    .frame(width: 46, height: 60)
                                    .clipped()
                                    .clipShape(RoundedRectangle(cornerRadius: 6))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 6)
                                            .stroke(isSel ? StudioTheme.brandText : StudioTheme.border, lineWidth: isSel ? 2 : 1)
                                    )
                            }
                            Text("P\(idx + 1)\(desc.markups.isEmpty ? "" : "·\(desc.markups.count)")")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(isSel ? StudioTheme.brandText : StudioTheme.textMuted)
                        }
                    }
                }
            }
            .padding(.horizontal, 10)
        }
        .frame(height: 76)
    }

    private func loadPages() {
        let url = sourceURL
        Task {
            let thumbs = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.renderPdfPages(url: url, maxPages: 60, maxEdge: 1400)
            }.value
            rawPageThumbs = thumbs
            descriptors = thumbs.indices.map { idx in
                PdfEditablePageDescriptor(sourcePageIndex: idx, extraRotationDeg: 0, markups: [])
            }
            selectedIdx = 0
            loading = false
        }
    }

    private func movePage(delta: Int) {
        let dst = selectedIdx + delta
        guard selectedIdx >= 0, selectedIdx < descriptors.count, dst >= 0, dst < descriptors.count else { return }
        descriptors.swapAt(selectedIdx, dst)
        selectedIdx = dst
    }

    private func deleteCurrentPage() {
        guard descriptors.count > 1, selectedIdx >= 0, selectedIdx < descriptors.count else { return }
        descriptors.remove(at: selectedIdx)
        if selectedIdx >= descriptors.count {
            selectedIdx = max(0, descriptors.count - 1)
        }
    }

    private func commitGestureMarkup(start: CGPoint, end: CGPoint, fitRect: CGRect) {
        guard selectedIdx >= 0, selectedIdx < descriptors.count, fitRect.width > 10, fitRect.height > 10 else { return }
        let dist = hypot(end.x - start.x, end.y - start.y)

        if activeTool == .officialSeal {
            let tapPt = dist < 12 ? end : CGPoint(x: (start.x + end.x) * 0.5, y: (start.y + end.y) * 0.5)
            guard fitRect.contains(tapPt) else { return }
            let sealW: Double = dist >= 24
                ? max(0.12, min(0.45, Double(abs(end.x - start.x) / fitRect.width)))
                : (sealConfig.shape == .circular ? 0.22 : 0.26)
            let aspect = Double(fitRect.width / max(1, fitRect.height))
            let sealH: Double = sealConfig.shape == .circular ? (sealW * aspect) : (sealW * 0.68 * aspect)
            let nx = Double((tapPt.x - fitRect.minX) / fitRect.width) - sealW * 0.5
            let ny = Double((tapPt.y - fitRect.minY) / fitRect.height) - sealH * 0.5
            let item = PdfVisualMarkupItem(
                kind: .officialSeal,
                normX: max(0.01, min(0.98 - sealW, nx)),
                normY: max(0.01, min(0.98 - sealH, ny)),
                normW: sealW,
                normH: sealH,
                colorHex: sealConfig.colorHex,
                sealConfig: sealConfig
            )
            descriptors[selectedIdx].markups.append(item)
            return
        }

        let minX = max(fitRect.minX, min(start.x, end.x))
        let maxX = min(fitRect.maxX, max(start.x, end.x))
        let minY = max(fitRect.minY, min(start.y, end.y))
        let maxY = min(fitRect.maxY, max(start.y, end.y))
        guard maxX - minX >= 8 else { return }

        let nx = Double((minX - fitRect.minX) / fitRect.width)
        let nw = Double((maxX - minX) / fitRect.width)
        let rawH = Double(max(12.0, maxY - minY) / fitRect.height)
        let ny = Double((minY - fitRect.minY) / fitRect.height)

        let colorHex: String
        switch activeTool {
        case .whiteoutReplace: colorHex = "#0F172A"
        case .highlight: colorHex = highlightHex
        case .underline: colorHex = underlineHex
        case .officialSeal: colorHex = sealConfig.colorHex
        }

        let item = PdfVisualMarkupItem(
            kind: activeTool,
            normX: nx,
            normY: ny,
            normW: nw,
            normH: rawH,
            replacementText: replacementText,
            fontSizePt: replacementFontPt,
            colorHex: colorHex
        )
        descriptors[selectedIdx].markups.append(item)
    }

    private func calcAspectFitRect(content: CGSize, container: CGSize) -> CGRect {
        let cw = max(1, content.width)
        let ch = max(1, content.height)
        let scale = min(container.width / cw, container.height / ch)
        let dw = cw * scale
        let dh = ch * scale
        return CGRect(
            x: (container.width - dw) * 0.5,
            y: (container.height - dh) * 0.5,
            width: dw,
            height: dh
        )
    }

    private func saveEditedPdf() {
        saving = true
        let url = sourceURL
        let snap = descriptors
        let stem = documentStem
        Task {
            let res = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.exportVisuallyEditedPdf(sourceURL: url, pageDescriptors: snap)
            }.value
            saving = false
            switch res {
            case .success(let data):
                let df = DateFormatter()
                df.dateFormat = "HHmmss"
                let fname = "\(stem)_精编_\(df.string(from: Date())).pdf"
                let rec = DocScannerNativeEngine.saveExportedFile(
                    studio: studio,
                    data: data,
                    fileName: fname,
                    format: "pdf",
                    sourceTag: "PDF 页面精编"
                )
                onNotify("精编 PDF 已导出：\(fname)（共 \(snap.count) 页）")
                onSaved(rec, URL(fileURLWithPath: rec.filePath))
                dismiss()
            case .failure(let err):
                onNotify("导出失败：\(err.localizedDescription)")
            }
        }
    }
}

// MARK: - 3. Tab 4: Four Vertical Pro Tools Studio (发票报销 / 合同比对 / 拍照计数 / 名片通讯录)

struct DocVerticalProToolsTabView: View {
    private enum ProToolKind: Int, CaseIterable {
        case invoiceBatch = 0
        case contractDiff = 1
        case objectCounter = 2
        case businessCard = 3

        var label: String {
            switch self {
            case .invoiceBatch: return "发票报销"
            case .contractDiff: return "合同比对"
            case .objectCounter: return "拍照计数"
            case .businessCard: return "名片导出"
            }
        }
    }

    @Binding var convertedFiles: [ConvertedFileRecord]
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void

    @State private var selectedTool: ProToolKind = .invoiceBatch

    var body: some View {
        VStack(spacing: 0) {
            Picker("专项工具", selection: $selectedTool) {
                ForEach(ProToolKind.allCases, id: \.rawValue) { kind in
                    Text(kind.label).tag(kind)
                }
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(StudioTheme.card)

            Group {
                switch selectedTool {
                case .invoiceBatch:
                    InvoiceBatchProToolView(
                        convertedFiles: $convertedFiles,
                        onNotify: onNotify,
                        onShareURL: onShareURL
                    )
                case .contractDiff:
                    ContractDiffProToolView(
                        convertedFiles: $convertedFiles,
                        onNotify: onNotify,
                        onShareURL: onShareURL
                    )
                case .objectCounter:
                    PhotoObjectCounterProToolView(
                        onNotify: onNotify,
                        onShareURL: onShareURL
                    )
                case .businessCard:
                    BusinessCardVCardProToolView(
                        convertedFiles: $convertedFiles,
                        onNotify: onNotify,
                        onShareURL: onShareURL
                    )
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

// MARK: 3A. Electronic Invoice Batch Parser & Tax Verifier -> 财务报销汇总表 .xlsx

private struct InvoiceBatchProToolView: View {
    @EnvironmentObject private var studio: StudioStore

    @Binding var convertedFiles: [ConvertedFileRecord]
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void

    @State private var records: [ElectronicInvoiceRecord] = []
    @State private var applicant: String = ""
    @State private var department: String = ""
    @State private var busy: String = ""
    @State private var showPdfImporter: Bool = false
    @State private var showPhotoPicker: Bool = false
    @State private var photoItems: [PhotosPickerItem] = []

    private var summary: InvoiceBatchSummary {
        InvoiceBatchAnalyzer.analyzeBatch(records)
    }

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 10) {
                    Text("电子发票批量解析与税额自动验算")
                        .font(.subheadline.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                    Text("批量导入电子发票 PDF 或照片，自动核验「不含税金额 + 税额 = 价税合计」并拦截重复票号，一键生成标准财务报销汇总表 (.xlsx)。")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)

                    HStack(spacing: 8) {
                        Button {
                            showPdfImporter = true
                        } label: {
                            Label("批量导入发票 PDF", systemImage: "doc.badge.plus")
                                .font(.caption.bold())
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.borderedProminent)

                        Button {
                            showPhotoPicker = true
                        } label: {
                            Label("相册导入发票图", systemImage: "photo.stack")
                                .font(.caption.bold())
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.bordered)
                    }

                    HStack(spacing: 8) {
                        TextField("报销人姓名（选填）", text: $applicant)
                            .textFieldStyle(.roundedBorder)
                            .font(.caption)
                        TextField("所属部门（选填）", text: $department)
                            .textFieldStyle(.roundedBorder)
                            .font(.caption)
                    }
                }
                .padding(12)
                .background(StudioTheme.card)
                .clipShape(RoundedRectangle(cornerRadius: 14))

                if !busy.isEmpty {
                    HStack(spacing: 8) {
                        ProgressView().tint(StudioTheme.brandText)
                        Text(busy).font(.caption).foregroundStyle(StudioTheme.brandText)
                        Spacer()
                    }
                    .padding(10)
                    .background(StudioTheme.brandPrimary.opacity(0.14))
                    .clipShape(RoundedRectangle(cornerRadius: 10))
                }

                if !summary.records.isEmpty {
                    summaryCard
                    ForEach(summary.records) { rec in
                        invoiceItemCard(rec)
                    }
                }
            }
            .padding(12)
        }
        .fileImporter(
            isPresented: $showPdfImporter,
            allowedContentTypes: [.pdf, .image],
            allowsMultipleSelection: true
        ) { res in
            if case .success(let urls) = res, !urls.isEmpty {
                importInvoiceURLs(urls)
            }
        }
        .photosPicker(isPresented: $showPhotoPicker, selection: $photoItems, maxSelectionCount: 20, matching: .images)
        .onChange(of: photoItems) { items in
            guard !items.isEmpty else { return }
            let snap = items
            photoItems = []
            importInvoicePhotos(snap)
        }
    }

    private var summaryCard: some View {
        let s = summary
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("报销汇总（共 \(s.records.count) 张）")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.brandText)
                Spacer()
                Button("清空列表", role: .destructive) { records = [] }
                    .font(.caption2)
            }

            HStack(spacing: 12) {
                metricBox(title: "不含税合计", value: String(format: "¥%.2f", s.totalNetAmount))
                metricBox(title: "税额合计", value: String(format: "¥%.2f", s.totalTaxAmount))
                metricBox(title: "报销总额", value: String(format: "¥%.2f", s.grandTotalAmount))
            }

            if s.duplicateCount > 0 || s.taxMismatchCount > 0 {
                HStack(spacing: 8) {
                    if s.duplicateCount > 0 {
                        Text("发现 \(s.duplicateCount) 张重复票号（汇总已自动剔除重复金额）")
                            .font(.caption2.bold())
                            .foregroundStyle(StudioTheme.danger)
                    }
                    if s.taxMismatchCount > 0 {
                        Text("\(s.taxMismatchCount) 张价税验算需复核")
                            .font(.caption2.bold())
                            .foregroundStyle(StudioTheme.proText)
                    }
                }
            }

            Button {
                exportReimbursementSheet()
            } label: {
                Label("导出财务报销汇总表 (.xlsx)", systemImage: "tablecells.badge.ellipsis")
                    .font(.callout.bold())
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func metricBox(title: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title)
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)
            Text(value)
                .font(.caption.bold().monospacedDigit())
                .foregroundStyle(StudioTheme.textPrimary)
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(StudioTheme.elevated)
        .clipShape(RoundedRectangle(cornerRadius: 8))
    }

    private func invoiceItemCard(_ rec: ElectronicInvoiceRecord) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(rec.invoiceNumber.isEmpty ? rec.sourceFileName : "票号 \(rec.invoiceNumber)")
                    .font(.caption.bold())
                    .foregroundStyle(StudioTheme.textPrimary)
                    .lineLimit(1)
                Spacer()
                Text(rec.statusNote)
                    .font(.system(size: 10, weight: .bold))
                    .foregroundStyle(rec.isDuplicate ? StudioTheme.danger : (rec.taxMathValid ? StudioTheme.success : StudioTheme.proText))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background((rec.isDuplicate ? StudioTheme.danger : (rec.taxMathValid ? StudioTheme.success : StudioTheme.proText)).opacity(0.16))
                    .clipShape(Capsule())

                Button(role: .destructive) {
                    records.removeAll { $0.id == rec.id }
                } label: {
                    Image(systemName: "trash")
                        .font(.caption2)
                }
            }

            Text("销方：\(rec.sellerName.isEmpty ? "未识别" : rec.sellerName) · 日期：\(rec.issueDate.isEmpty ? "-" : rec.issueDate)")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)
                .lineLimit(1)

            Text(String(format: "金额 ¥%.2f  +  税额 ¥%.2f  =  价税合计 ¥%.2f", rec.netAmount, rec.taxAmount, rec.totalAmount))
                .font(.caption.monospacedDigit())
                .foregroundStyle(StudioTheme.brandText)
        }
        .padding(10)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private func importInvoiceURLs(_ urls: [URL]) {
        busy = "正在离线解析 \(urls.count) 份电子发票…"
        Task {
            let batch = await DocScannerNativeEngine.parseBatchInvoices(urls: urls, images: [])
            busy = ""
            records = InvoiceBatchAnalyzer.analyzeBatch(records + batch.records).records
            onNotify("已解析 \(batch.records.count) 张发票，当前共 \(records.count) 张")
        }
    }

    private func importInvoicePhotos(_ items: [PhotosPickerItem]) {
        busy = "正在读取并识别发票图像…"
        Task {
            var imgs: [UIImage] = []
            for it in items {
                if let d = try? await it.loadTransferable(type: Data.self), let img = UIImage(data: d) {
                    imgs.append(img)
                }
            }
            let batch = await DocScannerNativeEngine.parseBatchInvoices(urls: [], images: imgs)
            busy = ""
            records = InvoiceBatchAnalyzer.analyzeBatch(records + batch.records).records
            onNotify("已识别 \(batch.records.count) 张发票图片")
        }
    }

    private func exportReimbursementSheet() {
        let data = InvoiceBatchAnalyzer.buildReimbursementXlsx(
            records: records,
            reportTitle: "电子发票财务报销汇总表",
            applicant: applicant,
            department: department
        )
        let df = DateFormatter(); df.dateFormat = "yyyyMMdd_HHmmss"
        let fname = "财务报销汇总表_\(df.string(from: Date())).xlsx"
        let rec = DocScannerNativeEngine.saveExportedFile(
            studio: studio,
            data: data,
            fileName: fname,
            format: "xlsx",
            sourceTag: "发票报销汇总"
        )
        convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
        onNotify("已导出财务报销汇总表：\(fname)")
        onShareURL(URL(fileURLWithPath: rec.filePath))
    }
}

// MARK: 3B. Contract Anti-Tamper Character Diff View

private struct ContractDiffProToolView: View {
    @EnvironmentObject private var studio: StudioStore

    @Binding var convertedFiles: [ConvertedFileRecord]
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void

    @State private var titleA: String = "原版合同"
    @State private var titleB: String = "签署版合同"
    @State private var textA: String = ""
    @State private var textB: String = ""
    @State private var report: ContractDiffReport? = nil
    @State private var busy: String = ""
    @State private var pickingSideB: Bool = false
    @State private var showFileImporter: Bool = false
    @State private var showPhotoPicker: Bool = false
    @State private var photoItem: PhotosPickerItem? = nil

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 10) {
                    Text("合同防篡改逐字核验比对")
                        .font(.subheadline.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                    Text("导入两份合同图片、扫描件、PDF 或 Word，离线逐字比对金额、日期与责任条款差异，导出红绿黄高亮核验报告。")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)

                    HStack(spacing: 8) {
                        sideInputBox(label: "基准原版 A", title: titleA, charCount: textA.count, isSideB: false)
                        sideInputBox(label: "待核验版 B", title: titleB, charCount: textB.count, isSideB: true)
                    }

                    DisclosureGroup("展开查看 / 手动编辑比对文本") {
                        VStack(spacing: 8) {
                            TextEditor(text: $textA)
                                .font(.caption)
                                .frame(height: 86)
                                .scrollContentBackground(.hidden)
                                .padding(6)
                                .background(StudioTheme.stage)
                                .clipShape(RoundedRectangle(cornerRadius: 8))
                            TextEditor(text: $textB)
                                .font(.caption)
                                .frame(height: 86)
                                .scrollContentBackground(.hidden)
                                .padding(6)
                                .background(StudioTheme.stage)
                                .clipShape(RoundedRectangle(cornerRadius: 8))
                        }
                        .padding(.top, 6)
                    }
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)

                    Button {
                        runDiff()
                    } label: {
                        Label("立即执行逐字防篡改比对", systemImage: "doc.text.magnifyingglass")
                            .font(.callout.bold())
                            .frame(maxWidth: .infinity)
                    }
                    .disabled(textA.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && textB.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .buttonStyle(.borderedProminent)
                }
                .padding(12)
                .background(StudioTheme.card)
                .clipShape(RoundedRectangle(cornerRadius: 14))

                if !busy.isEmpty {
                    HStack(spacing: 8) {
                        ProgressView().tint(StudioTheme.brandText)
                        Text(busy).font(.caption).foregroundStyle(StudioTheme.brandText)
                        Spacer()
                    }
                    .padding(10)
                    .background(StudioTheme.brandPrimary.opacity(0.14))
                    .clipShape(RoundedRectangle(cornerRadius: 10))
                }

                if let rep = report {
                    diffResultSection(rep)
                }
            }
            .padding(12)
        }
        .fileImporter(
            isPresented: $showFileImporter,
            allowedContentTypes: [.pdf, .image, .data, .item],
            allowsMultipleSelection: false
        ) { res in
            if case .success(let urls) = res, let u = urls.first {
                loadContractDoc(url: u, forSideB: pickingSideB)
            }
        }
        .photosPicker(isPresented: $showPhotoPicker, selection: $photoItem, matching: .images)
        .onChange(of: photoItem) { item in
            guard let item else { return }
            photoItem = nil
            let sideB = pickingSideB
            loadContractPhoto(item: item, forSideB: sideB)
        }
    }

    private func sideInputBox(label: String, title: String, charCount: Int, isSideB: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(label)
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)
            Text("\(title)（\(charCount) 字）")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)
                .lineLimit(1)
            HStack(spacing: 4) {
                Button("选PDF/文档") {
                    pickingSideB = isSideB
                    showFileImporter = true
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)

                Button("选图片") {
                    pickingSideB = isSideB
                    showPhotoPicker = true
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(StudioTheme.elevated)
        .clipShape(RoundedRectangle(cornerRadius: 10))
    }

    private func diffResultSection(_ rep: ContractDiffReport) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(String(format: "一致性 %.1f%%", rep.similarityPct))
                    .font(.subheadline.bold())
                    .foregroundStyle(rep.similarityPct >= 99.9 ? StudioTheme.success : StudioTheme.proText)
                Spacer()
                Text("改 \(rep.modifiedCount) 处 · 增 \(rep.addedCharCount) 字 · 删 \(rep.removedCharCount) 字")
                    .font(.caption2)
                    .foregroundStyle(StudioTheme.textMuted)
            }

            if !rep.riskAlerts.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("重点风险条款警示（\(rep.riskAlerts.count) 项）")
                        .font(.caption.bold())
                        .foregroundStyle(StudioTheme.proText)
                    ForEach(Array(rep.riskAlerts.enumerated()), id: \.offset) { _, alert in
                        Text("• \(alert)")
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.proText)
                    }
                }
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(StudioTheme.proBg)
                .clipShape(RoundedRectangle(cornerRadius: 8))
            }

            buildStyledDiffText(rep)
                .font(.caption)
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(StudioTheme.stage)
                .clipShape(RoundedRectangle(cornerRadius: 10))

            HStack(spacing: 8) {
                Button("导出 HTML") { exportDiffReport(rep, ext: "html") }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .frame(maxWidth: .infinity)

                Button("导出 PDF") { exportDiffReport(rep, ext: "pdf") }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                    .frame(maxWidth: .infinity)

                Button("导出 Word") { exportDiffReport(rep, ext: "docx") }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .frame(maxWidth: .infinity)
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func buildStyledDiffText(_ rep: ContractDiffReport) -> Text {
        var acc = Text("")
        for seg in rep.segments.prefix(450) {
            switch seg.kind {
            case .unchanged:
                acc = acc + Text(seg.newText).foregroundColor(StudioTheme.textPrimary)
            case .removed:
                acc = acc + Text(seg.oldText).strikethrough(true, color: .red).foregroundColor(StudioTheme.danger)
            case .added:
                acc = acc + Text(seg.newText).underline(true, color: .green).foregroundColor(StudioTheme.success)
            case .modified:
                acc = acc + Text("[\(seg.oldText)→\(seg.newText)]").bold().foregroundColor(StudioTheme.proText)
            }
        }
        return acc
    }

    private func loadContractDoc(url: URL, forSideB: Bool) {
        busy = "正在提取合同文字…"
        Task {
            let res = await DocScannerNativeEngine.extractTextAndLinesFromDocument(url: url)
            busy = ""
            switch res {
            case .success(let pair):
                if forSideB {
                    titleB = url.lastPathComponent
                    textB = pair.text
                } else {
                    titleA = url.lastPathComponent
                    textA = pair.text
                }
                if !textA.isEmpty && !textB.isEmpty { runDiff() }
            case .failure(let err):
                onNotify("读取失败：\(err.localizedDescription)")
            }
        }
    }

    private func loadContractPhoto(item: PhotosPickerItem, forSideB: Bool) {
        busy = "正在离线识别合同照片文字…"
        Task {
            guard let d = try? await item.loadTransferable(type: Data.self),
                  let img = UIImage(data: d) else {
                busy = ""
                onNotify("读取合同照片失败")
                return
            }
            let res = await DocScannerNativeEngine.recognizeStructuredOcr(image: img)
            busy = ""
            if case .success(let ocr) = res {
                if forSideB {
                    titleB = "合同照片 B"
                    textB = ocr.formattedText
                } else {
                    titleA = "合同照片 A"
                    textA = ocr.formattedText
                }
                if !textA.isEmpty && !textB.isEmpty { runDiff() }
            }
        }
    }

    private func runDiff() {
        let a = textA
        let b = textB
        busy = "正在逐字核验差异与敏感条款…"
        Task {
            let rep = await Task.detached(priority: .userInitiated) {
                ContractAntiTamperDiffEngine.compareContracts(originalText: a, revisedText: b)
            }.value
            busy = ""
            report = rep
        }
    }

    private func exportDiffReport(_ rep: ContractDiffReport, ext: String) {
        let df = DateFormatter(); df.dateFormat = "yyyyMMdd_HHmmss"
        let fname = "合同比对报告_\(df.string(from: Date())).\(ext)"
        let data: Data
        if ext == "html" {
            data = ContractAntiTamperDiffEngine.renderHtmlReport(rep, titleA: titleA, titleB: titleB)
        } else if ext == "docx" {
            data = ContractAntiTamperDiffEngine.buildDocxReport(rep, titleA: titleA, titleB: titleB)
        } else {
            data = DocScannerNativeEngine.renderContractDiffPdfReport(rep, titleA: titleA, titleB: titleB)
        }
        let rec = DocScannerNativeEngine.saveExportedFile(
            studio: studio,
            data: data,
            fileName: fname,
            format: ext,
            sourceTag: "合同防篡改比对"
        )
        convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
        onNotify("合同比对报告已导出：\(fname)")
        onShareURL(URL(fileURLWithPath: rec.filePath))
    }
}

// MARK: 3C. Photo Object Counter (钢管 / 原木 / 药片 / 零件)

private struct PhotoObjectCounterProToolView: View {
    @EnvironmentObject private var studio: StudioStore

    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void

    @State private var preset: ObjectCountPreset = .steelPipes
    @State private var sensitivity: Double = 0.52
    @State private var sourceImage: UIImage? = nil
    @State private var markers: [DetectedCountMarker] = []
    @State private var showPicker: Bool = false
    @State private var pickerItem: PhotosPickerItem? = nil

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("拍照实物自动计数与人工点选复核")
                                .font(.subheadline.bold())
                                .foregroundStyle(StudioTheme.textPrimary)
                            Text("自动检测钢管、原木、药片、工业零件，轻点画面即可补标或剔除误检")
                                .font(.caption2)
                                .foregroundStyle(StudioTheme.textMuted)
                        }
                        Spacer()
                        Text("\(markers.count) 个")
                            .font(.title3.bold().monospacedDigit())
                            .foregroundStyle(StudioTheme.success)
                    }

                    Picker("目标类别", selection: $preset) {
                        ForEach(ObjectCountPreset.allCases, id: \.rawValue) { p in
                            Text(p.label).tag(p)
                        }
                    }
                    .pickerStyle(.segmented)
                    .onChange(of: preset) { _ in rerunDetection() }

                    HStack {
                        Text("检测灵敏度：\(Int((sensitivity * 100).rounded()))%")
                            .font(.caption2)
                            .foregroundStyle(StudioTheme.textMuted)
                        Slider(value: $sensitivity, in: 0.15...0.90, step: 0.05) { editing in
                            if !editing { rerunDetection() }
                        }
                    }

                    HStack(spacing: 8) {
                        Button {
                            showPicker = true
                        } label: {
                            Label("选择计数照片", systemImage: "camera.metering.spot")
                                .font(.caption.bold())
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.borderedProminent)

                        if sourceImage != nil {
                            Button("重新自动识别") { rerunDetection() }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                            Button("清零标记") { markers = [] }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                        }
                    }
                }
                .padding(12)
                .background(StudioTheme.card)
                .clipShape(RoundedRectangle(cornerRadius: 14))

                if let img = sourceImage {
                    interactiveCountStage(img: img)
                }
            }
            .padding(12)
        }
        .photosPicker(isPresented: $showPicker, selection: $pickerItem, matching: .images)
        .onChange(of: pickerItem) { item in
            guard let item else { return }
            pickerItem = nil
            Task {
                if let d = try? await item.loadTransferable(type: Data.self), let raw = UIImage(data: d) {
                    sourceImage = StudioImageEngine.normalizeOrientation(raw, maxDimension: 1800)
                    rerunDetection()
                }
            }
        }
    }

    private func interactiveCountStage(img: UIImage) -> some View {
        VStack(spacing: 10) {
            GeometryReader { geo in
                let fit = fitRect(imgSize: img.size, boxSize: geo.size)
                ZStack(alignment: .topLeading) {
                    StudioTheme.stage

                    Image(uiImage: img)
                        .resizable()
                        .frame(width: fit.width, height: fit.height)
                        .position(x: fit.midX, y: fit.midY)

                    ForEach(markers) { m in
                        let cx = fit.minX + CGFloat(m.normX) * fit.width
                        let cy = fit.minY + CGFloat(m.normY) * fit.height
                        Text("\(m.index)")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(.white)
                            .frame(width: 20, height: 20)
                            .background(m.isManual ? Color.orange : StudioTheme.brandPrimary)
                            .overlay(Circle().stroke(Color.white, lineWidth: 1.5))
                            .clipShape(Circle())
                            .position(x: cx, y: cy)
                    }
                }
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onEnded { val in
                            guard hypot(val.location.x - val.startLocation.x, val.location.y - val.startLocation.y) < 10,
                                  fit.contains(val.location) else { return }
                            let nx = Double((val.location.x - fit.minX) / max(1, fit.width))
                            let ny = Double((val.location.y - fit.minY) / max(1, fit.height))
                            let res = PhotoObjectCounterEngine.toggleOrAddMarker(
                                markers: markers,
                                tapNormX: nx,
                                tapNormY: ny
                            )
                            markers = res.markers
                        }
                )
            }
            .frame(height: 320)
            .clipShape(RoundedRectangle(cornerRadius: 12))

            Text("提示：轻点未标物体可新增橙色编号，轻点已有圆标可移除误检并自动重排 1~\(markers.count)。")
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)

            HStack(spacing: 8) {
                Button {
                    let proof = DocScannerNativeEngine.renderObjectCountProofImage(base: img, markers: markers, preset: preset)
                    Task {
                        let res = await StudioImageEngine.saveImageToPhotos(proof)
                        onNotify((try? res.get()) != nil ? "已保存带编号计数核验图至相册（共 \(markers.count) 个）" : "保存相册失败")
                    }
                } label: {
                    Label("保存核验图到相册", systemImage: "photo.badge.checkmark")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)

                Button {
                    let proof = DocScannerNativeEngine.renderObjectCountProofImage(base: img, markers: markers, preset: preset)
                    if let u = studio.writeImageFile(proof, prefix: "count_proof") {
                        onShareURL(u)
                    }
                } label: {
                    Label("分享核验单", systemImage: "square.and.arrow.up")
                        .font(.caption.bold())
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func fitRect(imgSize: CGSize, boxSize: CGSize) -> CGRect {
        let iw = max(1, imgSize.width); let ih = max(1, imgSize.height)
        let sc = min(boxSize.width / iw, boxSize.height / ih)
        let dw = iw * sc; let dh = ih * sc
        return CGRect(x: (boxSize.width - dw) * 0.5, y: (boxSize.height - dh) * 0.5, width: dw, height: dh)
    }

    private func rerunDetection() {
        guard let img = sourceImage else { return }
        let p = preset
        let sens = sensitivity
        Task {
            let detected = await Task.detached(priority: .userInitiated) {
                DocScannerNativeEngine.detectPhotoObjects(image: img, preset: p, sensitivity: sens)
            }.value
            markers = detected
        }
    }
}

// MARK: 3D. Business Card Field Extractor -> RFC 2426 .vcf vCard 3.0 & Contacts Share

private struct BusinessCardVCardProToolView: View {
    @EnvironmentObject private var studio: StudioStore

    @Binding var convertedFiles: [ConvertedFileRecord]
    let onNotify: (String) -> Void
    let onShareURL: (URL) -> Void

    @State private var cardImage: UIImage? = nil
    @State private var contact = BusinessCardContact()
    @State private var mobileText: String = ""
    @State private var workPhoneText: String = ""
    @State private var emailText: String = ""
    @State private var busy: String = ""
    @State private var showPicker: Bool = false
    @State private var pickerItem: PhotosPickerItem? = nil

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 10) {
                    Text("名片智能识别与通讯录名片卡 (.vcf)")
                        .font(.subheadline.bold())
                        .foregroundStyle(StudioTheme.textPrimary)
                    Text("拍摄或导入纸质名片，离线提取姓名、职务、公司、手机、邮箱与地址，一键生成标准电子名片并导入系统通讯录。")
                        .font(.caption2)
                        .foregroundStyle(StudioTheme.textMuted)

                    Button {
                        showPicker = true
                    } label: {
                        Label("导入名片照片自动识别", systemImage: "person.crop.rectangle")
                            .font(.caption.bold())
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)

                    if let img = cardImage {
                        Image(uiImage: img)
                            .resizable()
                            .scaledToFit()
                            .frame(maxHeight: 150)
                            .frame(maxWidth: .infinity)
                            .clipShape(RoundedRectangle(cornerRadius: 10))
                    }
                }
                .padding(12)
                .background(StudioTheme.card)
                .clipShape(RoundedRectangle(cornerRadius: 14))

                if !busy.isEmpty {
                    HStack(spacing: 8) {
                        ProgressView().tint(StudioTheme.brandText)
                        Text(busy).font(.caption).foregroundStyle(StudioTheme.brandText)
                        Spacer()
                    }
                    .padding(10)
                    .background(StudioTheme.brandPrimary.opacity(0.14))
                    .clipShape(RoundedRectangle(cornerRadius: 10))
                }

                contactFormCard
            }
            .padding(12)
        }
        .photosPicker(isPresented: $showPicker, selection: $pickerItem, matching: .images)
        .onChange(of: pickerItem) { item in
            guard let item else { return }
            pickerItem = nil
            recognizeCard(item)
        }
    }

    private var contactFormCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("联系人结构化字段（可校对修改）")
                .font(.caption.bold())
                .foregroundStyle(StudioTheme.brandText)

            Group {
                labeledField("姓名", text: $contact.fullName)
                labeledField("职务 / 头衔", text: $contact.jobTitle)
                labeledField("公司 / 机构", text: $contact.company)
                labeledField("部门", text: $contact.department)
                labeledField("手机号码", text: $mobileText)
                labeledField("办公固话", text: $workPhoneText)
                labeledField("电子邮箱", text: $emailText)
                labeledField("公司网址", text: $contact.website)
                labeledField("办公地址", text: $contact.address)
            }

            Button {
                exportVCardAndShare()
            } label: {
                Label("生成电子名片 (.vcf) 导入通讯录 / 分享", systemImage: "person.crop.circle.badge.plus")
                    .font(.callout.bold())
                    .frame(maxWidth: .infinity)
            }
            .disabled(contact.fullName.trimmingCharacters(in: .whitespaces).isEmpty && mobileText.trimmingCharacters(in: .whitespaces).isEmpty)
            .buttonStyle(.borderedProminent)
            .padding(.top, 4)
        }
        .padding(12)
        .background(StudioTheme.card)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }

    private func labeledField(_ label: String, text: Binding<String>) -> some View {
        HStack(spacing: 8) {
            Text(label)
                .font(.caption2)
                .foregroundStyle(StudioTheme.textMuted)
                .frame(width: 68, alignment: .leading)
            TextField(label, text: text)
                .textFieldStyle(.roundedBorder)
                .font(.caption)
        }
    }

    private func recognizeCard(_ item: PhotosPickerItem) {
        busy = "正在离线识别名片字段…"
        Task {
            guard let d = try? await item.loadTransferable(type: Data.self),
                  let raw = UIImage(data: d) else {
                busy = ""
                onNotify("读取名片图片失败")
                return
            }
            let norm = StudioImageEngine.normalizeOrientation(raw, maxDimension: 1800)
            cardImage = norm
            let res = await DocScannerNativeEngine.recognizeStructuredOcr(image: norm)
            busy = ""
            switch res {
            case .success(let ocr):
                let parsed = BusinessCardExtractor.extractBusinessCard(from: ocr.rawText + "\n" + ocr.formattedText, lines: ocr.lines)
                contact = parsed
                mobileText = parsed.mobilePhones.joined(separator: ", ")
                workPhoneText = parsed.workPhones.joined(separator: ", ")
                emailText = parsed.emails.joined(separator: ", ")
                onNotify("名片识别完成：\(parsed.fullName.isEmpty ? "请核对姓名" : parsed.fullName)")
            case .failure(let err):
                onNotify("识别失败：\(err.localizedDescription)")
            }
        }
    }

    private func exportVCardAndShare() {
        var finalContact = contact
        finalContact.mobilePhones = mobileText.split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        finalContact.workPhones = workPhoneText.split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        finalContact.emails = emailText.split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }

        let vcfData = BusinessCardExtractor.buildVCard30(finalContact)
        let safeName = finalContact.fullName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "名片联系人" : finalContact.fullName
        let fname = "\(safeName).vcf"
        let rec = DocScannerNativeEngine.saveExportedFile(
            studio: studio,
            data: vcfData,
            fileName: fname,
            format: "vcf",
            sourceTag: "名片通讯录"
        )
        convertedFiles = DocScannerNativeEngine.loadConvertedFiles()
        onNotify("已生成标准电子名片 \(fname)，可在分享面板选择「通讯录」一键导入")
        onShareURL(URL(fileURLWithPath: rec.filePath))
    }
}
