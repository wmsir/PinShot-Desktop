import Foundation

// MARK: - 1. Math & Chemistry Formula Spatial 2D / Inline Recognizer -> LaTeX, MathML & Word OMML

public indirect enum FormulaNode: Equatable, Sendable {
    case empty
    case number(String)
    case variable(String)
    case textRun(String)
    case operatorSym(display: String, latex: String)
    case fraction(num: FormulaNode, den: FormulaNode)
    case superscript(base: FormulaNode, exp: FormulaNode)
    case subscriptNode(base: FormulaNode, sub: FormulaNode)
    case subSuperscript(base: FormulaNode, sub: FormulaNode, exp: FormulaNode)
    case radical(degree: FormulaNode?, radicand: FormulaNode)
    case bigOperator(symbol: String, latexCmd: String, lower: FormulaNode?, upper: FormulaNode?, operand: FormulaNode)
    case matrix(bracket: String, rows: [[FormulaNode]])
    case delimited(left: String, right: String, inner: FormulaNode)
    case sequence([FormulaNode])
}

public enum MathChemFormulaRecognizer {

    private static let greekToLatex: [Character: String] = [
        "α": "\\alpha", "β": "\\beta", "γ": "\\gamma", "δ": "\\delta",
        "ε": "\\epsilon", "ζ": "\\zeta", "η": "\\eta", "θ": "\\theta",
        "λ": "\\lambda", "μ": "\\mu", "π": "\\pi", "ρ": "\\rho",
        "σ": "\\sigma", "τ": "\\tau", "φ": "\\phi", "ω": "\\omega",
        "Δ": "\\Delta", "Σ": "\\Sigma", "Π": "\\Pi", "Ω": "\\Omega"
    ]

    private static let operatorToLatex: [Character: (disp: String, latex: String)] = [
        "+": ("+", "+"),
        "-": ("−", "-"),
        "−": ("−", "-"),
        "=": ("=", "="),
        "±": ("±", "\\pm"),
        "×": ("×", "\\times"),
        "÷": ("÷", "\\div"),
        "≤": ("≤", "\\le"),
        "≥": ("≥", "\\ge"),
        "≠": ("≠", "\\ne"),
        "≈": ("≈", "\\approx"),
        "∞": ("∞", "\\infty"),
        "→": ("→", "\\rightarrow"),
        "⇌": ("⇌", "\\rightleftharpoons"),
        "↑": ("↑", "\\uparrow"),
        "↓": ("↓", "\\downarrow")
    ]

    private static let unicodeSuperscripts: [Character: Character] = [
        "⁰": "0", "¹": "1", "²": "2", "³": "3", "⁴": "4",
        "⁵": "5", "⁶": "6", "⁷": "7", "⁸": "8", "⁹": "9",
        "⁺": "+", "⁻": "-"
    ]

    private static let unicodeSubscripts: [Character: Character] = [
        "₀": "0", "₁": "1", "₂": "2", "₃": "3", "₄": "4",
        "₅": "5", "₆": "6", "₇": "7", "₈": "8", "₉": "9"
    ]

    private static let chemicalElements: Set<String> = [
        "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne",
        "Na", "Mg", "Al", "Si", "P", "S", "Cl", "Ar", "K", "Ca",
        "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn",
        "Ga", "Ge", "As", "Se", "Br", "Kr", "Rb", "Sr", "Ag", "Cd",
        "Sn", "Sb", "I", "Xe", "Cs", "Ba", "Pt", "Au", "Hg", "Pb"
    ]

    public static func isChemicalEquation(_ raw: String) -> Bool {
        let s = normalizeUnicodeScripts(raw).trimmingCharacters(in: .whitespacesAndNewlines)
        guard s.count >= 4 else { return false }
        let hasArrowOrEq = s.contains("->") || s.contains("=>") || s.contains("<=>")
            || s.contains("→") || s.contains("⇌") || s.contains("=")
        guard hasArrowOrEq else { return false }
        // Reject pure math variables with x/y/z or integrals/fractions
        if s.contains("\\frac") || s.contains("\\int") || s.contains("∫") || s.contains("√") {
            return false
        }
        // Count recognized chemical element tokens followed by digits/parens/+
        var elementHits = 0
        let chars = Array(s)
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if c.isASCII && c.isUppercase {
                var sym = String(c)
                if i + 1 < chars.count && chars[i + 1].isASCII && chars[i + 1].isLowercase {
                    sym.append(chars[i + 1])
                    if chemicalElements.contains(sym) {
                        elementHits += 1
                        i += 2
                        continue
                    }
                    sym = String(c)
                }
                if chemicalElements.contains(sym) {
                    elementHits += 1
                }
            }
            i += 1
        }
        let hasGasOrPrecip = s.contains("↑") || s.contains("↓") || s.contains("(aq)") || s.contains("(g)") || s.contains("(s)")
        return elementHits >= 2 && (elementHits >= 3 || hasGasOrPrecip || s.contains("->") || s.contains("⇌") || s.contains("→"))
    }

    public static func looksLikeFormulaOrEquation(_ raw: String) -> Bool {
        let t = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard t.count >= 3, t.count <= 240 else { return false }
        if isChemicalEquation(t) { return true }
        let strongTokens = ["\\frac", "\\sqrt", "\\int", "\\sum", "\\begin{", "∫", "∑", "√", "±", "≤", "≥", "≠", "≈", "⇌", "^", "²", "³", "₁", "₂"]
        if strongTokens.contains(where: { t.contains($0) }) {
            return true
        }
        // Equation like f(x) = ... or a/b + c/d = ... with math operators and few CJK prose characters
        let hanCount = t.unicodeScalars.filter { (0x4E00...0x9FFF).contains($0.value) }.count
        if hanCount <= 2 && t.contains("=") {
            let hasOp = t.contains("+") || t.contains("-") || t.contains("/") || t.contains("*") || t.contains("×")
            let hasAlphaOrNum = t.contains(where: { $0.isLetter || $0.isNumber })
            if hasOp && hasAlphaOrNum { return true }
        }
        return false
    }

    public static func recognizeFormula(from raw: String, id: String = UUID().uuidString) -> RecognizedFormula {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let kind: RecognizedFormulaKind = isChemicalEquation(trimmed) ? .chemistry : .math
        let ast: FormulaNode = kind == .chemistry ? parseChemicalEquationAst(trimmed) : parseMathExpressionAst(trimmed)
        return RecognizedFormula(
            id: id,
            kind: kind,
            rawExpression: trimmed,
            latex: renderLatex(ast),
            mathML: renderMathML(ast, blockDisplay: true),
            omml: renderOmml(ast, wrapParagraph: true)
        )
    }

    /// Reconstructs spatial 2D fractions, superscripts/subscripts, matrices, and inline formulas from OCR boxes.
    public static func extractFormulasFromOcrBoxes(_ boxes: [OcrLineBox]) -> [RecognizedFormula] {
        let valid = boxes.filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        guard !valid.isEmpty else { return [] }

        var results: [RecognizedFormula] = []
        var consumed = Set<Int>()

        // Pass 1: Detect 2D bracketed matrices ([ ... ] or multi-row numeric/algebraic block inside brackets)
        for (i, leftBox) in valid.enumerated() where !consumed.contains(i) {
            let lt = leftBox.text.trimmingCharacters(in: .whitespaces)
            let leftH = leftBox.bottom - leftBox.top
            guard (lt == "[" || lt == "("), leftH >= 0.05 else { continue }
            if let rightIdx = valid.indices.first(where: { j in
                guard j != i, !consumed.contains(j) else { return false }
                let rt = valid[j].text.trimmingCharacters(in: .whitespaces)
                let expected = lt == "[" ? "]" : ")"
                let rightH = valid[j].bottom - valid[j].top
                return rt == expected
                    && valid[j].left > leftBox.right + 0.02
                    && abs(valid[j].top - leftBox.top) < leftH * 0.35
                    && abs(rightH - leftH) < leftH * 0.45
            }) {
                let rightBox = valid[rightIdx]
                let innerIndices = valid.indices.filter { k in
                    k != i && k != rightIdx && !consumed.contains(k)
                        && valid[k].left >= leftBox.left
                        && valid[k].right <= rightBox.right
                        && valid[k].top >= min(leftBox.top, rightBox.top) - 0.02
                        && valid[k].bottom <= max(leftBox.bottom, rightBox.bottom) + 0.02
                }
                if innerIndices.count >= 2 {
                    let innerBoxes = innerIndices.map { valid[$0] }
                    let rowGroups = groupBoxesByRow(innerBoxes)
                    if rowGroups.count >= 2 {
                        let astRows: [[FormulaNode]] = rowGroups.map { row in
                            row.map { parseMathExpressionAst($0.text) }
                        }
                        let bType = lt == "[" ? "bmatrix" : "pmatrix"
                        let node = FormulaNode.matrix(bracket: bType, rows: astRows)
                        let rawRepr = "[" + rowGroups.map { r in r.map(\.text).joined(separator: ", ") }.joined(separator: "; ") + "]"
                        results.append(RecognizedFormula(
                            id: "formula_mat_\(results.count + 1)",
                            kind: .math,
                            rawExpression: rawRepr,
                            latex: renderLatex(node),
                            mathML: renderMathML(node, blockDisplay: true),
                            omml: renderOmml(node, wrapParagraph: true)
                        ))
                        consumed.insert(i)
                        consumed.insert(rightIdx)
                        for idx in innerIndices { consumed.insert(idx) }
                    }
                }
            }
        }

        // Pass 2: Detect 2D vertical fractions (horizontal bar box between numerator & denominator boxes)
        for (i, barBox) in valid.enumerated() where !consumed.contains(i) {
            let bt = barBox.text.trimmingCharacters(in: .whitespaces)
            let isBar = !bt.isEmpty && bt.allSatisfy { "—─-―_".contains($0) } && (barBox.right - barBox.left) > 0.025
            guard isBar else { continue }
            let barMidY = (barBox.top + barBox.bottom) * 0.5
            let barW = max(0.02, barBox.right - barBox.left)

            let numIndices = valid.indices.filter { j in
                guard j != i, !consumed.contains(j) else { return false }
                let b = valid[j]
                let overlap = min(b.right, barBox.right + barW * 0.15) - max(b.left, barBox.left - barW * 0.15)
                let vGap = barMidY - b.bottom
                let bh = max(0.01, b.bottom - b.top)
                return overlap > 0 && b.bottom <= barMidY + bh * 0.25 && vGap >= -bh * 0.25 && vGap <= bh * 1.8
            }
            let denIndices = valid.indices.filter { j in
                guard j != i, !consumed.contains(j), !numIndices.contains(j) else { return false }
                let b = valid[j]
                let overlap = min(b.right, barBox.right + barW * 0.15) - max(b.left, barBox.left - barW * 0.15)
                let vGap = b.top - barMidY
                let bh = max(0.01, b.bottom - b.top)
                return overlap > 0 && b.top >= barMidY - bh * 0.25 && vGap >= -bh * 0.25 && vGap <= bh * 1.8
            }

            if !numIndices.isEmpty && !denIndices.isEmpty {
                let numBoxes = numIndices.map { valid[$0] }.sorted { $0.left < $1.left }
                let denBoxes = denIndices.map { valid[$0] }.sorted { $0.left < $1.left }
                let numNode = buildSpatialRowAst(numBoxes)
                let denNode = buildSpatialRowAst(denBoxes)

                // Check for left/right prefix/suffix boxes aligned with the fraction bar (e.g. "y =" on left)
                let barH = max(0.02, (denBoxes.map(\.bottom).max() ?? barBox.bottom) - (numBoxes.map(\.top).min() ?? barBox.top))
                let prefixIndices = valid.indices.filter { k in
                    guard k != i, !consumed.contains(k), !numIndices.contains(k), !denIndices.contains(k) else { return false }
                    let b = valid[k]
                    let cy = (b.top + b.bottom) * 0.5
                    return abs(cy - barMidY) <= barH * 0.35 && b.right <= barBox.left + 0.02 && (barBox.left - b.right) <= 0.18
                }
                let suffixIndices = valid.indices.filter { k in
                    guard k != i, !consumed.contains(k), !numIndices.contains(k), !denIndices.contains(k), !prefixIndices.contains(k) else { return false }
                    let b = valid[k]
                    let cy = (b.top + b.bottom) * 0.5
                    return abs(cy - barMidY) <= barH * 0.35 && b.left >= barBox.right - 0.02 && (b.left - barBox.right) <= 0.18
                }

                var seq: [FormulaNode] = []
                if !prefixIndices.isEmpty {
                    let pBoxes = prefixIndices.map { valid[$0] }.sorted { $0.left < $1.left }
                    seq.append(buildSpatialRowAst(pBoxes))
                }
                seq.append(.fraction(num: numNode, den: denNode))
                if !suffixIndices.isEmpty {
                    let sBoxes = suffixIndices.map { valid[$0] }.sorted { $0.left < $1.left }
                    seq.append(buildSpatialRowAst(sBoxes))
                }
                let fullAst: FormulaNode = seq.count == 1 ? seq[0] : .sequence(seq)
                let numText = numBoxes.map(\.text).joined(separator: " ")
                let denText = denBoxes.map(\.text).joined(separator: " ")
                let prefixText = prefixIndices.map { valid[$0] }.sorted { $0.left < $1.left }.map(\.text).joined(separator: " ")
                let suffixText = suffixIndices.map { valid[$0] }.sorted { $0.left < $1.left }.map(\.text).joined(separator: " ")
                let rawExpr = [prefixText, "(\(numText))/(\(denText))", suffixText]
                    .filter { !$0.isEmpty }
                    .joined(separator: " ")

                results.append(RecognizedFormula(
                    id: "formula_2d_\(results.count + 1)",
                    kind: .math,
                    rawExpression: rawExpr,
                    latex: renderLatex(fullAst),
                    mathML: renderMathML(fullAst, blockDisplay: true),
                    omml: renderOmml(fullAst, wrapParagraph: true)
                ))
                consumed.insert(i)
                for idx in numIndices { consumed.insert(idx) }
                for idx in denIndices { consumed.insert(idx) }
                for idx in prefixIndices { consumed.insert(idx) }
                for idx in suffixIndices { consumed.insert(idx) }
            }
        }

        // Pass 3: Group remaining boxes into visual lines, detect spatial 2D superscript/subscript or inline math/chem
        let remaining = valid.indices.filter { !consumed.contains($0) }.map { valid[$0] }
        let rows = groupBoxesByRowLoose(remaining)
        for row in rows {
            let hasSpatialScript = detectHasSpatialScript(in: row)
            let joined = row.map(\.text).joined(separator: " ").trimmingCharacters(in: .whitespacesAndNewlines)
            if hasSpatialScript {
                let ast = buildSpatialRowAst(row)
                results.append(RecognizedFormula(
                    id: "formula_sp_\(results.count + 1)",
                    kind: .math,
                    rawExpression: joined,
                    latex: renderLatex(ast),
                    mathML: renderMathML(ast, blockDisplay: true),
                    omml: renderOmml(ast, wrapParagraph: true)
                ))
            } else if looksLikeFormulaOrEquation(joined) {
                results.append(recognizeFormula(from: joined, id: "formula_ln_\(results.count + 1)"))
            }
        }

        return results
    }

    // MARK: Spatial Row Superscript / Subscript Reconstructor

    private static func groupBoxesByRow(_ boxes: [OcrLineBox]) -> [[OcrLineBox]] {
        let sorted = boxes.sorted { (($0.top + $0.bottom) * 0.5) < (($1.top + $1.bottom) * 0.5) }
        var rows: [[OcrLineBox]] = []
        for b in sorted {
            let cy = (b.top + b.bottom) * 0.5
            let h = max(0.005, b.bottom - b.top)
            if let idx = rows.indices.last {
                let prevCy = rows[idx].map { ($0.top + $0.bottom) * 0.5 }.reduce(0, +) / Double(rows[idx].count)
                let prevH = rows[idx].map { max(0.005, $0.bottom - $0.top) }.max() ?? h
                if abs(cy - prevCy) <= max(h, prevH) * 0.55 {
                    rows[idx].append(b)
                    continue
                }
            }
            rows.append([b])
        }
        return rows.map { $0.sorted { $0.left < $1.left } }
    }

    private static func groupBoxesByRowLoose(_ boxes: [OcrLineBox]) -> [[OcrLineBox]] {
        let sorted = boxes.sorted { a, b in
            let ay = (a.top + a.bottom) * 0.5
            let by = (b.top + b.bottom) * 0.5
            return abs(ay - by) < 0.004 ? a.left < b.left : ay < by
        }
        var rows: [[OcrLineBox]] = []
        for b in sorted {
            let h = max(0.005, b.bottom - b.top)
            if let idx = rows.indices.first(where: { rIdx in
                let maxB = rows[rIdx].map(\.bottom).max() ?? 0
                let minT = rows[rIdx].map(\.top).min() ?? 0
                let maxH = rows[rIdx].map { $0.bottom - $0.top }.max() ?? h
                let overlap = min(b.bottom, maxB) - max(b.top, minT)
                return overlap >= -min(h, maxH) * 0.25 && abs(((b.top + b.bottom) * 0.5) - ((minT + maxB) * 0.5)) <= max(h, maxH) * 0.85
            }) {
                rows[idx].append(b)
            } else {
                rows.append([b])
            }
        }
        return rows.map { $0.sorted { $0.left < $1.left } }
    }

    private static func detectHasSpatialScript(in row: [OcrLineBox]) -> Bool {
        guard row.count >= 2 else { return false }
        let sorted = row.sorted { $0.left < $1.left }
        let maxH = sorted.map { $0.bottom - $0.top }.max() ?? 0.02
        guard maxH > 0.008 else { return false }
        for i in 0..<(sorted.count - 1) {
            let base = sorted[i]
            let next = sorted[i + 1]
            let baseH = max(0.005, base.bottom - base.top)
            let nextH = max(0.004, next.bottom - next.top)
            let hGap = next.left - base.right
            if hGap >= -baseH * 0.3 && hGap <= baseH * 0.9 && nextH <= baseH * 0.82 {
                let baseMid = (base.top + base.bottom) * 0.5
                let nextMid = (next.top + next.bottom) * 0.5
                if nextMid < baseMid - baseH * 0.18 || nextMid > baseMid + baseH * 0.18 {
                    return true
                }
            }
        }
        return false
    }

    private static func buildSpatialRowAst(_ row: [OcrLineBox]) -> FormulaNode {
        let sorted = row.sorted { $0.left < $1.left }
        guard !sorted.isEmpty else { return .empty }
        var nodes: [FormulaNode] = []
        var idx = 0
        while idx < sorted.count {
            let base = sorted[idx]
            let baseNode = parseMathExpressionAst(base.text)
            let baseH = max(0.005, base.bottom - base.top)
            let baseMid = (base.top + base.bottom) * 0.5

            var supNode: FormulaNode? = nil
            var subNode: FormulaNode? = nil
            var advance = 1

            while idx + advance < sorted.count {
                let cand = sorted[idx + advance]
                let candH = max(0.004, cand.bottom - cand.top)
                let hGap = cand.left - base.right
                guard hGap >= -baseH * 0.35 && hGap <= baseH * 1.1 && candH <= baseH * 0.85 else { break }
                let candMid = (cand.top + cand.bottom) * 0.5
                if candMid < baseMid - baseH * 0.18 && supNode == nil {
                    supNode = parseMathExpressionAst(cand.text)
                    advance += 1
                } else if candMid > baseMid + baseH * 0.18 && subNode == nil {
                    subNode = parseMathExpressionAst(cand.text)
                    advance += 1
                } else {
                    break
                }
            }

            if let sub = subNode, let sup = supNode {
                nodes.append(.subSuperscript(base: baseNode, sub: sub, exp: sup))
            } else if let sup = supNode {
                nodes.append(.superscript(base: baseNode, exp: sup))
            } else if let sub = subNode {
                nodes.append(.subscriptNode(base: baseNode, sub: sub))
            } else {
                nodes.append(baseNode)
            }
            idx += advance
        }
        return nodes.count == 1 ? nodes[0] : .sequence(nodes)
    }

    // MARK: Chemical Equation AST Parser

    public static func parseChemicalEquationAst(_ raw: String) -> FormulaNode {
        let s = normalizeUnicodeScripts(raw)
            .replacingOccurrences(of: "<=>", with: " ⇌ ")
            .replacingOccurrences(of: "=>", with: " → ")
            .replacingOccurrences(of: "->", with: " → ")
        let chars = Array(s)
        var nodes: [FormulaNode] = []
        var i = 0

        func skipSpaces() {
            while i < chars.count && chars[i].isWhitespace { i += 1 }
        }

        while i < chars.count {
            skipSpaces()
            guard i < chars.count else { break }
            let ch = chars[i]

            if ch == "+" {
                nodes.append(.operatorSym(display: "+", latex: "+"))
                i += 1
                continue
            }
            if ch == "=" {
                nodes.append(.operatorSym(display: "=", latex: "\\longrightarrow"))
                i += 1
                continue
            }
            if ch == "→" {
                nodes.append(.operatorSym(display: "→", latex: "\\longrightarrow"))
                i += 1
                continue
            }
            if ch == "⇌" {
                nodes.append(.operatorSym(display: "⇌", latex: "\\rightleftharpoons"))
                i += 1
                continue
            }
            if ch == "↑" {
                nodes.append(.operatorSym(display: "↑", latex: "\\uparrow"))
                i += 1
                continue
            }
            if ch == "↓" {
                nodes.append(.operatorSym(display: "↓", latex: "\\downarrow"))
                i += 1
                continue
            }

            // Stoichiometric leading coefficient
            if ch.isASCII && ch.isNumber {
                var numStr = ""
                while i < chars.count && chars[i].isASCII && chars[i].isNumber {
                    numStr.append(chars[i])
                    i += 1
                }
                nodes.append(.number(numStr))
                continue
            }

            // Parenthesized group like (OH)2 or state (aq)/(g)/(s)/(l)
            if ch == "(" {
                var closeIdx = i + 1
                while closeIdx < chars.count && chars[closeIdx] != ")" { closeIdx += 1 }
                if closeIdx < chars.count {
                    let innerStr = String(chars[(i + 1)..<closeIdx])
                    i = closeIdx + 1
                    if ["s", "l", "g", "aq"].contains(innerStr.lowercased()) {
                        nodes.append(.textRun("(\(innerStr))"))
                        continue
                    }
                    let innerNode = parseChemicalEquationAst(innerStr)
                    let groupNode = FormulaNode.delimited(left: "(", right: ")", inner: innerNode)
                    var subDigits = ""
                    while i < chars.count && chars[i].isASCII && chars[i].isNumber {
                        subDigits.append(chars[i])
                        i += 1
                    }
                    if !subDigits.isEmpty {
                        nodes.append(.subscriptNode(base: groupNode, sub: .number(subDigits)))
                    } else {
                        nodes.append(groupNode)
                    }
                    continue
                }
            }

            // Chemical element token: Uppercase + optional lowercase, optional subscript digits & ionic charge ^2- / 3+
            if ch.isASCII && ch.isUppercase {
                var elem = String(ch)
                i += 1
                if i < chars.count && chars[i].isASCII && chars[i].isLowercase {
                    elem.append(chars[i])
                    i += 1
                }
                let baseElem = FormulaNode.textRun(elem)
                var subDigits = ""
                if i < chars.count && chars[i] == "_" {
                    i += 1
                }
                while i < chars.count && chars[i].isASCII && chars[i].isNumber {
                    subDigits.append(chars[i])
                    i += 1
                }
                var chargeStr = ""
                if i < chars.count && chars[i] == "^" {
                    i += 1
                    if i < chars.count && chars[i] == "{" {
                        i += 1
                        while i < chars.count && chars[i] != "}" {
                            chargeStr.append(chars[i])
                            i += 1
                        }
                        if i < chars.count && chars[i] == "}" { i += 1 }
                    } else {
                        while i < chars.count && (chars[i].isNumber || chars[i] == "+" || chars[i] == "-") {
                            chargeStr.append(chars[i])
                            i += 1
                            if chargeStr.hasSuffix("+") || chargeStr.hasSuffix("-") { break }
                        }
                    }
                }
                if !subDigits.isEmpty && !chargeStr.isEmpty {
                    nodes.append(.subSuperscript(base: baseElem, sub: .number(subDigits), exp: .textRun(chargeStr)))
                } else if !subDigits.isEmpty {
                    nodes.append(.subscriptNode(base: baseElem, sub: .number(subDigits)))
                } else if !chargeStr.isEmpty {
                    nodes.append(.superscript(base: baseElem, exp: .textRun(chargeStr)))
                } else {
                    nodes.append(baseElem)
                }
                continue
            }

            // Fallback single symbol or CJK condition
            nodes.append(.textRun(String(ch)))
            i += 1
        }
        return nodes.count == 1 ? nodes[0] : .sequence(nodes)
    }

    // MARK: Mathematical Expression Recursive-Descent AST Parser

    public static func parseMathExpressionAst(_ raw: String) -> FormulaNode {
        var cleaned = normalizeUnicodeScripts(raw).trimmingCharacters(in: .whitespacesAndNewlines)
        if cleaned.hasPrefix("$$") && cleaned.hasSuffix("$$") && cleaned.count > 4 {
            cleaned = String(cleaned.dropFirst(2).dropLast(2)).trimmingCharacters(in: .whitespaces)
        } else if cleaned.hasPrefix("$") && cleaned.hasSuffix("$") && cleaned.count > 2 {
            cleaned = String(cleaned.dropFirst().dropLast()).trimmingCharacters(in: .whitespaces)
        }
        guard !cleaned.isEmpty else { return .empty }

        // Inline matrix syntax [1, 2; 3, 4]
        if cleaned.hasPrefix("[") && cleaned.hasSuffix("]") && cleaned.contains(";") {
            let inner = String(cleaned.dropFirst().dropLast())
            let rowStrs = inner.split(separator: ";").map { String($0).trimmingCharacters(in: .whitespaces) }
            if rowStrs.count >= 2 {
                let rows: [[FormulaNode]] = rowStrs.map { rStr in
                    rStr.split(separator: ",").map { cell in
                        parseMathExpressionAst(String(cell).trimmingCharacters(in: .whitespaces))
                    }
                }
                return .matrix(bracket: "bmatrix", rows: rows)
            }
        }

        var parser = MathParser(cleaned)
        return parser.parseSequence(stopChars: [])
    }

    private static func normalizeUnicodeScripts(_ raw: String) -> String {
        var out = ""
        let chars = Array(raw)
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if unicodeSuperscripts[c] != nil {
                var buf = ""
                while i < chars.count, let mapped = unicodeSuperscripts[chars[i]] {
                    buf.append(mapped)
                    i += 1
                }
                out += "^{\(buf)}"
            } else if unicodeSubscripts[c] != nil {
                var buf = ""
                while i < chars.count, let mapped = unicodeSubscripts[chars[i]] {
                    buf.append(mapped)
                    i += 1
                }
                out += "_{\(buf)}"
            } else {
                out.append(c)
                i += 1
            }
        }
        return out
    }

    private struct MathParser {
        let chars: [Character]
        var pos: Int = 0

        init(_ input: String) {
            self.chars = Array(input)
        }

        mutating func skipSpaces() {
            while pos < chars.count && chars[pos].isWhitespace {
                pos += 1
            }
        }

        func peek() -> Character? {
            pos < chars.count ? chars[pos] : nil
        }

        mutating func startsWith(_ prefix: String) -> Bool {
            let pChars = Array(prefix)
            guard pos + pChars.count <= chars.count else { return false }
            for i in 0..<pChars.count where chars[pos + i] != pChars[i] {
                return false
            }
            return true
        }

        mutating func parseBracedOrAtom() -> FormulaNode {
            skipSpaces()
            if peek() == "{" {
                pos += 1
                let inner = parseSequence(stopChars: ["}"])
                if peek() == "}" { pos += 1 }
                return inner
            }
            return parsePrimaryAtom()
        }

        mutating func parseSequence(stopChars: Set<Character>) -> FormulaNode {
            var items: [FormulaNode] = []
            while pos < chars.count {
                skipSpaces()
                guard let ch = peek(), !stopChars.contains(ch) else { break }

                if ch == "/" && !items.isEmpty {
                    pos += 1
                    let rhs = parsePostfixAtom()
                    let lhs = items.removeLast()
                    items.append(.fraction(num: unwrapDelimiters(lhs), den: unwrapDelimiters(rhs)))
                } else {
                    items.append(parsePostfixAtom())
                }
            }
            if items.isEmpty { return .empty }
            return items.count == 1 ? items[0] : .sequence(items)
        }

        private func unwrapDelimiters(_ node: FormulaNode) -> FormulaNode {
            if case .delimited(let l, let r, let inner) = node, l == "(", r == ")" {
                return inner
            }
            return node
        }

        mutating func parsePostfixAtom() -> FormulaNode {
            var base = parsePrimaryAtom()
            var subNode: FormulaNode? = nil
            var supNode: FormulaNode? = nil

            while pos < chars.count {
                if chars[pos] == "^" && supNode == nil {
                    pos += 1
                    supNode = parseBracedOrAtom()
                } else if chars[pos] == "_" && subNode == nil {
                    pos += 1
                    subNode = parseBracedOrAtom()
                } else {
                    break
                }
            }
            if let sub = subNode, let sup = supNode {
                base = .subSuperscript(base: base, sub: sub, exp: sup)
            } else if let sup = supNode {
                base = .superscript(base: base, exp: sup)
            } else if let sub = subNode {
                base = .subscriptNode(base: base, sub: sub)
            }
            return base
        }

        mutating func parsePrimaryAtom() -> FormulaNode {
            skipSpaces()
            guard let ch = peek() else { return .empty }

            // LaTeX commands
            if ch == "\\" {
                return parseLatexCommand()
            }

            // Unicode Radical √
            if ch == "√" {
                pos += 1
                skipSpaces()
                if peek() == "(" {
                    pos += 1
                    let inner = parseSequence(stopChars: [")"])
                    if peek() == ")" { pos += 1 }
                    return .radical(degree: nil, radicand: inner)
                }
                return .radical(degree: nil, radicand: parseBracedOrAtom())
            }

            // Unicode Big Operators ∫, ∑, ∏
            if ch == "∫" || ch == "∑" || ch == "∏" {
                pos += 1
                let cmd = ch == "∫" ? "\\int" : (ch == "∑" ? "\\sum" : "\\prod")
                return parseBigOpBoundsAndBody(symbol: String(ch), latexCmd: cmd)
            }

            // Parentheses / brackets
            if ch == "(" {
                pos += 1
                let inner = parseSequence(stopChars: [")"])
                if peek() == ")" { pos += 1 }
                return .delimited(left: "(", right: ")", inner: inner)
            }
            if ch == "[" {
                pos += 1
                let inner = parseSequence(stopChars: ["]"])
                if peek() == "]" { pos += 1 }
                return .delimited(left: "[", right: "]", inner: inner)
            }
            if ch == "{" {
                pos += 1
                let inner = parseSequence(stopChars: ["}"])
                if peek() == "}" { pos += 1 }
                return inner
            }

            // Numbers
            if ch.isASCII && ch.isNumber {
                var num = ""
                while pos < chars.count && ((chars[pos].isASCII && chars[pos].isNumber) || chars[pos] == ".") {
                    num.append(chars[pos])
                    pos += 1
                }
                return .number(num)
            }

            // Multi-char arrow ->
            if ch == "-" && pos + 1 < chars.count && chars[pos + 1] == ">" {
                pos += 2
                return .operatorSym(display: "→", latex: "\\rightarrow")
            }

            // Known operators
            if let op = MathChemFormulaRecognizer.operatorToLatex[ch] {
                pos += 1
                return .operatorSym(display: op.disp, latex: op.latex)
            }
            if ch == "*" {
                pos += 1
                return .operatorSym(display: "·", latex: "\\cdot")
            }

            // Greek letters
            if MathChemFormulaRecognizer.greekToLatex[ch] != nil {
                pos += 1
                return .variable(String(ch))
            }

            // ASCII Identifier (e.g. sin, cos, lim, log, dx, or single variable x)
            if ch.isASCII && ch.isLetter {
                var word = ""
                let start = pos
                while pos < chars.count && chars[pos].isASCII && chars[pos].isLetter {
                    word.append(chars[pos])
                    pos += 1
                }
                if word == "lim" {
                    return parseBigOpBoundsAndBody(symbol: "lim", latexCmd: "\\lim")
                }
                if ["sin", "cos", "tan", "ln", "log", "exp", "max", "min"].contains(word) {
                    return .operatorSym(display: word, latex: "\\\(word)")
                }
                if word == "sqrt" {
                    if peek() == "(" {
                        pos += 1
                        let inner = parseSequence(stopChars: [")"])
                        if peek() == ")" { pos += 1 }
                        return .radical(degree: nil, radicand: inner)
                    }
                    return .radical(degree: nil, radicand: parseBracedOrAtom())
                }
                // Single variable so "4ac" or "xy" parses cleanly letter-by-letter unless "dx"/"dt"
                if word.count == 2 && word.hasPrefix("d") {
                    return .variable(word)
                }
                pos = start + 1
                return .variable(String(ch))
            }

            pos += 1
            return .textRun(String(ch))
        }

        mutating func parseBigOpBoundsAndBody(symbol: String, latexCmd: String) -> FormulaNode {
            var lower: FormulaNode? = nil
            var upper: FormulaNode? = nil
            while true {
                skipSpaces()
                if peek() == "_" && lower == nil {
                    pos += 1
                    lower = parseBracedOrAtom()
                } else if peek() == "^" && upper == nil {
                    pos += 1
                    upper = parseBracedOrAtom()
                } else {
                    break
                }
            }
            let body = parsePostfixAtom()
            return .bigOperator(symbol: symbol, latexCmd: latexCmd, lower: lower, upper: upper, operand: body)
        }

        mutating func parseLatexCommand() -> FormulaNode {
            pos += 1 // consume '\'
            var cmd = ""
            while pos < chars.count && chars[pos].isASCII && chars[pos].isLetter {
                cmd.append(chars[pos])
                pos += 1
            }
            if cmd.isEmpty {
                if pos < chars.count {
                    let c = chars[pos]
                    pos += 1
                    return .textRun(String(c))
                }
                return .empty
            }

            switch cmd {
            case "frac", "dfrac", "tfrac":
                let num = parseBracedOrAtom()
                let den = parseBracedOrAtom()
                return .fraction(num: num, den: den)
            case "sqrt":
                skipSpaces()
                var deg: FormulaNode? = nil
                if peek() == "[" {
                    pos += 1
                    deg = parseSequence(stopChars: ["]"])
                    if peek() == "]" { pos += 1 }
                }
                let rad = parseBracedOrAtom()
                return .radical(degree: deg, radicand: rad)
            case "int":
                return parseBigOpBoundsAndBody(symbol: "∫", latexCmd: "\\int")
            case "sum":
                return parseBigOpBoundsAndBody(symbol: "∑", latexCmd: "\\sum")
            case "prod":
                return parseBigOpBoundsAndBody(symbol: "∏", latexCmd: "\\prod")
            case "lim":
                return parseBigOpBoundsAndBody(symbol: "lim", latexCmd: "\\lim")
            case "begin":
                let envNode = parseBracedOrAtom()
                let envName = renderPlain(envNode)
                var rows: [[FormulaNode]] = []
                var curRow: [FormulaNode] = []
                var cellItems: [FormulaNode] = []
                while pos < chars.count {
                    skipSpaces()
                    if startsWith("\\end") {
                        pos += 4
                        _ = parseBracedOrAtom()
                        break
                    }
                    if startsWith("\\\\") {
                        pos += 2
                        curRow.append(cellItems.count == 1 ? cellItems[0] : .sequence(cellItems))
                        cellItems = []
                        rows.append(curRow)
                        curRow = []
                        continue
                    }
                    if peek() == "&" {
                        pos += 1
                        curRow.append(cellItems.count == 1 ? cellItems[0] : .sequence(cellItems))
                        cellItems = []
                        continue
                    }
                    cellItems.append(parsePostfixAtom())
                }
                if !cellItems.isEmpty || !curRow.isEmpty {
                    curRow.append(cellItems.count == 1 ? cellItems[0] : .sequence(cellItems))
                    rows.append(curRow)
                }
                return .matrix(bracket: envName.isEmpty ? "bmatrix" : envName, rows: rows)
            case "text", "mathrm":
                let inner = parseBracedOrAtom()
                return .textRun(renderPlain(inner))
            case "left", "right":
                if pos < chars.count {
                    let delim = chars[pos]
                    pos += 1
                    return .textRun(delim == "." ? "" : String(delim))
                }
                return .empty
            case "pm": return .operatorSym(display: "±", latex: "\\pm")
            case "times": return .operatorSym(display: "×", latex: "\\times")
            case "div": return .operatorSym(display: "÷", latex: "\\div")
            case "cdot": return .operatorSym(display: "·", latex: "\\cdot")
            case "le", "leq": return .operatorSym(display: "≤", latex: "\\le")
            case "ge", "geq": return .operatorSym(display: "≥", latex: "\\ge")
            case "ne", "neq": return .operatorSym(display: "≠", latex: "\\ne")
            case "approx": return .operatorSym(display: "≈", latex: "\\approx")
            case "infty": return .operatorSym(display: "∞", latex: "\\infty")
            case "to", "rightarrow": return .operatorSym(display: "→", latex: "\\rightarrow")
            case "longrightarrow": return .operatorSym(display: "→", latex: "\\longrightarrow")
            case "rightleftharpoons": return .operatorSym(display: "⇌", latex: "\\rightleftharpoons")
            case "uparrow": return .operatorSym(display: "↑", latex: "\\uparrow")
            case "downarrow": return .operatorSym(display: "↓", latex: "\\downarrow")
            default:
                for (gChar, gLatex) in MathChemFormulaRecognizer.greekToLatex where gLatex == "\\\(cmd)" {
                    return .variable(String(gChar))
                }
                return .operatorSym(display: cmd, latex: "\\\(cmd)")
            }
        }

        private func renderPlain(_ node: FormulaNode) -> String {
            switch node {
            case .empty: return ""
            case .number(let s), .variable(let s), .textRun(let s): return s
            case .operatorSym(let d, _): return d
            case .sequence(let arr): return arr.map(renderPlain).joined()
            default: return ""
            }
        }
    }

    // MARK: Serializers: LaTeX, W3C MathML & Native Word OMML (<m:oMathPara>)

    public static func renderLatex(_ node: FormulaNode) -> String {
        switch node {
        case .empty:
            return ""
        case .number(let n):
            return n
        case .variable(let v):
            if v.count == 1, let first = v.first, let gl = greekToLatex[first] {
                return gl
            }
            return v
        case .textRun(let t):
            if t.isEmpty { return "" }
            if t.allSatisfy({ $0.isASCII && $0.isLetter }) {
                return "\\mathrm{\(t)}"
            }
            return "\\text{\(t)}"
        case .operatorSym(_, let ltx):
            return ltx
        case .fraction(let num, let den):
            return "\\frac{\(renderLatex(num))}{\(renderLatex(den))}"
        case .superscript(let base, let exp):
            return "{\(renderLatex(base))}^{\(renderLatex(exp))}"
        case .subscriptNode(let base, let sub):
            return "{\(renderLatex(base))}_{\(renderLatex(sub))}"
        case .subSuperscript(let base, let sub, let exp):
            return "{\(renderLatex(base))}_{\(renderLatex(sub))}^{\(renderLatex(exp))}"
        case .radical(let deg, let rad):
            if let d = deg {
                return "\\sqrt[\(renderLatex(d))]{\(renderLatex(rad))}"
            }
            return "\\sqrt{\(renderLatex(rad))}"
        case .bigOperator(_, let cmd, let lo, let hi, let op):
            var s = cmd
            if let l = lo { s += "_{\(renderLatex(l))}" }
            if let u = hi { s += "^{\(renderLatex(u))}" }
            let body = renderLatex(op)
            if !body.isEmpty { s += " " + body }
            return s
        case .matrix(let bracket, let rows):
            let env = bracket.isEmpty ? "bmatrix" : bracket
            let rowLatex = rows.map { r in r.map(renderLatex).joined(separator: " & ") }.joined(separator: " \\\\ ")
            return "\\begin{\(env)} \(rowLatex) \\end{\(env)}"
        case .delimited(let l, let r, let inner):
            return "\\left\(l)\(renderLatex(inner))\\right\(r)"
        case .sequence(let items):
            var out = ""
            for item in items {
                let piece = renderLatex(item)
                if piece.isEmpty { continue }
                if !out.isEmpty {
                    let needsSpace = piece.hasPrefix("\\") || out.hasSuffix("}") || piece == "+" || piece == "-" || piece == "="
                    if needsSpace && !out.hasSuffix(" ") {
                        out += " "
                    }
                }
                out += piece
            }
            return out
        }
    }

    public static func renderMathML(_ node: FormulaNode, blockDisplay: Bool = true) -> String {
        let disp = blockDisplay ? " display=\"block\"" : ""
        return "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"\(disp)><mrow>\(renderMathMLInner(node))</mrow></math>"
    }

    private static func renderMathMLInner(_ node: FormulaNode) -> String {
        switch node {
        case .empty:
            return ""
        case .number(let n):
            return "<mn>\(xmlEscape(n))</mn>"
        case .variable(let v):
            return "<mi>\(xmlEscape(v))</mi>"
        case .textRun(let t):
            return t.isEmpty ? "" : "<mtext>\(xmlEscape(t))</mtext>"
        case .operatorSym(let disp, _):
            return "<mo>\(xmlEscape(disp))</mo>"
        case .fraction(let num, let den):
            return "<mfrac><mrow>\(renderMathMLInner(num))</mrow><mrow>\(renderMathMLInner(den))</mrow></mfrac>"
        case .superscript(let base, let exp):
            return "<msup><mrow>\(renderMathMLInner(base))</mrow><mrow>\(renderMathMLInner(exp))</mrow></msup>"
        case .subscriptNode(let base, let sub):
            return "<msub><mrow>\(renderMathMLInner(base))</mrow><mrow>\(renderMathMLInner(sub))</mrow></msub>"
        case .subSuperscript(let base, let sub, let exp):
            return "<msubsup><mrow>\(renderMathMLInner(base))</mrow><mrow>\(renderMathMLInner(sub))</mrow><mrow>\(renderMathMLInner(exp))</mrow></msubsup>"
        case .radical(let deg, let rad):
            if let d = deg {
                return "<mroot><mrow>\(renderMathMLInner(rad))</mrow><mrow>\(renderMathMLInner(d))</mrow></mroot>"
            }
            return "<msqrt>\(renderMathMLInner(rad))</msqrt>"
        case .bigOperator(let sym, _, let lo, let hi, let op):
            let opTag = "<mo>\(xmlEscape(sym))</mo>"
            let head: String
            if let l = lo, let u = hi {
                head = "<munderover>\(opTag)<mrow>\(renderMathMLInner(l))</mrow><mrow>\(renderMathMLInner(u))</mrow></munderover>"
            } else if let l = lo {
                head = "<munder>\(opTag)<mrow>\(renderMathMLInner(l))</mrow></munder>"
            } else if let u = hi {
                head = "<mover>\(opTag)<mrow>\(renderMathMLInner(u))</mrow></mover>"
            } else {
                head = opTag
            }
            return "\(head)<mrow>\(renderMathMLInner(op))</mrow>"
        case .matrix(let bracket, let rows):
            let (lCh, rCh) = bracket.contains("p") ? ("(", ")") : ("[", "]")
            let trs = rows.map { r in
                "<mtr>" + r.map { c in "<mtd>\(renderMathMLInner(c))</mtd>" }.joined() + "</mtr>"
            }.joined()
            return "<mrow><mo>\(lCh)</mo><mtable>\(trs)</mtable><mo>\(rCh)</mo></mrow>"
        case .delimited(let l, let r, let inner):
            return "<mrow><mo>\(xmlEscape(l))</mo>\(renderMathMLInner(inner))<mo>\(xmlEscape(r))</mo></mrow>"
        case .sequence(let items):
            return items.map(renderMathMLInner).joined()
        }
    }

    public static func renderOmml(_ node: FormulaNode, wrapParagraph: Bool = true) -> String {
        let body = renderOmmlInner(node)
        let oMath = "<m:oMath>\(body.isEmpty ? "<m:r><m:t> </m:t></m:r>" : body)</m:oMath>"
        return wrapParagraph ? "<m:oMathPara>\(oMath)</m:oMathPara>" : oMath
    }

    private static func renderOmmlInner(_ node: FormulaNode) -> String {
        switch node {
        case .empty:
            return ""
        case .number(let n):
            return "<m:r><m:t>\(xmlEscape(n))</m:t></m:r>"
        case .variable(let v):
            return "<m:r><m:t>\(xmlEscape(v))</m:t></m:r>"
        case .textRun(let t):
            guard !t.isEmpty else { return "" }
            return "<m:r><m:rPr><m:nor/></m:rPr><m:t>\(xmlEscape(t))</m:t></m:r>"
        case .operatorSym(let disp, _):
            return "<m:r><m:t>\(xmlEscape(disp))</m:t></m:r>"
        case .fraction(let num, let den):
            return "<m:f><m:num>\(nonEmptyOmml(num))</m:num><m:den>\(nonEmptyOmml(den))</m:den></m:f>"
        case .superscript(let base, let exp):
            return "<m:sSup><m:e>\(nonEmptyOmml(base))</m:e><m:sup>\(nonEmptyOmml(exp))</m:sup></m:sSup>"
        case .subscriptNode(let base, let sub):
            return "<m:sSub><m:e>\(nonEmptyOmml(base))</m:e><m:sub>\(nonEmptyOmml(sub))</m:sub></m:sSub>"
        case .subSuperscript(let base, let sub, let exp):
            return "<m:sSubSup><m:e>\(nonEmptyOmml(base))</m:e><m:sub>\(nonEmptyOmml(sub))</m:sub><m:sup>\(nonEmptyOmml(exp))</m:sup></m:sSubSup>"
        case .radical(let deg, let rad):
            if let d = deg {
                return "<m:rad><m:deg>\(nonEmptyOmml(d))</m:deg><m:e>\(nonEmptyOmml(rad))</m:e></m:rad>"
            }
            return "<m:rad><m:radPr><m:degHide m:val=\"on\"/></m:radPr><m:deg/><m:e>\(nonEmptyOmml(rad))</m:e></m:rad>"
        case .bigOperator(let sym, _, let lo, let hi, let op):
            if sym == "lim" {
                let limLow = lo.map(nonEmptyOmml) ?? "<m:r><m:t> </m:t></m:r>"
                return "<m:limLow><m:e><m:r><m:rPr><m:nor/></m:rPr><m:t>lim</m:t></m:r></m:e><m:lim>\(limLow)</m:lim></m:limLow>\(nonEmptyOmml(op))"
            }
            let subXml = lo.map { "<m:sub>\(nonEmptyOmml($0))</m:sub>" } ?? "<m:sub/>"
            let supXml = hi.map { "<m:sup>\(nonEmptyOmml($0))</m:sup>" } ?? "<m:sup/>"
            let hideSub = lo == nil ? "<m:subHide m:val=\"on\"/>" : ""
            let hideSup = hi == nil ? "<m:supHide m:val=\"on\"/>" : ""
            return "<m:nary><m:naryPr><m:chr m:val=\"\(xmlEscape(sym))\"/><m:limLoc m:val=\"undOvr\"/>\(hideSub)\(hideSup)</m:naryPr>\(subXml)\(supXml)<m:e>\(nonEmptyOmml(op))</m:e></m:nary>"
        case .matrix(let bracket, let rows):
            let (beg, end) = bracket.contains("p") ? ("(", ")") : ("[", "]")
            let mrs = rows.map { r in
                "<m:mr>" + r.map { c in "<m:e>\(nonEmptyOmml(c))</m:e>" }.joined() + "</m:mr>"
            }.joined()
            return "<m:d><m:dPr><m:begChr m:val=\"\(beg)\"/><m:endChr m:val=\"\(end)\"/></m:dPr><m:e><m:m>\(mrs)</m:m></m:e></m:d>"
        case .delimited(let l, let r, let inner):
            return "<m:d><m:dPr><m:begChr m:val=\"\(xmlEscape(l))\"/><m:endChr m:val=\"\(xmlEscape(r))\"/></m:dPr><m:e>\(nonEmptyOmml(inner))</m:e></m:d>"
        case .sequence(let items):
            return items.map(renderOmmlInner).joined()
        }
    }

    private static func nonEmptyOmml(_ node: FormulaNode) -> String {
        let s = renderOmmlInner(node)
        return s.isEmpty ? "<m:r><m:t> </m:t></m:r>" : s
    }

    fileprivate static func xmlEscape(_ s: String) -> String {
        var out = ""
        out.reserveCapacity(s.count + 8)
        for ch in s {
            switch ch {
            case "&": out += "&amp;"
            case "<": out += "&lt;"
            case ">": out += "&gt;"
            case "\"": out += "&quot;"
            case "'": out += "&apos;"
            default: out.append(ch)
            }
        }
        return out
    }
}

// MARK: - 2. Book Scan Mode & 2-Column Layout Detection Extensions on DocScannerAlgorithms

public struct BookSpreadSplitResult: Equatable, Sendable {
    public let leftRgba: Data
    public let leftWidth: Int
    public let rightRgba: Data
    public let rightWidth: Int
    public let height: Int
    public let spineX: Int

    public init(leftRgba: Data, leftWidth: Int, rightRgba: Data, rightWidth: Int, height: Int, spineX: Int) {
        self.leftRgba = leftRgba
        self.leftWidth = leftWidth
        self.rightRgba = rightRgba
        self.rightWidth = rightWidth
        self.height = height
        self.spineX = spineX
    }
}

public struct TwoColumnLayoutAnalysis: Equatable, Sendable {
    public let isTwoColumn: Bool
    public let gutterX: Double
    public let orderedLines: [OcrLineBox]

    public init(isTwoColumn: Bool, gutterX: Double, orderedLines: [OcrLineBox]) {
        self.isTwoColumn = isTwoColumn
        self.gutterX = gutterX
        self.orderedLines = orderedLines
    }
}

extension DocScannerAlgorithms {

    /// Detects the central spine shadow valley & text-free gutter to split a 2-page book spread into Left & Right pages.
    public static func splitBookSpreadRgba(rgba: Data, width: Int, height: Int) -> BookSpreadSplitResult {
        guard width >= 8, height >= 4, rgba.count >= width * height * 4 else {
            let half = max(1, width / 2)
            return BookSpreadSplitResult(leftRgba: rgba, leftWidth: half, rightRgba: rgba, rightWidth: max(1, width - half), height: height, spineX: half)
        }
        let src = [UInt8](rgba)
        let searchMinX = max(2, Int((Double(width) * 0.35).rounded()))
        let searchMaxX = min(width - 3, Int((Double(width) * 0.65).rounded()))
        let yStart = max(0, height / 10)
        let yEnd = max(yStart + 1, height - height / 10)
        let yStep = max(1, (yEnd - yStart) / 96)

        var colMeanLuma = [Double](repeating: 255.0, count: width)
        var colHighContrast = [Double](repeating: 0.0, count: width)

        for x in max(1, searchMinX - 3)...min(width - 2, searchMaxX + 3) {
            var sumL = 0.0
            var sharpEdges = 0.0
            var cnt = 0.0
            var y = yStart
            while y < yEnd {
                let o = (y * width + x) * 4
                let l = Double(src[o]) * 0.299 + Double(src[o + 1]) * 0.587 + Double(src[o + 2]) * 0.114
                let oL = (y * width + (x - 1)) * 4
                let oR = (y * width + (x + 1)) * 4
                let lPrev = Double(src[oL]) * 0.299 + Double(src[oL + 1]) * 0.587 + Double(src[oL + 2]) * 0.114
                let lNext = Double(src[oR]) * 0.299 + Double(src[oR + 1]) * 0.587 + Double(src[oR + 2]) * 0.114
                sumL += l
                if abs(lNext - lPrev) > 42.0 {
                    sharpEdges += 1.0
                }
                cnt += 1.0
                y += yStep
            }
            if cnt > 0 {
                colMeanLuma[x] = sumL / cnt
                colHighContrast[x] = sharpEdges / cnt
            }
        }

        // Optimal spine column minimizes luminance (shadow valley) + minimizes sharp glyph stroke crossings + mild center prior
        let centerD = Double(width) * 0.5
        var bestX = width / 2
        var bestScore = Double.greatestFiniteMagnitude
        if searchMinX <= searchMaxX {
            for x in searchMinX...searchMaxX {
                var smoothLuma = 0.0
                var smoothText = 0.0
                for dx in -2...2 {
                    let sx = max(1, min(width - 2, x + dx))
                    smoothLuma += colMeanLuma[sx]
                    smoothText += colHighContrast[sx]
                }
                smoothLuma /= 5.0
                smoothText /= 5.0
                let centerPenalty = abs(Double(x) - centerD) / Double(width) * 18.0
                let score = smoothLuma + smoothText * 65.0 + centerPenalty
                if score < bestScore {
                    bestScore = score
                    bestX = x
                }
            }
        }

        let leftW = max(2, min(width - 2, bestX))
        let rightW = width - leftW
        var leftBuf = [UInt8](repeating: 255, count: leftW * height * 4)
        var rightBuf = [UInt8](repeating: 255, count: rightW * height * 4)

        for y in 0..<height {
            let srcRow = y * width * 4
            let lDst = y * leftW * 4
            let rDst = y * rightW * 4
            for b in 0..<(leftW * 4) {
                leftBuf[lDst + b] = src[srcRow + b]
            }
            let rSrcStart = srcRow + leftW * 4
            for b in 0..<(rightW * 4) {
                rightBuf[rDst + b] = src[rSrcStart + b]
            }
        }

        return BookSpreadSplitResult(
            leftRgba: Data(leftBuf),
            leftWidth: leftW,
            rightRgba: Data(rightBuf),
            rightWidth: rightW,
            height: height,
            spineX: leftW
        )
    }

    /// 3D cylindrical/polynomial text-line curvature unwarp + spine shadow illumination compensation.
    public static func decurveBookPageRgba(
        rgba: Data,
        width: Int,
        height: Int,
        isRightPage: Bool = false
    ) -> Data {
        guard width >= 12, height >= 12, rgba.count >= width * height * 4 else { return rgba }
        let src = [UInt8](rgba)

        // Step 1: Estimate column-wise 88th-percentile paper background luma for spine shadow compensation
        var colPaper = [Double](repeating: 240.0, count: width)
        let yStep = max(1, height / 64)
        var globalBrightSamples: [Double] = []
        for x in 0..<width {
            var lumas: [Double] = []
            var y = 0
            while y < height {
                let o = (y * width + x) * 4
                let l = Double(src[o]) * 0.299 + Double(src[o + 1]) * 0.587 + Double(src[o + 2]) * 0.114
                lumas.append(l)
                y += yStep
            }
            if !lumas.isEmpty {
                lumas.sort()
                let p88 = lumas[min(lumas.count - 1, Int(Double(lumas.count) * 0.88))]
                colPaper[x] = max(36.0, p88)
                globalBrightSamples.append(p88)
            }
        }
        globalBrightSamples.sort()
        let refPaper = globalBrightSamples.isEmpty
            ? 240.0
            : max(80.0, globalBrightSamples[min(globalBrightSamples.count - 1, Int(Double(globalBrightSamples.count) * 0.85))])

        // Smooth column paper profile
        var smoothColPaper = colPaper
        let win = max(2, width / 24)
        for x in 0..<width {
            var sum = 0.0
            var cnt = 0.0
            for k in max(0, x - win)...min(width - 1, x + win) {
                sum += colPaper[k]
                cnt += 1.0
            }
            smoothColPaper[x] = sum / max(1.0, cnt)
        }

        // Step 2: Estimate quadratic vertical text-line sag toward the spine across horizontal slices
        // u in [0, 1] goes from flat outer margin (0) to curved book spine (1)
        let numCols = 8
        let topBandY0 = height / 10
        let topBandY1 = max(topBandY0 + 4, height * 4 / 10)
        let botBandY0 = min(height - 5, height * 6 / 10)
        let botBandY1 = max(botBandY0 + 4, height * 9 / 10)

        func estimateQuadSag(y0: Int, y1: Int) -> Double {
            var uPts: [Double] = []
            var yPts: [Double] = []
            for c in 0..<numCols {
                let x0 = (c * width) / numCols
                let x1 = max(x0 + 1, ((c + 1) * width) / numCols)
                let colPaperLocal = smoothColPaper[(x0 + x1) / 2]
                var weightedY = 0.0
                var weightSum = 0.0
                for y in y0..<y1 {
                    for x in x0..<x1 {
                        let o = (y * width + x) * 4
                        let l = Double(src[o]) * 0.299 + Double(src[o + 1]) * 0.587 + Double(src[o + 2]) * 0.114
                        if l < colPaperLocal * 0.68 {
                            let w = colPaperLocal - l
                            weightedY += Double(y) * w
                            weightSum += w
                        }
                    }
                }
                if weightSum > 40.0 {
                    let cxNorm = (Double(x0 + x1) * 0.5) / Double(max(1, width - 1))
                    let u = isRightPage ? (1.0 - cxNorm) : cxNorm
                    uPts.append(u)
                    yPts.append(weightedY / weightSum)
                }
            }
            guard uPts.count >= 3 else { return 0.0 }
            // Fit y(u) ≈ yFlat + sag * u^2 via least squares over u^2
            var meanU2 = 0.0
            var meanY = 0.0
            for i in 0..<uPts.count {
                meanU2 += uPts[i] * uPts[i]
                meanY += yPts[i]
            }
            meanU2 /= Double(uPts.count)
            meanY /= Double(yPts.count)
            var num = 0.0
            var den = 0.0
            for i in 0..<uPts.count {
                let du = uPts[i] * uPts[i] - meanU2
                num += du * (yPts[i] - meanY)
                den += du * du
            }
            guard den > 1e-6 else { return 0.0 }
            let maxSag = Double(height) * 0.12
            return max(-maxSag, min(maxSag, num / den))
        }

        let topSag = estimateQuadSag(y0: topBandY0, y1: topBandY1)
        let botSag = estimateQuadSag(y0: botBandY0, y1: botBandY1)

        // Step 3: Resample unwarped image & apply spine shadow illumination boost
        var out = [UInt8](repeating: 255, count: width * height * 4)
        let maxY = Double(height - 1)
        for oy in 0..<height {
            let vNorm = Double(oy) / max(1.0, maxY)
            // Blend top-half sag and bottom-half sag smoothly across page height
            let localSag = topSag * (1.0 - vNorm) + botSag * vNorm
            for ox in 0..<width {
                let cxNorm = Double(ox) / Double(max(1, width - 1))
                let u = isRightPage ? (1.0 - cxNorm) : cxNorm
                let sy = max(0.0, min(maxY, Double(oy) + localSag * u * u))
                let y0 = Int(sy)
                let y1 = min(height - 1, y0 + 1)
                let fy = sy - Double(y0)
                let o0 = (y0 * width + ox) * 4
                let o1 = (y1 * width + ox) * 4
                let dst = (oy * width + ox) * 4

                let gain = min(2.4, max(1.0, refPaper / max(36.0, smoothColPaper[ox])))
                for c in 0..<3 {
                    let interp = Double(src[o0 + c]) * (1.0 - fy) + Double(src[o1 + c]) * fy
                    let compensated = min(255.0, max(0.0, interp * gain))
                    out[dst + c] = UInt8(compensated.rounded())
                }
                out[dst + 3] = src[o0 + 3]
            }
        }
        return Data(out)
    }

    /// Removes border-connected human fingers holding book margins and inpaints with local paper texture.
    public static func eraseEdgeFingersRgba(rgba: Data, width: Int, height: Int) -> Data {
        let total = width * height
        guard width >= 8, height >= 8, rgba.count >= total * 4 else { return rgba }
        var bytes = [UInt8](rgba)

        let marginX = max(3, Int((Double(width) * 0.22).rounded()))
        let marginY = max(3, Int((Double(height) * 0.20).rounded()))

        func isSkinPixel(_ idx: Int) -> Bool {
            let o = idx * 4
            let r = Double(bytes[o])
            let g = Double(bytes[o + 1])
            let b = Double(bytes[o + 2])
            guard r > 80.0, g > 35.0, b > 18.0, r > g, r > b, (r - min(g, b)) > 15.0 else {
                return false
            }
            // ITU-R BT.601 YCbCr skin cluster
            let cb = 128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b
            let cr = 128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b
            return cb >= 75.0 && cb <= 135.0 && cr >= 130.0 && cr <= 180.0
        }

        func inOuterMargin(_ x: Int, _ y: Int) -> Bool {
            x < marginX || x >= (width - marginX) || y < marginY || y >= (height - marginY)
        }

        var mask = [Bool](repeating: false, count: total)
        var queue = [Int](repeating: 0, count: total)
        var head = 0
        var tail = 0

        func trySeed(_ x: Int, _ y: Int) {
            let idx = y * width + x
            if !mask[idx] && isSkinPixel(idx) {
                mask[idx] = true
                queue[tail] = idx
                tail += 1
            }
        }

        for x in 0..<width {
            trySeed(x, 0)
            trySeed(x, height - 1)
        }
        for y in 1..<(height - 1) {
            trySeed(0, y)
            trySeed(width - 1, y)
        }

        while head < tail {
            let cur = queue[head]
            head += 1
            let cx = cur % width
            let cy = cur / width
            let neighbors = [(cx - 1, cy), (cx + 1, cy), (cx, cy - 1), (cx, cy + 1)]
            for (nx, ny) in neighbors {
                guard nx >= 0, nx < width, ny >= 0, ny < height, inOuterMargin(nx, ny) else { continue }
                let nIdx = ny * width + nx
                if !mask[nIdx] && isSkinPixel(nIdx) {
                    mask[nIdx] = true
                    queue[tail] = nIdx
                    tail += 1
                }
            }
        }

        guard tail > 0 else { return rgba }

        // 2-pixel halo dilation so soft skin anti-aliased fringes vanish cleanly
        var dilated = mask
        for _ in 0..<2 {
            let prev = dilated
            for y in 0..<height {
                for x in 0..<width where inOuterMargin(x, y) && !prev[y * width + x] {
                    var hit = false
                    for dy in -1...1 {
                        let ny = y + dy
                        if ny < 0 || ny >= height { continue }
                        for dx in -1...1 {
                            let nx = x + dx
                            if nx < 0 || nx >= width { continue }
                            if prev[ny * width + nx] { hit = true; break }
                        }
                        if hit { break }
                    }
                    if hit { dilated[y * width + x] = true }
                }
            }
        }

        // Estimate clean interior paper RGB (85th percentile of non-masked pixels)
        var paperSamples: [(l: Int, r: Double, g: Double, b: Double)] = []
        let step = max(1, total / 2048)
        var sIdx = 0
        while sIdx < total {
            if !dilated[sIdx] {
                let o = sIdx * 4
                let r = Int(bytes[o]); let g = Int(bytes[o + 1]); let b = Int(bytes[o + 2])
                let l = (r * 77 + g * 150 + b * 29) >> 8
                paperSamples.append((l, Double(r), Double(g), Double(b)))
            }
            sIdx += step
        }
        var paperR = 242.0; var paperG = 240.0; var paperB = 236.0
        if !paperSamples.isEmpty {
            paperSamples.sort { $0.l < $1.l }
            let sliceStart = min(paperSamples.count - 1, Int(Double(paperSamples.count) * 0.80))
            let sliceEnd = min(paperSamples.count, Int(Double(paperSamples.count) * 0.95) + 1)
            let sub = paperSamples[sliceStart..<max(sliceStart + 1, sliceEnd)]
            let c = Double(sub.count)
            paperR = sub.reduce(0.0) { $0 + $1.r } / c
            paperG = sub.reduce(0.0) { $0 + $1.g } / c
            paperB = sub.reduce(0.0) { $0 + $1.b } / c
        }

        // Inpaint finger pixels with local non-masked paper boundary + subtle deterministic paper micro-grain
        for y in 0..<height {
            for x in 0..<width where dilated[y * width + x] {
                var locR = paperR; var locG = paperG; var locB = paperB
                // Probe inward perpendicular to closest edge for local paper lighting
                let probeR = max(6, min(width, height) / 8)
                var wSum = 0.0; var sr = 0.0; var sg = 0.0; var sb = 0.0
                for d in stride(from: 2, through: probeR, by: 2) {
                    for (px, py) in [(x + d, y), (x - d, y), (x, y + d), (x, y - d)] {
                        guard px >= 0, px < width, py >= 0, py < height else { continue }
                        let pIdx = py * width + px
                        if !dilated[pIdx] {
                            let po = pIdx * 4
                            let pr = Double(bytes[po]); let pg = Double(bytes[po + 1]); let pb = Double(bytes[po + 2])
                            let pl = pr * 0.299 + pg * 0.587 + pb * 0.114
                            if pl >= (paperR * 0.299 + paperG * 0.587 + paperB * 0.114) * 0.65 {
                                let w = 1.0 / Double(d)
                                sr += pr * w; sg += pg * w; sb += pb * w
                                wSum += w
                            }
                        }
                    }
                }
                if wSum > 0 {
                    locR = sr / wSum; locG = sg / wSum; locB = sb / wSum
                }
                let hash = ((x &* 73856093) ^ (y &* 19349663)) & 0xFF
                let grain = (Double(hash) / 255.0 - 0.5) * 3.0
                let o = (y * width + x) * 4
                bytes[o] = UInt8(max(0.0, min(255.0, (locR + grain).rounded())))
                bytes[o + 1] = UInt8(max(0.0, min(255.0, (locG + grain).rounded())))
                bytes[o + 2] = UInt8(max(0.0, min(255.0, (locB + grain).rounded())))
                bytes[o + 3] = 255
            }
        }
        return Data(bytes)
    }

    /// Detects 2-column magazine/academic layouts and reorders lines into natural reading order (header -> left col -> right col -> footer).
    public static func detectTwoColumnLayout(lines: [OcrLineBox]) -> TwoColumnLayoutAnalysis {
        let valid = lines.filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        guard valid.count >= 6 else {
            return TwoColumnLayoutAnalysis(isTwoColumn: false, gutterX: 0.5, orderedLines: valid)
        }

        let minL = valid.map(\.left).min() ?? 0.0
        let maxR = valid.map(\.right).max() ?? 1.0
        let spanW = max(0.2, maxR - minL)

        // Search candidate vertical gutter in [38% .. 62%] of content width
        var bestGutter = minL + spanW * 0.5
        var bestCrossings = Int.max
        var bestSplitCounts = (left: 0, right: 0)

        for step in 0...12 {
            let gx = minL + spanW * (0.38 + Double(step) * 0.02)
            var leftCnt = 0
            var rightCnt = 0
            var crossCnt = 0
            for b in valid {
                if b.right <= gx + 0.015 {
                    leftCnt += 1
                } else if b.left >= gx - 0.015 {
                    rightCnt += 1
                } else {
                    crossCnt += 1
                }
            }
            if leftCnt >= 3 && rightCnt >= 3 && crossCnt < bestCrossings {
                bestCrossings = crossCnt
                bestGutter = gx
                bestSplitCounts = (leftCnt, rightCnt)
            }
        }

        let total = valid.count
        guard bestSplitCounts.left >= 3,
              bestSplitCounts.right >= 3,
              Double(bestCrossings) <= Double(total) * 0.25 else {
            return TwoColumnLayoutAnalysis(isTwoColumn: false, gutterX: 0.5, orderedLines: valid)
        }

        var colBoxes: [OcrLineBox] = []
        var spanningBoxes: [OcrLineBox] = []
        for b in valid {
            if b.right <= bestGutter + 0.015 || b.left >= bestGutter - 0.015 {
                colBoxes.append(b)
            } else {
                spanningBoxes.append(b)
            }
        }
        let colTop = colBoxes.map(\.top).min() ?? 0.0
        let colBottom = colBoxes.map(\.bottom).max() ?? 1.0

        let topHeaders = spanningBoxes.filter { (($0.top + $0.bottom) * 0.5) <= colTop + 0.06 }
            .sorted { $0.top < $1.top }
        let bottomFooters = spanningBoxes.filter { (($0.top + $0.bottom) * 0.5) > colTop + 0.06 && (($0.top + $0.bottom) * 0.5) >= colBottom - 0.06 }
            .sorted { $0.top < $1.top }
        let midSpans = spanningBoxes.filter { !topHeaders.contains($0) && !bottomFooters.contains($0) }
            .sorted { $0.top < $1.top }

        // If there are middle spanning paragraphs cutting across the columns, reject 2-column classification
        if midSpans.count > 1 {
            return TwoColumnLayoutAnalysis(isTwoColumn: false, gutterX: 0.5, orderedLines: valid)
        }

        let leftCol = colBoxes.filter { $0.right <= bestGutter + 0.015 }
            .sorted { abs($0.top - $1.top) < 0.008 ? $0.left < $1.left : $0.top < $1.top }
        let rightCol = colBoxes.filter { $0.right > bestGutter + 0.015 }
            .sorted { abs($0.top - $1.top) < 0.008 ? $0.left < $1.left : $0.top < $1.top }

        let ordered = topHeaders + leftCol + midSpans + rightCol + bottomFooters
        return TwoColumnLayoutAnalysis(isTwoColumn: true, gutterX: bestGutter, orderedLines: ordered)
    }
}

// MARK: - 3. Pure-Swift Stored + RFC 1951 DEFLATE ZIP Reader & Reverse Office (.docx/.xlsx/.pptx) Parser

public enum MinimalZipReader {

    public static func unpackArchive(_ data: Data) -> [String: Data] {
        let bytes = [UInt8](data)
        guard bytes.count >= 30 else { return [:] }

        func readU16(_ pos: Int) -> Int {
            guard pos + 2 <= bytes.count else { return 0 }
            return Int(bytes[pos]) | (Int(bytes[pos + 1]) << 8)
        }

        func readU32(_ pos: Int) -> Int {
            guard pos + 4 <= bytes.count else { return 0 }
            let v = UInt32(bytes[pos])
                | (UInt32(bytes[pos + 1]) << 8)
                | (UInt32(bytes[pos + 2]) << 16)
                | (UInt32(bytes[pos + 3]) << 24)
            return Int(v)
        }

        var entries: [String: Data] = [:]

        // Prefer Central Directory Record (0x06054b50) so data-descriptor ZIPs from Office/macOS unpack reliably
        var eocdPos: Int? = nil
        let minSearch = max(0, bytes.count - 65_557)
        var scan = bytes.count - 22
        while scan >= minSearch {
            if bytes[scan] == 0x50 && bytes[scan + 1] == 0x4B && bytes[scan + 2] == 0x05 && bytes[scan + 3] == 0x06 {
                eocdPos = scan
                break
            }
            scan -= 1
        }

        if let eocd = eocdPos {
            let totalEntries = readU16(eocd + 10)
            let cdOffset = readU32(eocd + 16)
            var cdPos = cdOffset
            for _ in 0..<totalEntries {
                guard cdPos + 46 <= bytes.count else { break }
                let sig = readU32(cdPos)
                guard sig == 0x0201_4B50 else { break }
                let method = readU16(cdPos + 10)
                let compSize = readU32(cdPos + 20)
                let uncompSize = readU32(cdPos + 24)
                let nameLen = readU16(cdPos + 28)
                let extraLen = readU16(cdPos + 30)
                let commentLen = readU16(cdPos + 32)
                let localHeaderOff = readU32(cdPos + 42)

                let nameStart = cdPos + 46
                guard nameStart + nameLen <= bytes.count else { break }
                let rawPath = String(bytes: bytes[nameStart..<(nameStart + nameLen)], encoding: .utf8) ?? ""
                let cleanPath = rawPath.replacingOccurrences(of: "\\", with: "/").trimmingCharacters(in: CharacterSet(charactersIn: "/"))

                if !cleanPath.isEmpty && !cleanPath.contains("..") && localHeaderOff + 30 <= bytes.count && readU32(localHeaderOff) == 0x0403_4B50 {
                    let locNameLen = readU16(localHeaderOff + 26)
                    let locExtraLen = readU16(localHeaderOff + 28)
                    let dataStart = localHeaderOff + 30 + locNameLen + locExtraLen
                    let dataEnd = dataStart + compSize
                    if compSize >= 0 && dataEnd <= bytes.count && uncompSize <= 64 * 1024 * 1024 {
                        if method == 0 {
                            entries[cleanPath] = Data(bytes[dataStart..<dataEnd])
                        } else if method == 8 {
                            if let inflated = inflateRawDeflate(bytes, start: dataStart, end: dataEnd, expectedSize: uncompSize) {
                                entries[cleanPath] = inflated
                            }
                        }
                    }
                }
                cdPos = nameStart + nameLen + extraLen + commentLen
            }
            if !entries.isEmpty {
                return entries
            }
        }

        // Fallback sequential Local File Header walk
        var offset = 0
        while offset + 30 <= bytes.count {
            guard readU32(offset) == 0x0403_4B50 else { break }
            let method = readU16(offset + 8)
            let compSize = readU32(offset + 18)
            let uncompSize = readU32(offset + 22)
            let nameLen = readU16(offset + 26)
            let extraLen = readU16(offset + 28)
            let nameStart = offset + 30
            let dataStart = nameStart + nameLen + extraLen
            let dataEnd = dataStart + compSize
            guard compSize >= 0, nameStart + nameLen <= bytes.count, dataEnd <= bytes.count else { break }
            let path = (String(bytes: bytes[nameStart..<(nameStart + nameLen)], encoding: .utf8) ?? "")
                .replacingOccurrences(of: "\\", with: "/")
                .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            if !path.isEmpty && !path.contains("..") && uncompSize <= 64 * 1024 * 1024 {
                if method == 0 {
                    entries[path] = Data(bytes[dataStart..<dataEnd])
                } else if method == 8, let inflated = inflateRawDeflate(bytes, start: dataStart, end: dataEnd, expectedSize: uncompSize) {
                    entries[path] = inflated
                }
            }
            offset = dataEnd
        }
        return entries
    }

    // MARK: Pure-Swift RFC 1951 Raw DEFLATE Decompressor (Zero C/External Dependencies)

    private struct BitReader {
        let bytes: [UInt8]
        let end: Int
        var bytePos: Int
        var bitPos: Int = 0

        mutating func readBit() -> Int? {
            guard bytePos < end else { return nil }
            let bit = Int((bytes[bytePos] >> bitPos) & 1)
            bitPos += 1
            if bitPos == 8 {
                bitPos = 0
                bytePos += 1
            }
            return bit
        }

        mutating func readBits(_ count: Int) -> Int? {
            if count == 0 { return 0 }
            var val = 0
            for i in 0..<count {
                guard let b = readBit() else { return nil }
                val |= (b << i)
            }
            return val
        }

        mutating func alignToByte() {
            if bitPos != 0 {
                bitPos = 0
                bytePos += 1
            }
        }
    }

    private struct HuffmanTree {
        // Binary trie stored in flat arrays: left/right >= 0 is child node index; < -1 is -(symbol + 2)
        var left: [Int] = [-1]
        var right: [Int] = [-1]

        init(lengths: [Int]) {
            var maxBits = 0
            for l in lengths where l > maxBits { maxBits = l }
            guard maxBits > 0, maxBits <= 15 else { return }

            var blCount = [Int](repeating: 0, count: maxBits + 1)
            for l in lengths where l > 0 { blCount[l] += 1 }

            var nextCode = [Int](repeating: 0, count: maxBits + 1)
            var code = 0
            for bits in 1...maxBits {
                code = (code + blCount[bits - 1]) << 1
                nextCode[bits] = code
            }

            for (symbol, len) in lengths.enumerated() where len > 0 {
                let symCode = nextCode[len]
                nextCode[len] += 1
                var node = 0
                for bitIdx in stride(from: len - 1, through: 0, by: -1) {
                    let bit = (symCode >> bitIdx) & 1
                    if bitIdx == 0 {
                        if bit == 0 { left[node] = -(symbol + 2) }
                        else { right[node] = -(symbol + 2) }
                    } else {
                        if bit == 0 {
                            if left[node] == -1 {
                                let nextNode = left.count
                                left.append(-1); right.append(-1)
                                left[node] = nextNode
                            }
                            node = left[node]
                        } else {
                            if right[node] == -1 {
                                let nextNode = left.count
                                left.append(-1); right.append(-1)
                                right[node] = nextNode
                            }
                            node = right[node]
                        }
                        if node < 0 { break }
                    }
                }
            }
        }

        func decode(_ reader: inout BitReader) -> Int? {
            var node = 0
            while node >= 0 {
                guard let b = reader.readBit() else { return nil }
                let next = b == 0 ? left[node] : right[node]
                if next == -1 { return nil }
                if next < -1 { return -(next + 2) }
                node = next
            }
            return nil
        }
    }

    private static let lengthBase: [Int] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31,
        35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258
    ]
    private static let lengthExtra: [Int] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2,
        3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0
    ]
    private static let distBase: [Int] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193,
        257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577
    ]
    private static let distExtra: [Int] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6,
        7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13
    ]
    private static let clOrder: [Int] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]

    public static func inflateRawDeflate(_ bytes: [UInt8], start: Int, end: Int, expectedSize: Int = 0) -> Data? {
        guard start >= 0, end <= bytes.count, start <= end else { return nil }
        var reader = BitReader(bytes: bytes, end: end, bytePos: start)
        var out: [UInt8] = []
        if expectedSize > 0 && expectedSize <= 64 * 1024 * 1024 {
            out.reserveCapacity(expectedSize)
        }
        let maxOutBytes = 64 * 1024 * 1024

        var isFinal = false
        while !isFinal {
            guard let bfinal = reader.readBit(), let btype = reader.readBits(2) else { return nil }
            isFinal = (bfinal == 1)

            if btype == 0 {
                reader.alignToByte()
                guard reader.bytePos + 4 <= end else { return nil }
                let len = Int(bytes[reader.bytePos]) | (Int(bytes[reader.bytePos + 1]) << 8)
                let nlen = Int(bytes[reader.bytePos + 2]) | (Int(bytes[reader.bytePos + 3]) << 8)
                guard (len ^ 0xFFFF) == nlen else { return nil }
                reader.bytePos += 4
                guard reader.bytePos + len <= end, out.count + len <= maxOutBytes else { return nil }
                out.append(contentsOf: bytes[reader.bytePos..<(reader.bytePos + len)])
                reader.bytePos += len
            } else if btype == 1 || btype == 2 {
                let litTree: HuffmanTree
                let distTree: HuffmanTree
                if btype == 1 {
                    var litLens = [Int](repeating: 8, count: 288)
                    for i in 144...255 { litLens[i] = 9 }
                    for i in 256...279 { litLens[i] = 7 }
                    litTree = HuffmanTree(lengths: litLens)
                    distTree = HuffmanTree(lengths: [Int](repeating: 5, count: 32))
                } else {
                    guard let hlitRaw = reader.readBits(5),
                          let hdistRaw = reader.readBits(5),
                          let hclenRaw = reader.readBits(4) else { return nil }
                    let hlit = hlitRaw + 257
                    let hdist = hdistRaw + 1
                    let hclen = hclenRaw + 4
                    var clLengths = [Int](repeating: 0, count: 19)
                    for i in 0..<hclen {
                        guard let v = reader.readBits(3) else { return nil }
                        clLengths[clOrder[i]] = v
                    }
                    let clTree = HuffmanTree(lengths: clLengths)
                    var combined: [Int] = []
                    combined.reserveCapacity(hlit + hdist)
                    while combined.count < hlit + hdist {
                        guard let sym = clTree.decode(&reader) else { return nil }
                        if sym <= 15 {
                            combined.append(sym)
                        } else if sym == 16 {
                            guard let prev = combined.last, let extra = reader.readBits(2) else { return nil }
                            combined.append(contentsOf: repeatElement(prev, count: 3 + extra))
                        } else if sym == 17 {
                            guard let extra = reader.readBits(3) else { return nil }
                            combined.append(contentsOf: repeatElement(0, count: 3 + extra))
                        } else if sym == 18 {
                            guard let extra = reader.readBits(7) else { return nil }
                            combined.append(contentsOf: repeatElement(0, count: 11 + extra))
                        } else {
                            return nil
                        }
                    }
                    guard combined.count >= hlit + hdist else { return nil }
                    litTree = HuffmanTree(lengths: Array(combined[0..<hlit]))
                    distTree = HuffmanTree(lengths: Array(combined[hlit..<(hlit + hdist)]))
                }

                while true {
                    guard let sym = litTree.decode(&reader) else { return nil }
                    if sym < 256 {
                        guard out.count < maxOutBytes else { return nil }
                        out.append(UInt8(sym))
                    } else if sym == 256 {
                        break
                    } else {
                        let lenIdx = sym - 257
                        guard lenIdx >= 0, lenIdx < lengthBase.count,
                              let lenEx = reader.readBits(lengthExtra[lenIdx]),
                              let distSym = distTree.decode(&reader),
                              distSym >= 0, distSym < distBase.count,
                              let distEx = reader.readBits(distExtra[distSym]) else { return nil }
                        let matchLen = lengthBase[lenIdx] + lenEx
                        let distance = distBase[distSym] + distEx
                        guard distance > 0, distance <= out.count, out.count + matchLen <= maxOutBytes else { return nil }
                        let copyStart = out.count - distance
                        for i in 0..<matchLen {
                            out.append(out[copyStart + i])
                        }
                    }
                }
            } else {
                return nil
            }
        }
        return Data(out)
    }
}

// MARK: - Reverse Office (.docx / .xlsx / .pptx) Document Parser

public enum ParsedOfficeFormat: String, Codable, Equatable, Sendable {
    case docx
    case xlsx
    case pptx
}

public enum ParsedDocxBlock: Equatable, Sendable {
    case heading(level: Int, text: String)
    case paragraph(text: String, bold: Bool)
    case formula(text: String)
    case table(RecognizedTable)
    case image(Data)
}

public struct ParsedXlsxSheet: Equatable, Sendable {
    public let name: String
    public let table: RecognizedTable

    public init(name: String, table: RecognizedTable) {
        self.name = name
        self.table = table
    }
}

public struct ParsedPptxTextBox: Equatable, Sendable {
    public let text: String
    public let normX: Double
    public let normY: Double
    public let normW: Double
    public let normH: Double
    public let fontPt: Double
    public let bold: Bool

    public init(text: String, normX: Double, normY: Double, normW: Double, normH: Double, fontPt: Double, bold: Bool) {
        self.text = text
        self.normX = normX
        self.normY = normY
        self.normW = normW
        self.normH = normH
        self.fontPt = fontPt
        self.bold = bold
    }
}

public struct ParsedPptxSlide: Equatable, Sendable {
    public let index: Int
    public let backgroundImageData: Data?
    public let textBoxes: [ParsedPptxTextBox]

    public init(index: Int, backgroundImageData: Data?, textBoxes: [ParsedPptxTextBox]) {
        self.index = index
        self.backgroundImageData = backgroundImageData
        self.textBoxes = textBoxes
    }
}

public struct ParsedOfficeDocument: Equatable, Sendable {
    public let format: ParsedOfficeFormat
    public let title: String
    public let columnCount: Int
    public let docxBlocks: [ParsedDocxBlock]
    public let xlsxSheets: [ParsedXlsxSheet]
    public let pptxSlides: [ParsedPptxSlide]

    public init(
        format: ParsedOfficeFormat,
        title: String,
        columnCount: Int = 1,
        docxBlocks: [ParsedDocxBlock] = [],
        xlsxSheets: [ParsedXlsxSheet] = [],
        pptxSlides: [ParsedPptxSlide] = []
    ) {
        self.format = format
        self.title = title
        self.columnCount = columnCount
        self.docxBlocks = docxBlocks
        self.xlsxSheets = xlsxSheets
        self.pptxSlides = pptxSlides
    }
}

public enum OfficeOpenXmlParser {

    public static func parseOfficeArchive(
        data: Data,
        fileExtension: String = "",
        fallbackTitle: String = "办公文档"
    ) -> Result<ParsedOfficeDocument, CloudDriveApiError> {
        let entries = MinimalZipReader.unpackArchive(data)
        guard !entries.isEmpty else {
            return .failure(CloudDriveApiError(code: "INVALID_ARCHIVE", message: "无法解压所选文档，请确认为标准 .docx / .xlsx / .pptx 格式"))
        }

        let ext = fileExtension.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". "))
        let format: ParsedOfficeFormat
        if ext == "docx" || entries["word/document.xml"] != nil {
            format = .docx
        } else if ext == "xlsx" || entries["xl/workbook.xml"] != nil {
            format = .xlsx
        } else if ext == "pptx" || entries["ppt/presentation.xml"] != nil {
            format = .pptx
        } else {
            return .failure(CloudDriveApiError(code: "UNSUPPORTED_OFFICE", message: "未能识别该办公文档结构，请选择 .docx / .xlsx / .pptx 文件"))
        }

        switch format {
        case .docx:
            return parseDocxEntries(entries, fallbackTitle: fallbackTitle)
        case .xlsx:
            return parseXlsxEntries(entries, fallbackTitle: fallbackTitle)
        case .pptx:
            return parsePptxEntries(entries, fallbackTitle: fallbackTitle)
        }
    }

    private static func safeMakeXmlParser(_ data: Data) -> XMLParser? {
        guard data.count <= 16 * 1024 * 1024 else { return nil }
        let prefixStr = String(decoding: data.prefix(2048), as: UTF8.self).uppercased()
        if prefixStr.contains("<!DOCTYPE") || prefixStr.contains("<!ENTITY") {
            return nil
        }
        let p = XMLParser(data: data)
        p.shouldProcessNamespaces = false
        p.shouldResolveExternalEntities = false
        return p
    }

    private static func parseRelsMap(_ data: Data?) -> [String: String] {
        guard let data, let parser = safeMakeXmlParser(data) else { return [:] }
        let del = RelsXmlDelegate()
        parser.delegate = del
        _ = parser.parse()
        return del.map
    }

    private final class RelsXmlDelegate: NSObject, XMLParserDelegate {
        var map: [String: String] = [:]
        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            if localTag(elementName) == "relationship",
               let rId = attributeDict["Id"],
               let target = attributeDict["Target"] {
                map[rId] = target
            }
        }
    }

    fileprivate static func localTag(_ raw: String) -> String {
        if let idx = raw.lastIndex(of: ":") {
            return String(raw[raw.index(after: idx)...]).lowercased()
        }
        return raw.lowercased()
    }

    fileprivate static func attrValue(_ dict: [String: String], localName: String) -> String? {
        if let exact = dict[localName] { return exact }
        for (k, v) in dict where localTag(k) == localName.lowercased() {
            return v
        }
        return nil
    }

    // MARK: DOCX Parser

    private static func parseDocxEntries(
        _ entries: [String: Data],
        fallbackTitle: String
    ) -> Result<ParsedOfficeDocument, CloudDriveApiError> {
        guard let docXmlData = entries["word/document.xml"],
              let parser = safeMakeXmlParser(docXmlData) else {
            return .failure(CloudDriveApiError(code: "INVALID_DOCX", message: "Word 文档缺少正文内容"))
        }
        let rels = parseRelsMap(entries["word/_rels/document.xml.rels"])
        let delegate = DocxBodyXmlDelegate(rels: rels, entries: entries)
        parser.delegate = delegate
        guard parser.parse() else {
            return .failure(CloudDriveApiError(code: "PARSE_DOCX_FAILED", message: "解析 Word 正文结构失败"))
        }
        return .success(ParsedOfficeDocument(
            format: .docx,
            title: fallbackTitle,
            columnCount: max(1, delegate.columnCount),
            docxBlocks: delegate.blocks
        ))
    }

    private final class DocxBodyXmlDelegate: NSObject, XMLParserDelegate {
        let rels: [String: String]
        let entries: [String: Data]
        var blocks: [ParsedDocxBlock] = []
        var columnCount: Int = 1

        private var inTable = false
        private var tableRows: [[String]] = []
        private var tableSpans: [TableMergedSpan] = []
        private var curRowCells: [String] = []
        private var curRowMeta: [(colSpan: Int, vMergeState: String)] = []
        private var allRowMeta: [[(colSpan: Int, vMergeState: String)]] = []
        private var inCell = false
        private var cellText = ""
        private var curCellColSpan = 1
        private var curCellVMerge = ""

        private var inPara = false
        private var paraText = ""
        private var paraBold = false
        private var paraSzHalfPt = 22
        private var paraStyle = ""
        private var inMath = false
        private var mathBuffer = ""
        private var capturingText = false

        init(rels: [String: String], entries: [String: Data]) {
            self.rels = rels
            self.entries = entries
        }

        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            switch tag {
            case "tbl":
                inTable = true
                tableRows = []
                tableSpans = []
                allRowMeta = []
            case "tr" where inTable:
                curRowCells = []
                curRowMeta = []
            case "tc" where inTable:
                inCell = true
                cellText = ""
                curCellColSpan = 1
                curCellVMerge = ""
            case "gridspan" where inCell:
                if let v = OfficeOpenXmlParser.attrValue(attributeDict, localName: "val"), let n = Int(v), n > 1 {
                    curCellColSpan = n
                }
            case "vmerge" where inCell:
                let v = OfficeOpenXmlParser.attrValue(attributeDict, localName: "val") ?? "continue"
                curCellVMerge = v == "restart" ? "restart" : "continue"
            case "p" where !inTable:
                inPara = true
                paraText = ""
                paraBold = false
                paraSzHalfPt = 22
                paraStyle = ""
            case "pstyle" where inPara:
                paraStyle = OfficeOpenXmlParser.attrValue(attributeDict, localName: "val") ?? ""
            case "b" where inPara:
                paraBold = true
            case "sz" where inPara:
                if let v = OfficeOpenXmlParser.attrValue(attributeDict, localName: "val"), let n = Int(v) {
                    paraSzHalfPt = n
                }
            case "omathpara", "omath":
                if !inMath {
                    inMath = true
                    mathBuffer = ""
                }
            case "t":
                capturingText = true
            case "blip":
                if let embedId = OfficeOpenXmlParser.attrValue(attributeDict, localName: "embed"),
                   let target = rels[embedId] {
                    let cleanTarget = target.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                    let fullKey = cleanTarget.hasPrefix("word/") ? cleanTarget : "word/\(cleanTarget)"
                    if let imgData = entries[fullKey], !imgData.isEmpty {
                        blocks.append(.image(imgData))
                    }
                }
            case "cols":
                if let numStr = OfficeOpenXmlParser.attrValue(attributeDict, localName: "num"),
                   let n = Int(numStr), n >= 2 {
                    columnCount = min(4, n)
                }
            default:
                break
            }
        }

        func parser(_ parser: XMLParser, foundCharacters string: String) {
            guard capturingText else { return }
            if inCell {
                cellText += string
            } else if inMath {
                mathBuffer += string
            } else if inPara {
                paraText += string
            }
        }

        func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName qName: String?) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            switch tag {
            case "t":
                capturingText = false
            case "p" where inCell:
                if !cellText.isEmpty && !cellText.hasSuffix("\n") {
                    cellText += " "
                }
            case "tc" where inTable:
                inCell = false
                let clean = cellText.trimmingCharacters(in: .whitespacesAndNewlines)
                curRowCells.append(clean)
                curRowMeta.append((curCellColSpan, curCellVMerge))
                if curCellColSpan > 1 {
                    for _ in 1..<curCellColSpan {
                        curRowCells.append("")
                        curRowMeta.append((0, "covered_h"))
                    }
                }
            case "tr" where inTable:
                if !curRowCells.isEmpty {
                    tableRows.append(curRowCells)
                    allRowMeta.append(curRowMeta)
                }
            case "tbl":
                inTable = false
                let maxCols = tableRows.map(\.count).max() ?? 0
                if !tableRows.isEmpty && maxCols > 0 {
                    // Reconstruct horizontal and vertical merged spans
                    for (rIdx, rMeta) in allRowMeta.enumerated() {
                        for (cIdx, meta) in rMeta.enumerated() where meta.colSpan >= 1 {
                            var rSpan = 1
                            if meta.vMergeState == "restart" {
                                var nr = rIdx + 1
                                while nr < allRowMeta.count && cIdx < allRowMeta[nr].count && allRowMeta[nr][cIdx].vMergeState == "continue" {
                                    rSpan += 1
                                    nr += 1
                                }
                            }
                            if meta.vMergeState != "continue" && (meta.colSpan > 1 || rSpan > 1) {
                                tableSpans.append(TableMergedSpan(startRow: rIdx, startCol: cIdx, rowSpan: rSpan, colSpan: meta.colSpan))
                            }
                        }
                    }
                    blocks.append(.table(RecognizedTable(rows: tableRows, columnCount: maxCols, mergedSpans: tableSpans)))
                }
            case "omathpara":
                if inMath {
                    inMath = false
                    let expr = mathBuffer.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !expr.isEmpty {
                        blocks.append(.formula(text: expr))
                    }
                }
            case "p" where !inTable:
                if inMath {
                    inMath = false
                    let expr = mathBuffer.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !expr.isEmpty {
                        blocks.append(.formula(text: expr))
                    }
                }
                inPara = false
                let trimmed = paraText.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty {
                    let lowStyle = paraStyle.lowercased()
                    if paraSzHalfPt >= 30 || lowStyle.contains("heading1") || lowStyle == "1" {
                        blocks.append(.heading(level: 1, text: trimmed))
                    } else if paraSzHalfPt >= 25 || lowStyle.contains("heading2") || lowStyle == "2" {
                        blocks.append(.heading(level: 2, text: trimmed))
                    } else {
                        blocks.append(.paragraph(text: trimmed, bold: paraBold))
                    }
                }
            default:
                break
            }
        }
    }

    // MARK: XLSX Parser

    private static func parseXlsxEntries(
        _ entries: [String: Data],
        fallbackTitle: String
    ) -> Result<ParsedOfficeDocument, CloudDriveApiError> {
        var sharedStrings: [String] = []
        if let sstData = entries["xl/sharedStrings.xml"], let sstParser = safeMakeXmlParser(sstData) {
            let sstDel = XlsxSharedStringsDelegate()
            sstParser.delegate = sstDel
            _ = sstParser.parse()
            sharedStrings = sstDel.strings
        }

        let wbRels = parseRelsMap(entries["xl/_rels/workbook.xml.rels"])
        var sheetDescriptors: [(name: String, path: String)] = []
        if let wbData = entries["xl/workbook.xml"], let wbParser = safeMakeXmlParser(wbData) {
            let wbDel = XlsxWorkbookDelegate(rels: wbRels)
            wbParser.delegate = wbDel
            _ = wbParser.parse()
            sheetDescriptors = wbDel.sheets
        }
        if sheetDescriptors.isEmpty {
            let sheetKeys = entries.keys.filter { $0.hasPrefix("xl/worksheets/sheet") && $0.hasSuffix(".xml") }.sorted()
            for (idx, k) in sheetKeys.enumerated() {
                sheetDescriptors.append(("工作表 \(idx + 1)", k))
            }
        }

        var parsedSheets: [ParsedXlsxSheet] = []
        for desc in sheetDescriptors {
            guard let xmlData = entries[desc.path], let parser = safeMakeXmlParser(xmlData) else { continue }
            let del = XlsxWorksheetDelegate(sharedStrings: sharedStrings)
            parser.delegate = del
            if parser.parse() {
                parsedSheets.append(ParsedXlsxSheet(name: desc.name, table: del.buildTable()))
            }
        }
        guard !parsedSheets.isEmpty else {
            return .failure(CloudDriveApiError(code: "EMPTY_XLSX", message: "Excel 工作簿中未读取到有效工作表"))
        }
        return .success(ParsedOfficeDocument(
            format: .xlsx,
            title: fallbackTitle,
            xlsxSheets: parsedSheets
        ))
    }

    private final class XlsxSharedStringsDelegate: NSObject, XMLParserDelegate {
        var strings: [String] = []
        private var inSi = false
        private var inT = false
        private var buf = ""

        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            if tag == "si" { inSi = true; buf = "" }
            else if tag == "t" && inSi { inT = true }
        }
        func parser(_ parser: XMLParser, foundCharacters string: String) {
            if inT { buf += string }
        }
        func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName qName: String?) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            if tag == "t" { inT = false }
            else if tag == "si" { inSi = false; strings.append(buf) }
        }
    }

    private final class XlsxWorkbookDelegate: NSObject, XMLParserDelegate {
        let rels: [String: String]
        var sheets: [(name: String, path: String)] = []

        init(rels: [String: String]) { self.rels = rels }

        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            guard OfficeOpenXmlParser.localTag(elementName) == "sheet" else { return }
            let name = OfficeOpenXmlParser.attrValue(attributeDict, localName: "name") ?? "Sheet"
            let rId = OfficeOpenXmlParser.attrValue(attributeDict, localName: "id") ?? ""
            if let target = rels[rId] {
                let clean = target.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                let full = clean.hasPrefix("xl/") ? clean : "xl/\(clean)"
                sheets.append((name, full))
            }
        }
    }

    private final class XlsxWorksheetDelegate: NSObject, XMLParserDelegate {
        let sharedStrings: [String]
        private var cellsByCoord: [Int: [Int: String]] = [:]
        private var maxRow = -1
        private var maxCol = -1
        private var curRowIdx = 0
        private var curColIdx = 0
        private var curCellType = ""
        private var capturing = false
        private var valBuf = ""
        private var mergedSpans: [TableMergedSpan] = []

        init(sharedStrings: [String]) { self.sharedStrings = sharedStrings }

        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            switch tag {
            case "row":
                if let rStr = OfficeOpenXmlParser.attrValue(attributeDict, localName: "r"), let r = Int(rStr), r >= 1 {
                    curRowIdx = r - 1
                }
                curColIdx = 0
            case "c":
                curCellType = OfficeOpenXmlParser.attrValue(attributeDict, localName: "t") ?? ""
                if let ref = OfficeOpenXmlParser.attrValue(attributeDict, localName: "r"),
                   let (r, c) = OfficeOpenXmlParser.parseCellRef(ref) {
                    curRowIdx = r
                    curColIdx = c
                }
                valBuf = ""
            case "v", "t":
                capturing = true
            case "mergecell":
                if let ref = OfficeOpenXmlParser.attrValue(attributeDict, localName: "ref") {
                    let parts = ref.split(separator: ":").map(String.init)
                    if parts.count == 2,
                       let (r0, c0) = OfficeOpenXmlParser.parseCellRef(parts[0]),
                       let (r1, c1) = OfficeOpenXmlParser.parseCellRef(parts[1]) {
                        let rs = max(1, r1 - r0 + 1)
                        let cs = max(1, c1 - c0 + 1)
                        mergedSpans.append(TableMergedSpan(startRow: r0, startCol: c0, rowSpan: rs, colSpan: cs))
                    }
                }
            default:
                break
            }
        }

        func parser(_ parser: XMLParser, foundCharacters string: String) {
            if capturing { valBuf += string }
        }

        func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName qName: String?) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            if tag == "v" || tag == "t" {
                capturing = false
            } else if tag == "c" {
                let raw = valBuf.trimmingCharacters(in: .whitespacesAndNewlines)
                let resolved: String
                if curCellType == "s", let sIdx = Int(raw), sIdx >= 0, sIdx < sharedStrings.count {
                    resolved = sharedStrings[sIdx]
                } else {
                    resolved = raw
                }
                if curRowIdx <= 2000 && curColIdx <= 64 {
                    if cellsByCoord[curRowIdx] == nil { cellsByCoord[curRowIdx] = [:] }
                    cellsByCoord[curRowIdx]?[curColIdx] = resolved
                    if !resolved.isEmpty {
                        maxRow = max(maxRow, curRowIdx)
                        maxCol = max(maxCol, curColIdx)
                    }
                }
                curColIdx += 1
            } else if tag == "row" {
                curRowIdx += 1
            }
        }

        func buildTable() -> RecognizedTable {
            guard maxRow >= 0, maxCol >= 0 else {
                return RecognizedTable(rows: [[""]], columnCount: 1)
            }
            let rCount = maxRow + 1
            let cCount = maxCol + 1
            var grid = Array(repeating: Array(repeating: "", count: cCount), count: rCount)
            for (r, rowDict) in cellsByCoord where r < rCount {
                for (c, val) in rowDict where c < cCount {
                    grid[r][c] = val
                }
            }
            return RecognizedTable(rows: grid, columnCount: cCount, mergedSpans: mergedSpans)
        }
    }

    fileprivate static func parseCellRef(_ ref: String) -> (row: Int, col: Int)? {
        var letters = ""
        var digits = ""
        for ch in ref.uppercased() {
            if ch.isASCII && ch.isLetter { letters.append(ch) }
            else if ch.isASCII && ch.isNumber { digits.append(ch) }
        }
        guard !letters.isEmpty, let row1 = Int(digits), row1 >= 1 else { return nil }
        var col1 = 0
        for ch in letters {
            guard let ascii = ch.asciiValue, ascii >= 65 && ascii <= 90 else { return nil }
            col1 = col1 * 26 + Int(ascii - 64)
        }
        return (row1 - 1, col1 - 1)
    }

    // MARK: PPTX Parser

    private static func parsePptxEntries(
        _ entries: [String: Data],
        fallbackTitle: String
    ) -> Result<ParsedOfficeDocument, CloudDriveApiError> {
        var slideWidthEmu: Double = 12_192_000.0
        var slideHeightEmu: Double = 6_858_000.0
        if let presData = entries["ppt/presentation.xml"], let presParser = safeMakeXmlParser(presData) {
            let pDel = PptxPresentationSizeDelegate()
            presParser.delegate = pDel
            _ = presParser.parse()
            if pDel.cx > 100_000 && pDel.cy > 100_000 {
                slideWidthEmu = pDel.cx
                slideHeightEmu = pDel.cy
            }
        }

        let slidePaths = entries.keys.filter { $0.hasPrefix("ppt/slides/slide") && $0.hasSuffix(".xml") }
            .sorted { PhotoViewerAlgorithms.compareNaturalNames($0, $1) == .orderedAscending }
        guard !slidePaths.isEmpty else {
            return .failure(CloudDriveApiError(code: "EMPTY_PPTX", message: "演示文稿中未找到幻灯片页面"))
        }

        var slides: [ParsedPptxSlide] = []
        for (idx, spath) in slidePaths.enumerated() {
            guard let sData = entries[spath], let sParser = safeMakeXmlParser(sData) else { continue }
            let slideName = (spath as NSString).lastPathComponent
            let relsPath = "ppt/slides/_rels/\(slideName).rels"
            let rels = parseRelsMap(entries[relsPath])
            let del = PptxSlideXmlDelegate(slideW: slideWidthEmu, slideH: slideHeightEmu, rels: rels, entries: entries)
            sParser.delegate = del
            if sParser.parse() {
                slides.append(ParsedPptxSlide(index: idx, backgroundImageData: del.bgImageData, textBoxes: del.boxes))
            }
        }
        return .success(ParsedOfficeDocument(
            format: .pptx,
            title: fallbackTitle,
            pptxSlides: slides
        ))
    }

    private final class PptxPresentationSizeDelegate: NSObject, XMLParserDelegate {
        var cx: Double = 0
        var cy: Double = 0
        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            if OfficeOpenXmlParser.localTag(elementName) == "sldsz" {
                if let xStr = OfficeOpenXmlParser.attrValue(attributeDict, localName: "cx"), let xv = Double(xStr) { cx = xv }
                if let yStr = OfficeOpenXmlParser.attrValue(attributeDict, localName: "cy"), let yv = Double(yStr) { cy = yv }
            }
        }
    }

    private final class PptxSlideXmlDelegate: NSObject, XMLParserDelegate {
        let slideW: Double
        let slideH: Double
        let rels: [String: String]
        let entries: [String: Data]
        var bgImageData: Data? = nil
        var boxes: [ParsedPptxTextBox] = []

        private var inSp = false
        private var offX: Double = 0
        private var offY: Double = 0
        private var extW: Double = 0
        private var extH: Double = 0
        private var lines: [String] = []
        private var curPara = ""
        private var fontPt: Double = 16.0
        private var bold = false
        private var inText = false

        init(slideW: Double, slideH: Double, rels: [String: String], entries: [String: Data]) {
            self.slideW = max(1, slideW)
            self.slideH = max(1, slideH)
            self.rels = rels
            self.entries = entries
        }

        func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            switch tag {
            case "sp":
                inSp = true
                offX = 0.06 * slideW; offY = 0.08 * slideH
                extW = 0.88 * slideW; extH = 0.14 * slideH
                lines = []; curPara = ""; fontPt = 16.0; bold = false
            case "off" where inSp:
                if let xs = OfficeOpenXmlParser.attrValue(attributeDict, localName: "x"), let xv = Double(xs) { offX = xv }
                if let ys = OfficeOpenXmlParser.attrValue(attributeDict, localName: "y"), let yv = Double(ys) { offY = yv }
            case "ext" where inSp:
                if let ws = OfficeOpenXmlParser.attrValue(attributeDict, localName: "cx"), let wv = Double(ws), wv > 0 { extW = wv }
                if let hs = OfficeOpenXmlParser.attrValue(attributeDict, localName: "cy"), let hv = Double(hs), hv > 0 { extH = hv }
            case "rpr" where inSp:
                if let szStr = OfficeOpenXmlParser.attrValue(attributeDict, localName: "sz"), let szVal = Double(szStr), szVal > 0 {
                    fontPt = max(8.0, min(60.0, szVal / 100.0))
                }
                if OfficeOpenXmlParser.attrValue(attributeDict, localName: "b") == "1" {
                    bold = true
                }
            case "p" where inSp:
                curPara = ""
            case "t" where inSp:
                inText = true
            case "blip":
                if bgImageData == nil,
                   let rId = OfficeOpenXmlParser.attrValue(attributeDict, localName: "embed"),
                   let target = rels[rId] {
                    let clean = target.replacingOccurrences(of: "../", with: "ppt/").trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                    let full = clean.hasPrefix("ppt/") ? clean : "ppt/\(clean)"
                    if let img = entries[full], !img.isEmpty {
                        bgImageData = img
                    }
                }
            default:
                break
            }
        }

        func parser(_ parser: XMLParser, foundCharacters string: String) {
            if inText { curPara += string }
        }

        func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName qName: String?) {
            let tag = OfficeOpenXmlParser.localTag(elementName)
            if tag == "t" {
                inText = false
            } else if tag == "p" && inSp {
                let t = curPara.trimmingCharacters(in: .whitespacesAndNewlines)
                if !t.isEmpty { lines.append(t) }
            } else if tag == "sp" && inSp {
                inSp = false
                let text = lines.joined(separator: "\n")
                if !text.isEmpty {
                    boxes.append(ParsedPptxTextBox(
                        text: text,
                        normX: max(0.0, min(0.96, offX / slideW)),
                        normY: max(0.0, min(0.96, offY / slideH)),
                        normW: max(0.05, min(1.0, extW / slideW)),
                        normH: max(0.04, min(1.0, extH / slideH)),
                        fontPt: fontPt,
                        bold: bold
                    ))
                }
            }
        }
    }
}

// MARK: - 4. Visual PDF Page Editor & Custom Red Official Seal Models

public enum OfficialSealShape: String, CaseIterable, Codable, Sendable {
    case circular
    case oval

    public var label: String {
        switch self {
        case .circular: return "圆形公章"
        case .oval: return "椭圆专用章"
        }
    }
}

public struct OfficialSealConfig: Codable, Equatable, Sendable {
    public var shape: OfficialSealShape
    public var topArcText: String
    public var centerText: String
    public var bottomSubText: String
    public var includeStar: Bool
    public var colorHex: String

    public init(
        shape: OfficialSealShape = .circular,
        topArcText: String = "瞬贴文档审阅专用章",
        centerText: String = "已审核",
        bottomSubText: String = "合同专用",
        includeStar: Bool = true,
        colorHex: String = "#D92D20"
    ) {
        self.shape = shape
        self.topArcText = topArcText
        self.centerText = centerText
        self.bottomSubText = bottomSubText
        self.includeStar = includeStar
        self.colorHex = colorHex
    }
}

public enum PdfVisualMarkupKind: String, CaseIterable, Codable, Sendable {
    case whiteoutReplace
    case highlight
    case underline
    case officialSeal

    public var label: String {
        switch self {
        case .whiteoutReplace: return "涂改液改字"
        case .highlight: return "荧光高亮"
        case .underline: return "下划线"
        case .officialSeal: return "电子红章"
        }
    }
}

public struct PdfVisualMarkupItem: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var kind: PdfVisualMarkupKind
    public var normX: Double
    public var normY: Double
    public var normW: Double
    public var normH: Double
    public var replacementText: String
    public var fontSizePt: Double
    public var colorHex: String
    public var sealConfig: OfficialSealConfig?

    public init(
        id: String = UUID().uuidString,
        kind: PdfVisualMarkupKind,
        normX: Double,
        normY: Double,
        normW: Double,
        normH: Double,
        replacementText: String = "",
        fontSizePt: Double = 13.0,
        colorHex: String = "#0F172A",
        sealConfig: OfficialSealConfig? = nil
    ) {
        self.id = id
        self.kind = kind
        self.normX = max(0.0, min(0.98, normX))
        self.normY = max(0.0, min(0.98, normY))
        self.normW = max(0.02, min(1.0 - self.normX, normW))
        self.normH = max(0.015, min(1.0 - self.normY, normH))
        self.replacementText = replacementText
        self.fontSizePt = max(7.0, min(48.0, fontSizePt))
        self.colorHex = colorHex
        self.sealConfig = sealConfig
    }
}

public struct PdfEditablePageDescriptor: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var sourcePageIndex: Int
    public var extraRotationDeg: Int
    public var markups: [PdfVisualMarkupItem]

    public init(
        id: String = UUID().uuidString,
        sourcePageIndex: Int,
        extraRotationDeg: Int = 0,
        markups: [PdfVisualMarkupItem] = []
    ) {
        self.id = id
        self.sourcePageIndex = sourcePageIndex
        self.extraRotationDeg = ((extraRotationDeg % 360) + 360) % 360
        self.markups = markups
    }
}

// MARK: - 5. Cloud OAuth 2.0 PKCE + Refresh Token Renewal + Microsoft Graph OneDrive + /PinShot-DocVault/ Sync

public enum CloudOAuthProvider: String, CaseIterable, Codable, Sendable {
    case aliyunDrive = "aliyun_drive"
    case baiduNetdisk = "baidu_netdisk"
    case oneDrive = "one_drive"
    case quarkDrive = "quark_drive"
    case tianyiCloud = "tianyi_cloud"
    case drive115 = "drive_115"
    case googleDrive = "google_drive"
    case dropbox = "dropbox"

    public var label: String {
        switch self {
        case .aliyunDrive: return "阿里云盘"
        case .baiduNetdisk: return "百度网盘"
        case .oneDrive: return "OneDrive"
        case .quarkDrive: return "夸克网盘"
        case .tianyiCloud: return "天翼云盘"
        case .drive115: return "115网盘"
        case .googleDrive: return "Google Drive"
        case .dropbox: return "Dropbox"
        }
    }

    public static func from(sourceKind: MediaSourceKind) -> CloudOAuthProvider? {
        switch sourceKind {
        case .aliyunDrive: return .aliyunDrive
        case .baiduNetdisk: return .baiduNetdisk
        case .oneDrive: return .oneDrive
        case .quarkDrive: return .quarkDrive
        case .tianyiCloud: return .tianyiCloud
        case .drive115: return .drive115
        case .googleDrive: return .googleDrive
        case .dropbox: return .dropbox
        default: return nil
        }
    }
}

public struct CloudOAuthTokenBundle: Codable, Equatable, Sendable {
    public var provider: CloudOAuthProvider
    public var clientId: String
    public var clientSecret: String
    public var redirectUri: String
    public var accessToken: String
    public var refreshToken: String
    public var expiresAtMs: Int64
    public var tokenType: String
    public var scope: String

    public init(
        provider: CloudOAuthProvider,
        clientId: String,
        clientSecret: String = "",
        redirectUri: String = CloudOAuthPkceCodec.defaultRedirectUri,
        accessToken: String,
        refreshToken: String,
        expiresAtMs: Int64,
        tokenType: String = "Bearer",
        scope: String = ""
    ) {
        self.provider = provider
        self.clientId = clientId
        self.clientSecret = clientSecret
        self.redirectUri = redirectUri
        self.accessToken = accessToken
        self.refreshToken = refreshToken
        self.expiresAtMs = expiresAtMs
        self.tokenType = tokenType
        self.scope = scope
    }

    public func isExpiringSoon(nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000.0), leewayMs: Int64 = 120_000) -> Bool {
        guard expiresAtMs > 0 else { return false }
        return (nowMs + leewayMs) >= expiresAtMs
    }
}

public struct OAuthHttpRequestSpec: Equatable, Sendable {
    public let url: URL
    public let method: String
    public let contentType: String
    public let body: Data

    public init(url: URL, method: String, contentType: String, body: Data) {
        self.url = url
        self.method = method
        self.contentType = contentType
        self.body = body
    }
}

public enum CloudOAuthPkceCodec {
    public static let defaultCallbackScheme = "pinshot"
    public static let defaultRedirectUri = "pinshot://oauth/callback"

    private static let sha256K: [UInt32] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
    ]

    /// Pure-Swift FIPS 180-4 SHA-256 (keeps PinShotCore 100% pure Foundation everywhere).
    public static func sha256Data(_ data: Data) -> Data {
        var msg = [UInt8](data)
        let bitLen = UInt64(msg.count) * 8
        msg.append(0x80)
        while (msg.count % 64) != 56 {
            msg.append(0x00)
        }
        for shift in stride(from: 56, through: 0, by: -8) {
            msg.append(UInt8((bitLen >> UInt64(shift)) & 0xFF))
        }

        var h0: UInt32 = 0x6a09e667
        var h1: UInt32 = 0xbb67ae85
        var h2: UInt32 = 0x3c6ef372
        var h3: UInt32 = 0xa54ff53a
        var h4: UInt32 = 0x510e527f
        var h5: UInt32 = 0x9b05688c
        var h6: UInt32 = 0x1f83d9ab
        var h7: UInt32 = 0x5be0cd19

        @inline(__always)
        func rotr(_ x: UInt32, _ n: UInt32) -> UInt32 {
            (x >> n) | (x << (32 - n))
        }

        var w = [UInt32](repeating: 0, count: 64)
        var chunkStart = 0
        while chunkStart < msg.count {
            for i in 0..<16 {
                let p = chunkStart + i * 4
                w[i] = (UInt32(msg[p]) << 24)
                    | (UInt32(msg[p + 1]) << 16)
                    | (UInt32(msg[p + 2]) << 8)
                    | UInt32(msg[p + 3])
            }
            for i in 16..<64 {
                let s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3)
                let s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10)
                w[i] = w[i - 16] &+ s0 &+ w[i - 7] &+ s1
            }

            var a = h0; var b = h1; var c = h2; var d = h3
            var e = h4; var f = h5; var g = h6; var h = h7

            for i in 0..<64 {
                let s1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25)
                let ch = (e & f) ^ ((~e) & g)
                let temp1 = h &+ s1 &+ ch &+ sha256K[i] &+ w[i]
                let s0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22)
                let maj = (a & b) ^ (a & c) ^ (b & c)
                let temp2 = s0 &+ maj

                h = g; g = f; f = e
                e = d &+ temp1
                d = c; c = b; b = a
                a = temp1 &+ temp2
            }

            h0 = h0 &+ a; h1 = h1 &+ b; h2 = h2 &+ c; h3 = h3 &+ d
            h4 = h4 &+ e; h5 = h5 &+ f; h6 = h6 &+ g; h7 = h7 &+ h
            chunkStart += 64
        }

        var out = Data(capacity: 32)
        for word in [h0, h1, h2, h3, h4, h5, h6, h7] {
            out.append(UInt8((word >> 24) & 0xFF))
            out.append(UInt8((word >> 16) & 0xFF))
            out.append(UInt8((word >> 8) & 0xFF))
            out.append(UInt8(word & 0xFF))
        }
        return out
    }

    public static func base64URLEncode(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    public static func generateCodeVerifier(byteCount: Int = 32) -> String {
        let count = max(32, min(64, byteCount))
        var randomBytes = [UInt8](repeating: 0, count: count)
        for i in 0..<count {
            randomBytes[i] = UInt8.random(in: 0...255)
        }
        return base64URLEncode(Data(randomBytes))
    }

    public static func computeCodeChallengeS256(verifier: String) -> String {
        let digest = sha256Data(Data(verifier.utf8))
        return base64URLEncode(digest)
    }

    public static func buildAuthorizationURL(
        provider: CloudOAuthProvider,
        clientId: String,
        redirectUri: String = defaultRedirectUri,
        state: String,
        codeChallenge: String
    ) -> URL? {
        let cid = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cid.isEmpty else { return nil }
        let redir = redirectUri.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? defaultRedirectUri : redirectUri

        switch provider {
        case .aliyunDrive:
            guard var comps = URLComponents(string: "https://openapi.alipan.com/oauth/authorize") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "scope", value: "user:base,file:all:read,file:all:write"),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url

        case .baiduNetdisk:
            guard var comps = URLComponents(string: "https://openapi.baidu.com/oauth/2.0/authorize") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "scope", value: "basic,netdisk"),
                URLQueryItem(name: "display", value: "mobile"),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url

        case .oneDrive:
            guard var comps = URLComponents(string: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "response_mode", value: "query"),
                URLQueryItem(name: "scope", value: "offline_access Files.ReadWrite User.Read"),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url

        case .quarkDrive:
            guard var comps = URLComponents(string: "https://pan.quark.cn/oauth/authorize") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "scope", value: "drive:read,drive:write"),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url

        case .tianyiCloud:
            guard var comps = URLComponents(string: "https://open.e.189.cn/api/logbox/oauth2/authorize.do") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url

        case .drive115:
            guard var comps = URLComponents(string: "https://passportapi.115.com/open/authorize") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url

        case .googleDrive:
            guard var comps = URLComponents(string: "https://accounts.google.com/o/oauth2/v2/auth") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "access_type", value: "offline"),
                URLQueryItem(name: "prompt", value: "consent"),
                URLQueryItem(name: "scope", value: "https://www.googleapis.com/auth/drive"),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url

        case .dropbox:
            guard var comps = URLComponents(string: "https://www.dropbox.com/oauth2/authorize") else { return nil }
            comps.queryItems = [
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "token_access_type", value: "offline"),
                URLQueryItem(name: "redirect_uri", value: redir),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: codeChallenge),
                URLQueryItem(name: "code_challenge_method", value: "S256")
            ]
            return comps.url
        }
    }

    public static func buildOAuthAuthorizeURL(
        provider: CloudOAuthProvider,
        clientId: String,
        redirectUri: String = defaultRedirectUri,
        state: String,
        codeChallenge: String
    ) -> URL? {
        buildAuthorizationURL(
            provider: provider,
            clientId: clientId,
            redirectUri: redirectUri,
            state: state,
            codeChallenge: codeChallenge
        )
    }

    public static func extractAuthorizationCodeFromInput(
        _ rawInput: String,
        expectedState: String = ""
    ) -> Result<String, CloudDriveApiError> {
        let trimmed = rawInput.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return .failure(CloudDriveApiError(code: "EMPTY_INPUT", message: "请输入授权码或完整回调链接"))
        }
        if trimmed.contains("://") || trimmed.contains("code="),
           let cbURL = URL(string: trimmed.contains("://") ? trimmed : "pinshot://oauth/callback?\(trimmed.trimmingCharacters(in: CharacterSet(charactersIn: "?")))") {
            return extractAuthorizationCode(from: cbURL, expectedState: expectedState)
        }
        return .success(trimmed)
    }

    public static func extractAuthorizationCode(
        from callbackURL: URL,
        expectedState: String
    ) -> Result<String, CloudDriveApiError> {
        guard let comps = URLComponents(url: callbackURL, resolvingAgainstBaseURL: false) else {
            return .failure(CloudDriveApiError(code: "INVALID_CALLBACK", message: "授权回调地址无效"))
        }
        let items = comps.queryItems ?? []
        if let errCode = items.first(where: { $0.name == "error" })?.value, !errCode.isEmpty {
            let desc = items.first(where: { $0.name == "error_description" })?.value ?? errCode
            return .failure(CloudDriveApiError(code: errCode, message: "云盘授权未完成：\(desc)"))
        }
        if !expectedState.isEmpty {
            let gotState = items.first(where: { $0.name == "state" })?.value ?? ""
            if gotState != expectedState {
                return .failure(CloudDriveApiError(code: "STATE_MISMATCH", message: "授权会话状态校验不一致，请重新发起授权"))
            }
        }
        guard let code = items.first(where: { $0.name == "code" })?.value?.trimmingCharacters(in: .whitespacesAndNewlines),
              !code.isEmpty else {
            return .failure(CloudDriveApiError(code: "MISSING_CODE", message: "授权回调未包含有效授权码"))
        }
        return .success(code)
    }

    public static func buildTokenExchangeRequest(
        provider: CloudOAuthProvider,
        clientId: String,
        clientSecret: String = "",
        code: String,
        redirectUri: String = defaultRedirectUri,
        codeVerifier: String
    ) -> OAuthHttpRequestSpec? {
        let cid = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let sec = clientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanCode = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cid.isEmpty, !cleanCode.isEmpty else { return nil }

        switch provider {
        case .aliyunDrive:
            guard let url = URL(string: "https://openapi.alipan.com/oauth/access_token") else { return nil }
            var payload: [String: Any] = [
                "client_id": cid,
                "grant_type": "authorization_code",
                "code": cleanCode,
                "code_verifier": codeVerifier
            ]
            if !sec.isEmpty { payload["client_secret"] = sec }
            if !redirectUri.isEmpty { payload["redirect_uri"] = redirectUri }
            let body = (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/json; charset=utf-8", body: body)

        case .baiduNetdisk:
            guard var comps = URLComponents(string: "https://openapi.baidu.com/oauth/2.0/token") else { return nil }
            var q: [URLQueryItem] = [
                URLQueryItem(name: "grant_type", value: "authorization_code"),
                URLQueryItem(name: "code", value: cleanCode),
                URLQueryItem(name: "client_id", value: cid),
                URLQueryItem(name: "redirect_uri", value: redirectUri),
                URLQueryItem(name: "code_verifier", value: codeVerifier)
            ]
            if !sec.isEmpty { q.append(URLQueryItem(name: "client_secret", value: sec)) }
            comps.queryItems = q
            guard let url = comps.url else { return nil }
            return OAuthHttpRequestSpec(url: url, method: "GET", contentType: "application/x-www-form-urlencoded", body: Data())

        case .oneDrive:
            guard let url = URL(string: "https://login.microsoftonline.com/common/oauth2/v2.0/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "authorization_code"),
                ("code", cleanCode),
                ("redirect_uri", redirectUri),
                ("code_verifier", codeVerifier),
                ("scope", "offline_access Files.ReadWrite User.Read")
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .quarkDrive:
            guard let url = URL(string: "https://pan.quark.cn/oauth/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "authorization_code"),
                ("code", cleanCode),
                ("redirect_uri", redirectUri),
                ("code_verifier", codeVerifier)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .tianyiCloud:
            guard let url = URL(string: "https://open.e.189.cn/api/logbox/oauth2/accessToken.do") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "authorization_code"),
                ("code", cleanCode),
                ("redirect_uri", redirectUri),
                ("code_verifier", codeVerifier)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .drive115:
            guard let url = URL(string: "https://passportapi.115.com/open/authCodeToToken") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "authorization_code"),
                ("code", cleanCode),
                ("redirect_uri", redirectUri),
                ("code_verifier", codeVerifier)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .googleDrive:
            guard let url = URL(string: "https://oauth2.googleapis.com/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "authorization_code"),
                ("code", cleanCode),
                ("redirect_uri", redirectUri),
                ("code_verifier", codeVerifier)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .dropbox:
            guard let url = URL(string: "https://api.dropboxapi.com/oauth2/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "authorization_code"),
                ("code", cleanCode),
                ("redirect_uri", redirectUri),
                ("code_verifier", codeVerifier)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)
        }
    }

    public static func buildTokenRefreshRequest(
        provider: CloudOAuthProvider,
        clientId: String,
        clientSecret: String = "",
        refreshToken: String
    ) -> OAuthHttpRequestSpec? {
        let cid = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let sec = clientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        let rt = refreshToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cid.isEmpty, !rt.isEmpty else { return nil }

        switch provider {
        case .aliyunDrive:
            guard let url = URL(string: "https://openapi.alipan.com/oauth/access_token") else { return nil }
            var payload: [String: Any] = [
                "client_id": cid,
                "grant_type": "refresh_token",
                "refresh_token": rt
            ]
            if !sec.isEmpty { payload["client_secret"] = sec }
            let body = (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/json; charset=utf-8", body: body)

        case .baiduNetdisk:
            guard var comps = URLComponents(string: "https://openapi.baidu.com/oauth/2.0/token") else { return nil }
            var q: [URLQueryItem] = [
                URLQueryItem(name: "grant_type", value: "refresh_token"),
                URLQueryItem(name: "refresh_token", value: rt),
                URLQueryItem(name: "client_id", value: cid)
            ]
            if !sec.isEmpty { q.append(URLQueryItem(name: "client_secret", value: sec)) }
            comps.queryItems = q
            guard let url = comps.url else { return nil }
            return OAuthHttpRequestSpec(url: url, method: "GET", contentType: "application/x-www-form-urlencoded", body: Data())

        case .oneDrive:
            guard let url = URL(string: "https://login.microsoftonline.com/common/oauth2/v2.0/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "refresh_token"),
                ("refresh_token", rt),
                ("scope", "offline_access Files.ReadWrite User.Read")
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .quarkDrive:
            guard let url = URL(string: "https://pan.quark.cn/oauth/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "refresh_token"),
                ("refresh_token", rt)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .tianyiCloud:
            guard let url = URL(string: "https://open.e.189.cn/api/logbox/oauth2/accessToken.do") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "refresh_token"),
                ("refresh_token", rt)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .drive115:
            guard let url = URL(string: "https://passportapi.115.com/open/refreshToken") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "refresh_token"),
                ("refresh_token", rt)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .googleDrive:
            guard let url = URL(string: "https://oauth2.googleapis.com/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "refresh_token"),
                ("refresh_token", rt)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)

        case .dropbox:
            guard let url = URL(string: "https://api.dropboxapi.com/oauth2/token") else { return nil }
            var pairs: [(String, String)] = [
                ("client_id", cid),
                ("grant_type", "refresh_token"),
                ("refresh_token", rt)
            ]
            if !sec.isEmpty { pairs.append(("client_secret", sec)) }
            let body = CloudDriveOpenApiCodec.buildFormURLEncodedBody(pairs)
            return OAuthHttpRequestSpec(url: url, method: "POST", contentType: "application/x-www-form-urlencoded; charset=utf-8", body: body)
        }
    }

    public static func parseOAuthTokenResponse(
        _ data: Data,
        provider: CloudOAuthProvider,
        clientId: String,
        clientSecret: String = "",
        redirectUri: String = defaultRedirectUri,
        fallbackRefreshToken: String = "",
        nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000.0)
    ) -> Result<CloudOAuthTokenBundle, CloudDriveApiError> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析云盘令牌响应"))
        }
        if let err = (root["error"] as? String) ?? (root["code"] as? String), !err.isEmpty {
            let msg = (root["error_description"] as? String) ?? (root["message"] as? String) ?? err
            return .failure(CloudDriveApiError(code: err, message: "云盘令牌换取失败：\(msg)"))
        }
        guard let access = (root["access_token"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
              !access.isEmpty else {
            return .failure(CloudDriveApiError(code: "MISSING_ACCESS_TOKEN", message: "云盘未返回有效访问令牌"))
        }
        let refresh = ((root["refresh_token"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)).flatMap { $0.isEmpty ? nil : $0 }
            ?? fallbackRefreshToken
        let expiresInSec: Int64
        if let n = root["expires_in"] as? NSNumber {
            expiresInSec = max(60, n.int64Value)
        } else if let s = root["expires_in"] as? String, let n = Int64(s) {
            expiresInSec = max(60, n)
        } else {
            expiresInSec = 7200
        }
        let tokenType = (root["token_type"] as? String) ?? "Bearer"
        let scope = (root["scope"] as? String) ?? ""
        return .success(CloudOAuthTokenBundle(
            provider: provider,
            clientId: clientId,
            clientSecret: clientSecret,
            redirectUri: redirectUri,
            accessToken: access,
            refreshToken: refresh,
            expiresAtMs: nowMs + expiresInSec * 1000,
            tokenType: tokenType,
            scope: scope
        ))
    }
}

// MARK: Microsoft Graph OneDrive OpenAPI Helpers

extension CloudDriveOpenApiCodec {
    public static let defaultOneDriveEndpoint = "https://graph.microsoft.com/v1.0"

    public static func resolveOneDriveBaseURL(_ endpoint: String) -> String {
        let trimmed = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if trimmed.isEmpty { return defaultOneDriveEndpoint }
        guard let url = URL(string: trimmed),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http",
              url.host != nil else {
            return defaultOneDriveEndpoint
        }
        return trimmed
    }

    private static func encodeOneDrivePath(_ normPath: String) -> String {
        var allowed = CharacterSet.urlPathAllowed
        allowed.remove(charactersIn: ":?#[]@!$&'()*+,;=")
        return normPath
            .split(separator: "/")
            .map { seg in String(seg).addingPercentEncoding(withAllowedCharacters: allowed) ?? String(seg) }
            .joined(separator: "/")
    }

    public static func buildOneDriveChildrenURL(baseEndpoint: String = defaultOneDriveEndpoint, remoteDir: String) -> URL? {
        let base = resolveOneDriveBaseURL(baseEndpoint)
        let norm = DocScannerAlgorithms.normalizeRemoteDir(remoteDir)
        if norm == "/" {
            return URL(string: "\(base)/me/drive/root/children?$top=200")
        }
        let enc = encodeOneDrivePath(norm)
        return URL(string: "\(base)/me/drive/root:/\(enc):/children?$top=200")
    }

    public static func buildOneDriveUploadContentURL(baseEndpoint: String = defaultOneDriveEndpoint, remoteFilePath: String) -> URL? {
        let base = resolveOneDriveBaseURL(baseEndpoint)
        let norm = DocScannerAlgorithms.normalizeRemoteDir(remoteFilePath)
        guard norm != "/" else { return nil }
        let enc = encodeOneDrivePath(norm)
        return URL(string: "\(base)/me/drive/root:/\(enc):/content")
    }

    public static func buildOneDriveDownloadContentURL(baseEndpoint: String = defaultOneDriveEndpoint, itemId: String, remotePath: String) -> URL? {
        let base = resolveOneDriveBaseURL(baseEndpoint)
        if !itemId.isEmpty {
            let safeId = itemId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? itemId
            return URL(string: "\(base)/me/drive/items/\(safeId)/content")
        }
        let norm = DocScannerAlgorithms.normalizeRemoteDir(remotePath)
        guard norm != "/" else { return nil }
        let enc = encodeOneDrivePath(norm)
        return URL(string: "\(base)/me/drive/root:/\(enc):/content")
    }

    public static func parseOneDriveChildrenJSON(
        _ data: Data,
        sourceId: String,
        currentRemoteDir: String
    ) -> Result<[CloudDriveDocItem], CloudDriveApiError> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(CloudDriveApiError(code: "INVALID_JSON", message: "无法解析 OneDrive 目录列表"))
        }
        if let errObj = root["error"] as? [String: Any] {
            let code = (errObj["code"] as? String) ?? "GRAPH_ERROR"
            let msg = (errObj["message"] as? String) ?? "OneDrive 请求失败"
            return .failure(CloudDriveApiError(code: code, message: "OneDrive 返回错误：\(msg)"))
        }
        guard let arr = root["value"] as? [[String: Any]] else {
            return .failure(CloudDriveApiError(code: "MISSING_VALUE", message: "OneDrive 目录数据为空或格式不符"))
        }
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(currentRemoteDir)
        var out: [CloudDriveDocItem] = []
        for (idx, obj) in arr.enumerated() {
            let name = ((obj["name"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !name.isEmpty else { continue }
            let itemId = (obj["id"] as? String) ?? ""
            let isDir = obj["folder"] != nil
            let size = (obj["size"] as? NSNumber)?.int64Value ?? 0
            let ext = isDir ? "" : (name as NSString).pathExtension.lowercased()
            let fileDict = obj["file"] as? [String: Any]
            let mime = isDir ? "inode/directory" : ((fileDict?["mimeType"] as? String) ?? "application/octet-stream")
            let modStr = (obj["lastModifiedDateTime"] as? String) ?? ""
            let modMs = parseIso8601SimpleMs(modStr)
            let relPath = normDir == "/" ? "/\(name)" : "\(normDir)/\(name)"

            out.append(CloudDriveDocItem(
                id: "\(sourceId)_od_\(itemId.isEmpty ? String(idx) : itemId)",
                sourceId: sourceId,
                name: name,
                remotePath: relPath,
                isDirectory: isDir,
                sizeBytes: max(0, size),
                modifiedMs: modMs,
                mimeType: mime,
                ext: ext,
                remoteFileId: itemId,
                fsId: 0
            ))
        }
        return .success(DocScannerAlgorithms.filterCloudDocs(out, filter: .all, query: ""))
    }

    private static func parseIso8601SimpleMs(_ raw: String) -> Int64 {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return 0 }
        let df = DateFormatter()
        df.locale = Locale(identifier: "en_US_POSIX")
        df.timeZone = TimeZone(secondsFromGMT: 0)
        for fmt in ["yyyy-MM-dd'T'HH:mm:ss.SSSZ", "yyyy-MM-dd'T'HH:mm:ssZ", "yyyy-MM-dd'T'HH:mm:ss.SS'Z'"] {
            df.dateFormat = fmt
            if let dt = df.date(from: trimmed) {
                return Int64(dt.timeIntervalSince1970 * 1000.0)
            }
        }
        return 0
    }
}

// MARK: Bidirectional /PinShot-DocVault/ Sync Planner

public struct VaultSyncFileMeta: Codable, Equatable, Sendable {
    public var fileName: String
    public var localPath: String
    public var sizeBytes: Int64
    public var modifiedMs: Int64
    public var mimeType: String

    public init(fileName: String, localPath: String, sizeBytes: Int64, modifiedMs: Int64, mimeType: String) {
        self.fileName = fileName
        self.localPath = localPath
        self.sizeBytes = sizeBytes
        self.modifiedMs = modifiedMs
        self.mimeType = mimeType
    }
}

public struct VaultSyncCheckpoint: Codable, Equatable, Sendable {
    public var fileName: String
    public var localModifiedMs: Int64
    public var remoteModifiedMs: Int64
    public var sizeBytes: Int64

    public init(fileName: String, localModifiedMs: Int64, remoteModifiedMs: Int64, sizeBytes: Int64) {
        self.fileName = fileName
        self.localModifiedMs = localModifiedMs
        self.remoteModifiedMs = remoteModifiedMs
        self.sizeBytes = sizeBytes
    }
}

public struct DocVaultSyncPlan: Equatable, Sendable {
    public let vaultRemoteDir: String
    public let toUpload: [VaultSyncFileMeta]
    public let toDownload: [CloudDriveDocItem]
    public let skippedUpToDate: [String]

    public init(
        vaultRemoteDir: String,
        toUpload: [VaultSyncFileMeta],
        toDownload: [CloudDriveDocItem],
        skippedUpToDate: [String]
    ) {
        self.vaultRemoteDir = vaultRemoteDir
        self.toUpload = toUpload
        self.toDownload = toDownload
        self.skippedUpToDate = skippedUpToDate
    }
}

public struct DocVaultSyncReport: Equatable, Sendable {
    public let vaultRemoteDir: String
    public let uploadedCount: Int
    public let downloadedCount: Int
    public let upToDateCount: Int
    public let syncedAtMs: Int64

    public init(vaultRemoteDir: String, uploadedCount: Int, downloadedCount: Int, upToDateCount: Int, syncedAtMs: Int64) {
        self.vaultRemoteDir = vaultRemoteDir
        self.uploadedCount = uploadedCount
        self.downloadedCount = downloadedCount
        self.upToDateCount = upToDateCount
        self.syncedAtMs = syncedAtMs
    }
}

public enum DocVaultSyncPlanner {
    public static let defaultVaultDir = "/PinShot-DocVault"

    public static func planBidirectionalSync(
        localFiles: [VaultSyncFileMeta],
        remoteItems: [CloudDriveDocItem],
        checkpoints: [String: VaultSyncCheckpoint] = [:],
        vaultRemoteDir: String = defaultVaultDir
    ) -> DocVaultSyncPlan {
        let normVault = DocScannerAlgorithms.normalizeRemoteDir(vaultRemoteDir.isEmpty ? defaultVaultDir : vaultRemoteDir)
        let skewToleranceMs: Int64 = 2_000

        var localByName: [String: VaultSyncFileMeta] = [:]
        for lf in localFiles where !lf.fileName.isEmpty && !lf.fileName.hasPrefix(".") {
            localByName[lf.fileName] = lf
        }

        var remoteByName: [String: CloudDriveDocItem] = [:]
        for rf in remoteItems where !rf.isDirectory && !rf.name.isEmpty && !rf.name.hasPrefix(".") {
            remoteByName[rf.name] = rf
        }

        var toUpload: [VaultSyncFileMeta] = []
        var toDownload: [CloudDriveDocItem] = []
        var skipped: [String] = []

        let allNames = Set(localByName.keys).union(remoteByName.keys).sorted()
        for name in allNames {
            let loc = localByName[name]
            let rem = remoteByName[name]

            switch (loc, rem) {
            case (.some(let l), .none):
                toUpload.append(l)

            case (.none, .some(let r)):
                toDownload.append(r)

            case (.some(let l), .some(let r)):
                if let cp = checkpoints[name],
                   abs(l.modifiedMs - cp.localModifiedMs) <= skewToleranceMs,
                   abs(r.modifiedMs - cp.remoteModifiedMs) <= skewToleranceMs,
                   l.sizeBytes == r.sizeBytes {
                    skipped.append(name)
                    continue
                }
                if l.sizeBytes == r.sizeBytes && abs(l.modifiedMs - r.modifiedMs) <= skewToleranceMs {
                    skipped.append(name)
                } else if r.modifiedMs > l.modifiedMs + skewToleranceMs {
                    toDownload.append(r)
                } else if l.modifiedMs > r.modifiedMs + skewToleranceMs {
                    toUpload.append(l)
                } else if l.sizeBytes != r.sizeBytes {
                    // Tie-breaker when remote mtime is 0 or within skew: prefer larger/newer local edit
                    if l.modifiedMs >= r.modifiedMs {
                        toUpload.append(l)
                    } else {
                        toDownload.append(r)
                    }
                } else {
                    skipped.append(name)
                }

            case (.none, .none):
                break
            }
        }

        return DocVaultSyncPlan(
            vaultRemoteDir: normVault,
            toUpload: toUpload,
            toDownload: toDownload,
            skippedUpToDate: skipped
        )
    }
}

// MARK: - 6. Vertical Pro Tool 1: Batch Electronic Invoice Parser, Tax-Math Verifier & Reimbursement .xlsx

public struct ElectronicInvoiceRecord: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var sourceFileName: String
    public var invoiceCode: String
    public var invoiceNumber: String
    public var issueDate: String
    public var buyerName: String
    public var buyerTaxId: String
    public var sellerName: String
    public var sellerTaxId: String
    public var itemSummary: String
    public var netAmount: Double
    public var taxAmount: Double
    public var totalAmount: Double
    public var taxMathValid: Bool
    public var isDuplicate: Bool
    public var statusNote: String

    public init(
        id: String = UUID().uuidString,
        sourceFileName: String,
        invoiceCode: String = "",
        invoiceNumber: String = "",
        issueDate: String = "",
        buyerName: String = "",
        buyerTaxId: String = "",
        sellerName: String = "",
        sellerTaxId: String = "",
        itemSummary: String = "办公及业务费用",
        netAmount: Double = 0.0,
        taxAmount: Double = 0.0,
        totalAmount: Double = 0.0,
        taxMathValid: Bool = true,
        isDuplicate: Bool = false,
        statusNote: String = "验算通过"
    ) {
        self.id = id
        self.sourceFileName = sourceFileName
        self.invoiceCode = invoiceCode
        self.invoiceNumber = invoiceNumber
        self.issueDate = issueDate
        self.buyerName = buyerName
        self.buyerTaxId = buyerTaxId
        self.sellerName = sellerName
        self.sellerTaxId = sellerTaxId
        self.itemSummary = itemSummary
        self.netAmount = netAmount
        self.taxAmount = taxAmount
        self.totalAmount = totalAmount
        self.taxMathValid = taxMathValid
        self.isDuplicate = isDuplicate
        self.statusNote = statusNote
    }

    public var uniqueKey: String {
        let num = invoiceNumber.trimmingCharacters(in: .whitespacesAndNewlines)
        let code = invoiceCode.trimmingCharacters(in: .whitespacesAndNewlines)
        if num.isEmpty { return "" }
        return code.isEmpty ? num : "\(code)-\(num)"
    }
}

public struct InvoiceBatchSummary: Equatable, Sendable {
    public let records: [ElectronicInvoiceRecord]
    public let totalNetAmount: Double
    public let totalTaxAmount: Double
    public let grandTotalAmount: Double
    public let duplicateCount: Int
    public let taxMismatchCount: Int

    public init(
        records: [ElectronicInvoiceRecord],
        totalNetAmount: Double,
        totalTaxAmount: Double,
        grandTotalAmount: Double,
        duplicateCount: Int,
        taxMismatchCount: Int
    ) {
        self.records = records
        self.totalNetAmount = totalNetAmount
        self.totalTaxAmount = totalTaxAmount
        self.grandTotalAmount = grandTotalAmount
        self.duplicateCount = duplicateCount
        self.taxMismatchCount = taxMismatchCount
    }
}

public enum InvoiceBatchAnalyzer {

    public static func parseElectronicInvoice(text: String, sourceFileName: String) -> ElectronicInvoiceRecord {
        let norm = text.replacingOccurrences(of: "：", with: ":")
            .replacingOccurrences(of: "￥", with: "¥")

        func firstMatch(_ pattern: String, group: Int = 1) -> String {
            guard let re = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else { return "" }
            let ns = norm as NSString
            guard let m = re.firstMatch(in: norm, range: NSRange(location: 0, length: ns.length)),
                  m.numberOfRanges > group else { return "" }
            let r = m.range(at: group)
            guard r.location != NSNotFound else { return "" }
            return ns.substring(with: r).trimmingCharacters(in: .whitespacesAndNewlines)
        }

        func allAmounts(_ pattern: String) -> [Double] {
            guard let re = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else { return [] }
            let ns = norm as NSString
            return re.matches(in: norm, range: NSRange(location: 0, length: ns.length)).compactMap { m -> Double? in
                guard m.numberOfRanges > 1 else { return nil }
                let s = ns.substring(with: m.range(at: 1)).replacingOccurrences(of: ",", with: "")
                return Double(s)
            }
        }

        let code = firstMatch(#"发票代码[:\s]*([0-9]{10,12})"#)
        var number = firstMatch(#"发票号码[:\s]*([0-9]{8,20})"#)
        if number.isEmpty {
            number = firstMatch(#"(?<![0-9])([0-9]{20})(?![0-9])"#)
        }
        let date = firstMatch(#"(?:开票日期|日期)[:\s]*(\d{4}[-年/.]\d{1,2}[-月/.]\d{1,2}日?)"#)
        let buyer = firstMatch(#"(?:购买方名称|购\s*方|购买方)[:\s]*([^\n\r]{2,48})"#)
        let seller = firstMatch(#"(?:销售方名称|销\s*方|销售方)[:\s]*([^\n\r]{2,48})"#)

        var taxIds: [String] = []
        if let re = try? NSRegularExpression(pattern: #"(?:纳税人识别号|统一社会信用代码|税号)[:\s]*([0-9A-HJ-NPQRTUWXY]{15,20})"#) {
            let ns = norm as NSString
            for m in re.matches(in: norm, range: NSRange(location: 0, length: ns.length)) where m.numberOfRanges > 1 {
                taxIds.append(ns.substring(with: m.range(at: 1)))
            }
        }
        let buyerTax = taxIds.first ?? ""
        let sellerTax = taxIds.count >= 2 ? taxIds[1] : ""

        var itemSummary = firstMatch(#"\*([^*\n\r]{1,16}\*[^\s\n\r]{1,24})"#)
        if !itemSummary.isEmpty { itemSummary = "*" + itemSummary }
        if itemSummary.isEmpty { itemSummary = "办公及经营费用" }

        // Parse Total (价税合计), Net (不含税金额 / 合计金额), and Tax (税额)
        let totalCandidates = allAmounts(#"(?:价税合计[^\n\r0-9¥$]*|[（(]小写[）)][:\s]*)[¥$]?\s*(\d[\d,]*\.\d{1,2})"#)
        let netCandidates = allAmounts(#"(?:不含税金额|合\s*计\s*金\s*额|金\s*额)[:\s]*[¥$]?\s*(\d[\d,]*\.\d{1,2})"#)
        let taxCandidates = allAmounts(#"税\s*额[:\s]*[¥$]?\s*(\d[\d,]*\.\d{1,2})"#)

        var totalVal = totalCandidates.last ?? 0.0
        var netVal = netCandidates.last ?? 0.0
        var taxVal = taxCandidates.last ?? 0.0

        // Also handle "合 计 ¥100.00 ¥13.00" summary line common on VAT / full-digital invoices
        let summaryPair = firstMatch(#"合\s*计\s+[¥$]?\s*(\d[\d,]*\.\d{1,2})\s+[¥$]?\s*(\d[\d,]*\.\d{1,2})"#)
        if !summaryPair.isEmpty,
           let re = try? NSRegularExpression(pattern: #"合\s*计\s+[¥$]?\s*(\d[\d,]*\.\d{1,2})\s+[¥$]?\s*(\d[\d,]*\.\d{1,2})"#) {
            let ns = norm as NSString
            if let m = re.firstMatch(in: norm, range: NSRange(location: 0, length: ns.length)) {
                let nStr = ns.substring(with: m.range(at: 1)).replacingOccurrences(of: ",", with: "")
                let tStr = ns.substring(with: m.range(at: 2)).replacingOccurrences(of: ",", with: "")
                if let nv = Double(nStr), let tv = Double(tStr) {
                    netVal = nv
                    taxVal = tv
                }
            }
        }
        // Check tax-exempt "免税" / "***"
        let isTaxFree = norm.contains("免税") || norm.contains("***")
        if isTaxFree && taxCandidates.isEmpty && totalVal > 0 && netVal == 0 {
            netVal = totalVal
            taxVal = 0.0
        } else if totalVal > 0 && netVal > 0 && taxCandidates.isEmpty && !norm.contains("税额") {
            taxVal = max(0.0, roundCents(totalVal - netVal))
        } else if totalVal == 0 && netVal > 0 {
            totalVal = roundCents(netVal + taxVal)
        } else if netVal == 0 && totalVal > 0 && taxCandidates.isEmpty {
            netVal = totalVal
        }

        let validMath = verifyTaxMath(netAmount: netVal, taxAmount: taxVal, totalAmount: totalVal)
        let note: String
        if totalVal <= 0 {
            note = "待核对金额"
        } else if validMath {
            note = "验算通过"
        } else {
            let diff = roundCents((netVal + taxVal) - totalVal)
            note = String(format: "税额差 %.2f", diff)
        }

        return ElectronicInvoiceRecord(
            sourceFileName: sourceFileName,
            invoiceCode: code,
            invoiceNumber: number,
            issueDate: date,
            buyerName: buyer,
            buyerTaxId: buyerTax,
            sellerName: seller,
            sellerTaxId: sellerTax,
            itemSummary: itemSummary,
            netAmount: roundCents(netVal),
            taxAmount: roundCents(taxVal),
            totalAmount: roundCents(totalVal),
            taxMathValid: validMath && totalVal > 0,
            isDuplicate: false,
            statusNote: note
        )
    }

    public static func verifyTaxMath(netAmount: Double, taxAmount: Double, totalAmount: Double, tolerance: Double = 0.02) -> Bool {
        guard netAmount.isFinite, taxAmount.isFinite, totalAmount.isFinite else { return false }
        return abs((netAmount + taxAmount) - totalAmount) <= tolerance
    }

    public static func analyzeBatch(_ inputs: [ElectronicInvoiceRecord]) -> InvoiceBatchSummary {
        var keyCounts: [String: Int] = [:]
        for r in inputs {
            let k = r.uniqueKey
            if !k.isEmpty {
                keyCounts[k, default: 0] += 1
            }
        }

        var updated: [ElectronicInvoiceRecord] = []
        var sumNet = 0.0
        var sumTax = 0.0
        var sumTotal = 0.0
        var dupCount = 0
        var mismatchCount = 0
        var seenUnique = Set<String>()

        for var rec in inputs {
            rec.netAmount = roundCents(rec.netAmount)
            rec.taxAmount = roundCents(rec.taxAmount)
            rec.totalAmount = roundCents(rec.totalAmount)
            rec.taxMathValid = rec.totalAmount > 0 && verifyTaxMath(netAmount: rec.netAmount, taxAmount: rec.taxAmount, totalAmount: rec.totalAmount)

            let k = rec.uniqueKey
            let isDup = !k.isEmpty && (keyCounts[k] ?? 0) > 1
            rec.isDuplicate = isDup
            if isDup { dupCount += 1 }
            if !rec.taxMathValid { mismatchCount += 1 }

            var notes: [String] = []
            if isDup { notes.append("重复发票号") }
            if !rec.taxMathValid {
                let diff = roundCents((rec.netAmount + rec.taxAmount) - rec.totalAmount)
                notes.append(rec.totalAmount <= 0 ? "金额缺失" : String(format: "价税不等(差%.2f)", diff))
            }
            rec.statusNote = notes.isEmpty ? "验算通过" : notes.joined(separator: " · ")

            // De-duplicate grand total accumulation so duplicate invoices don't inflate reimbursement total
            let countInTotal = k.isEmpty || seenUnique.insert(k).inserted
            if countInTotal {
                sumNet += rec.netAmount
                sumTax += rec.taxAmount
                sumTotal += rec.totalAmount
            }
            updated.append(rec)
        }

        return InvoiceBatchSummary(
            records: updated,
            totalNetAmount: roundCents(sumNet),
            totalTaxAmount: roundCents(sumTax),
            grandTotalAmount: roundCents(sumTotal),
            duplicateCount: dupCount,
            taxMismatchCount: mismatchCount
        )
    }

    public static func buildReimbursementXlsx(
        records: [ElectronicInvoiceRecord],
        reportTitle: String = "电子发票财务报销汇总表",
        applicant: String = "",
        department: String = ""
    ) -> Data {
        let analyzed = analyzeBatch(records)
        let colCount = 12
        var rows: [[String]] = []
        var spans: [TableMergedSpan] = []

        // Row 0: Merged banner title
        var titleRow = Array(repeating: "", count: colCount)
        titleRow[0] = reportTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "电子发票财务报销汇总表" : reportTitle
        rows.append(titleRow)
        spans.append(TableMergedSpan(startRow: 0, startCol: 0, rowSpan: 1, colSpan: colCount))

        // Row 1: Metadata subtitle
        var metaRow = Array(repeating: "", count: colCount)
        let appText = applicant.isEmpty ? "未填写" : applicant
        let deptText = department.isEmpty ? "未填写" : department
        metaRow[0] = "报销人：\(appText)    部门：\(deptText)    有效票据：\(analyzed.records.count - analyzed.duplicateCount) 张（总计 \(analyzed.records.count) 张）"
        rows.append(metaRow)
        spans.append(TableMergedSpan(startRow: 1, startCol: 0, rowSpan: 1, colSpan: colCount))

        // Row 2: Column headers
        rows.append([
            "序号", "开票日期", "发票代码", "发票号码", "销售方名称", "项目摘要",
            "不含税金额", "税额", "价税合计", "税额验算", "查重状态", "源文件"
        ])

        for (idx, r) in analyzed.records.enumerated() {
            rows.append([
                String(idx + 1),
                r.issueDate,
                r.invoiceCode,
                r.invoiceNumber,
                r.sellerName,
                r.itemSummary,
                String(format: "%.2f", r.netAmount),
                String(format: "%.2f", r.taxAmount),
                String(format: "%.2f", r.totalAmount),
                r.taxMathValid ? "通过" : "异常",
                r.isDuplicate ? "重复预警" : "正常",
                r.sourceFileName
            ])
        }

        // Total summary row
        let summaryRowIdx = rows.count
        var totalRow = Array(repeating: "", count: colCount)
        totalRow[0] = "报销合计（已自动剔除重复票号金额）"
        totalRow[6] = String(format: "%.2f", analyzed.totalNetAmount)
        totalRow[7] = String(format: "%.2f", analyzed.totalTaxAmount)
        totalRow[8] = String(format: "%.2f", analyzed.grandTotalAmount)
        totalRow[9] = analyzed.taxMismatchCount == 0 ? "全部通过" : "\(analyzed.taxMismatchCount) 张需复核"
        totalRow[10] = analyzed.duplicateCount == 0 ? "无重复" : "含 \(analyzed.duplicateCount) 张重复"
        rows.append(totalRow)
        spans.append(TableMergedSpan(startRow: summaryRowIdx, startCol: 0, rowSpan: 1, colSpan: 6))

        let table = RecognizedTable(rows: rows, columnCount: colCount, mergedSpans: spans)
        return OfficeOpenXmlExporter.buildXlsx(sheetName: "财务报销汇总表", table: table)
    }

    private static func roundCents(_ v: Double) -> Double {
        (v * 100.0).rounded() / 100.0
    }
}

// MARK: - 7. Vertical Pro Tool 2: Contract Anti-Tamper Character Diff Engine

public enum ContractDiffKind: String, Codable, Equatable, Sendable {
    case unchanged
    case removed
    case added
    case modified
}

public struct ContractDiffSegment: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var kind: ContractDiffKind
    public var oldText: String
    public var newText: String

    public init(id: String = UUID().uuidString, kind: ContractDiffKind, oldText: String, newText: String) {
        self.id = id
        self.kind = kind
        self.oldText = oldText
        self.newText = newText
    }
}

public struct ContractDiffReport: Codable, Equatable, Sendable {
    public var similarityPct: Double
    public var addedCharCount: Int
    public var removedCharCount: Int
    public var modifiedCount: Int
    public var riskAlerts: [String]
    public var segments: [ContractDiffSegment]

    public init(
        similarityPct: Double,
        addedCharCount: Int,
        removedCharCount: Int,
        modifiedCount: Int,
        riskAlerts: [String],
        segments: [ContractDiffSegment]
    ) {
        self.similarityPct = similarityPct
        self.addedCharCount = addedCharCount
        self.removedCharCount = removedCharCount
        self.modifiedCount = modifiedCount
        self.riskAlerts = riskAlerts
        self.segments = segments
    }
}

public enum ContractAntiTamperDiffEngine {

    private static func tokenizeContract(_ raw: String) -> [String] {
        let normalized = raw
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
        var tokens: [String] = []
        let chars = Array(normalized)
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if c == " " || c == "\t" {
                i += 1
                continue
            }
            if c == "\n" {
                if tokens.last != "\n" { tokens.append("\n") }
                i += 1
                continue
            }
            if c.isASCII && (c.isNumber || c == "." || c == ",") {
                var num = ""
                while i < chars.count && chars[i].isASCII && (chars[i].isNumber || chars[i] == "." || chars[i] == ",") {
                    num.append(chars[i])
                    i += 1
                }
                tokens.append(num)
                continue
            }
            if c.isASCII && c.isLetter {
                var word = ""
                while i < chars.count && chars[i].isASCII && (chars[i].isLetter || chars[i].isNumber) {
                    word.append(chars[i])
                    i += 1
                }
                tokens.append(word)
                continue
            }
            tokens.append(String(c))
            i += 1
        }
        return tokens
    }

    public static func compareContracts(originalText: String, revisedText: String) -> ContractDiffReport {
        let a = Array(tokenizeContract(originalText).prefix(4000))
        let b = Array(tokenizeContract(revisedText).prefix(4000))
        if a.isEmpty && b.isEmpty {
            return ContractDiffReport(similarityPct: 100.0, addedCharCount: 0, removedCharCount: 0, modifiedCount: 0, riskAlerts: [], segments: [])
        }

        // Line-anchored or direct LCS token diff
        let rawOps = computeTokenDiff(a, b)

        // Coalesce consecutive identical ops, then upgrade adjacent (removed + added) pairs into .modified (amber)
        var coalesced: [(kind: ContractDiffKind, text: String)] = []
        for op in rawOps {
            if let last = coalesced.last, last.kind == op.kind {
                coalesced[coalesced.count - 1].text += op.token
            } else {
                coalesced.append((op.kind, op.token))
            }
        }

        var segments: [ContractDiffSegment] = []
        var addedChars = 0
        var removedChars = 0
        var unchangedChars = 0
        var modCount = 0
        var idx = 0

        while idx < coalesced.count {
            let cur = coalesced[idx]
            if cur.kind == .removed, idx + 1 < coalesced.count, coalesced[idx + 1].kind == .added {
                let nxt = coalesced[idx + 1]
                removedChars += cur.text.filter { !$0.isNewline }.count
                addedChars += nxt.text.filter { !$0.isNewline }.count
                modCount += 1
                segments.append(ContractDiffSegment(
                    id: "diff_\(segments.count + 1)",
                    kind: .modified,
                    oldText: cur.text,
                    newText: nxt.text
                ))
                idx += 2
            } else if cur.kind == .removed {
                removedChars += cur.text.filter { !$0.isNewline }.count
                segments.append(ContractDiffSegment(id: "diff_\(segments.count + 1)", kind: .removed, oldText: cur.text, newText: ""))
                idx += 1
            } else if cur.kind == .added {
                addedChars += cur.text.filter { !$0.isNewline }.count
                segments.append(ContractDiffSegment(id: "diff_\(segments.count + 1)", kind: .added, oldText: "", newText: cur.text))
                idx += 1
            } else {
                unchangedChars += cur.text.filter { !$0.isNewline }.count
                segments.append(ContractDiffSegment(id: "diff_\(segments.count + 1)", kind: .unchanged, oldText: cur.text, newText: cur.text))
                idx += 1
            }
        }

        let denom = max(1, unchangedChars * 2 + addedChars + removedChars)
        let sim = ((Double(unchangedChars * 2) / Double(denom)) * 1000.0).rounded() / 10.0
        let alerts = detectTamperRisks(segments: segments)

        return ContractDiffReport(
            similarityPct: max(0.0, min(100.0, sim)),
            addedCharCount: addedChars,
            removedCharCount: removedChars,
            modifiedCount: modCount,
            riskAlerts: alerts,
            segments: segments
        )
    }

    private struct DiffOp {
        let kind: ContractDiffKind
        let token: String
    }

    private static func computeTokenDiff(_ a: [String], _ b: [String]) -> [DiffOp] {
        // Split by newline anchors if large so DP stays O(lineLen^2) fast and accurate
        if a.count * b.count > 900_000 {
            let linesA = a.split(separator: "\n", omittingEmptySubsequences: false).map(Array.init)
            let linesB = b.split(separator: "\n", omittingEmptySubsequences: false).map(Array.init)
            let lineStrA = linesA.map { $0.joined() }
            let lineStrB = linesB.map { $0.joined() }
            let lineOps = lcsDiff(lineStrA, lineStrB)
            var out: [DiffOp] = []
            var ia = 0; var ib = 0
            var k = 0
            while k < lineOps.count {
                if lineOps[k].kind == .unchanged {
                    for t in linesA[ia] { out.append(DiffOp(kind: .unchanged, token: t)) }
                    out.append(DiffOp(kind: .unchanged, token: "\n"))
                    ia += 1; ib += 1; k += 1
                } else if lineOps[k].kind == .removed && k + 1 < lineOps.count && lineOps[k + 1].kind == .added {
                    out.append(contentsOf: lcsDiff(linesA[ia], linesB[ib]))
                    out.append(DiffOp(kind: .unchanged, token: "\n"))
                    ia += 1; ib += 1; k += 2
                } else if lineOps[k].kind == .removed {
                    for t in linesA[ia] { out.append(DiffOp(kind: .removed, token: t)) }
                    out.append(DiffOp(kind: .removed, token: "\n"))
                    ia += 1; k += 1
                } else {
                    for t in linesB[ib] { out.append(DiffOp(kind: .added, token: t)) }
                    out.append(DiffOp(kind: .added, token: "\n"))
                    ib += 1; k += 1
                }
            }
            return out
        }
        return lcsDiff(a, b)
    }

    private static func lcsDiff(_ a: [String], _ b: [String]) -> [DiffOp] {
        let n = a.count
        let m = b.count
        var dp = Array(repeating: Array(repeating: 0, count: m + 1), count: n + 1)
        if n > 0 && m > 0 {
            for i in stride(from: n - 1, through: 0, by: -1) {
                for j in stride(from: m - 1, through: 0, by: -1) {
                    if a[i] == b[j] {
                        dp[i][j] = dp[i + 1][j + 1] + 1
                    } else {
                        dp[i][j] = max(dp[i + 1][j], dp[i][j + 1])
                    }
                }
            }
        }
        var ops: [DiffOp] = []
        ops.reserveCapacity(n + m)
        var i = 0; var j = 0
        while i < n && j < m {
            if a[i] == b[j] {
                ops.append(DiffOp(kind: .unchanged, token: a[i]))
                i += 1; j += 1
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                ops.append(DiffOp(kind: .removed, token: a[i]))
                i += 1
            } else {
                ops.append(DiffOp(kind: .added, token: b[j]))
                j += 1
            }
        }
        while i < n { ops.append(DiffOp(kind: .removed, token: a[i])); i += 1 }
        while j < m { ops.append(DiffOp(kind: .added, token: b[j])); j += 1 }
        return ops
    }

    private static func detectTamperRisks(segments: [ContractDiffSegment]) -> [String] {
        var alerts: [String] = []
        let negWords = ["不", "无", "免", "非", "未", "禁止", "不得"]
        for seg in segments where seg.kind != .unchanged {
            let combined = seg.oldText + seg.newText
            let hasDigits = combined.contains(where: { $0.isNumber }) || combined.contains(where: { "零壹贰叁肆伍陆柒捌玖拾佰仟万亿".contains($0) })
            if seg.kind == .modified && hasDigits {
                let o = seg.oldText.replacingOccurrences(of: "\n", with: "")
                let n = seg.newText.replacingOccurrences(of: "\n", with: "")
                alerts.append("数值/金额或日期变更：「\(o)」→「\(n)」")
            } else if negWords.contains(where: { seg.oldText.contains($0) != seg.newText.contains($0) }) {
                let o = seg.oldText.replacingOccurrences(of: "\n", with: "")
                let n = seg.newText.replacingOccurrences(of: "\n", with: "")
                alerts.append("责任/否定语义变动：「\(o.isEmpty ? "（无）" : o)」→「\(n.isEmpty ? "（删除）" : n)」")
            }
            if alerts.count >= 12 { break }
        }
        return alerts
    }

    public static func renderHtmlReport(
        _ report: ContractDiffReport,
        titleA: String = "原版合同",
        titleB: String = "比对版合同"
    ) -> Data {
        func esc(_ s: String) -> String {
            MathChemFormulaRecognizer.xmlEscape(s).replacingOccurrences(of: "\n", with: "<br/>")
        }
        var html = """
        <!DOCTYPE html>
        <html lang="zh-CN">
        <head>
        <meta charset="UTF-8"/>
        <meta name="viewport" content="width=device-width,initial-scale=1.0"/>
        <title>合同防篡改逐字比对报告</title>
        <style>
        body{margin:0;padding:24px;background:#f8fafc;color:#0f172a;font-family:-apple-system,"PingFang SC",sans-serif;line-height:1.75}
        .wrap{max-width:920px;margin:0 auto}
        .card{background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:20px;margin-bottom:16px}
        .del{background:#fee2e2;color:#b91c1c;text-decoration:line-through;padding:1px 3px;border-radius:4px}
        .add{background:#dcfce7;color:#15803d;text-decoration:underline;padding:1px 3px;border-radius:4px}
        .mod{background:#fef3c7;color:#b45309;font-weight:600;padding:1px 4px;border-radius:4px}
        .alert{background:#fffbeb;border-left:4px solid #d97706;padding:8px 12px;margin:6px 0;font-size:14px;color:#92400e}
        </style>
        </head>
        <body><div class="wrap">
        <div class="card">
          <h2 style="margin:0 0 8px 0">合同防篡改逐字比对报告</h2>
          <p style="margin:0;color:#475569;font-size:14px">基准文档：\(esc(titleA)) · 比对文档：\(esc(titleB))</p>
          <p style="margin:8px 0 0 0;font-size:14px"><strong>全文一致性：\(String(format: "%.1f%%", report.similarityPct))</strong> · 修改 \(report.modifiedCount) 处 · 新增 \(report.addedCharCount) 字 · 删除 \(report.removedCharCount) 字</p>
        </div>
        """

        if !report.riskAlerts.isEmpty {
            html += "<div class=\"card\"><h3 style=\"margin:0 0 8px 0;color:#b45309\">重点风险条款提醒（\(report.riskAlerts.count) 项）</h3>"
            for alert in report.riskAlerts {
                html += "<div class=\"alert\">\(esc(alert))</div>"
            }
            html += "</div>"
        }

        html += "<div class=\"card\"><h3 style=\"margin:0 0 12px 0\">逐字差异标注全文</h3><div>"
        for seg in report.segments {
            switch seg.kind {
            case .unchanged:
                html += "<span>\(esc(seg.newText))</span>"
            case .removed:
                html += "<span class=\"del\">\(esc(seg.oldText))</span>"
            case .added:
                html += "<span class=\"add\">\(esc(seg.newText))</span>"
            case .modified:
                html += "<span class=\"mod\">[原：\(esc(seg.oldText)) → 改：\(esc(seg.newText))]</span>"
            }
        }
        html += "</div></div></div></body></html>"
        return Data(html.utf8)
    }

    public static func buildDocxReport(
        _ report: ContractDiffReport,
        titleA: String = "原版合同",
        titleB: String = "比对版合同"
    ) -> Data {
        var paragraphs: [String] = [
            "## 比对摘要",
            "基准文档：\(titleA)    比对文档：\(titleB)",
            String(format: "全文一致性：%.1f%%（修改 %d 处 · 新增 %d 字 · 删除 %d 字）", report.similarityPct, report.modifiedCount, report.addedCharCount, report.removedCharCount)
        ]
        if !report.riskAlerts.isEmpty {
            paragraphs.append("## 重点篡改风险提醒")
            for (idx, a) in report.riskAlerts.enumerated() {
                paragraphs.append("\(idx + 1). \(a)")
            }
        }
        paragraphs.append("## 逐字核验全文")
        var bodyLine = ""
        for seg in report.segments {
            switch seg.kind {
            case .unchanged:
                bodyLine += seg.newText
            case .removed:
                bodyLine += "【删除：\(seg.oldText)】"
            case .added:
                bodyLine += "【新增：\(seg.newText)】"
            case .modified:
                bodyLine += "【变更：\(seg.oldText) → \(seg.newText)】"
            }
        }
        paragraphs.append(contentsOf: bodyLine.components(separatedBy: "\n").filter { !$0.isEmpty })

        var changeRows: [[String]] = [["序号", "变更类型", "原文内容", "新文内容"]]
        var seq = 1
        for seg in report.segments where seg.kind != .unchanged {
            let label: String
            switch seg.kind {
            case .removed: label = "删除"
            case .added: label = "新增"
            case .modified: label = "修改"
            case .unchanged: label = "一致"
            }
            changeRows.append([
                String(seq),
                label,
                seg.oldText.replacingOccurrences(of: "\n", with: " "),
                seg.newText.replacingOccurrences(of: "\n", with: " ")
            ])
            seq += 1
        }
        let table = changeRows.count > 1 ? [RecognizedTable(rows: changeRows, columnCount: 4)] : []
        return OfficeOpenXmlExporter.buildDocx(
            title: "合同防篡改逐字比对报告",
            paragraphs: paragraphs,
            tables: table,
            includeImages: false
        )
    }
}

// MARK: - 8. Vertical Pro Tool 3: Photo Object Counter (钢管 / 原木 / 药片 / 零件)

public enum ObjectCountPreset: String, CaseIterable, Codable, Sendable {
    case steelPipes
    case timberLogs
    case pills
    case hardwareParts

    public var label: String {
        switch self {
        case .steelPipes: return "钢管端面"
        case .timberLogs: return "原木木材"
        case .pills: return "药片胶囊"
        case .hardwareParts: return "工业零件"
        }
    }
}

public struct DetectedCountMarker: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var index: Int
    public var normX: Double
    public var normY: Double
    public var normRadius: Double
    public var isManual: Bool

    public init(
        id: String = UUID().uuidString,
        index: Int,
        normX: Double,
        normY: Double,
        normRadius: Double = 0.028,
        isManual: Bool = false
    ) {
        self.id = id
        self.index = index
        self.normX = max(0.0, min(1.0, normX))
        self.normY = max(0.0, min(1.0, normY))
        self.normRadius = max(0.008, min(0.25, normRadius))
        self.isManual = isManual
    }
}

public enum PhotoObjectCounterEngine {

    public static func detectObjectsRgba(
        rgba: Data,
        width: Int,
        height: Int,
        preset: ObjectCountPreset = .pills,
        sensitivity: Double = 0.5
    ) -> [DetectedCountMarker] {
        guard width >= 12, height >= 12, rgba.count >= width * height * 4 else { return [] }

        // Downsample to fast working resolution (max edge 200 px)
        let maxWork = 200
        let scale = min(1.0, Double(maxWork) / Double(max(width, height)))
        let dw = max(12, Int((Double(width) * scale).rounded()))
        let dh = max(12, Int((Double(height) * scale).rounded()))
        let total = dw * dh

        var luma = [Double](repeating: 0, count: total)
        var chroma = [Double](repeating: 0, count: total)
        rgba.withUnsafeBytes { raw in
            guard let src = raw.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for y in 0..<dh {
                let sy = min(height - 1, (y * height) / dh)
                for x in 0..<dw {
                    let sx = min(width - 1, (x * width) / dw)
                    let o = (sy * width + sx) * 4
                    let r = Double(src[o]); let g = Double(src[o + 1]); let b = Double(src[o + 2])
                    let idx = y * dw + x
                    luma[idx] = r * 0.299 + g * 0.587 + b * 0.114
                    chroma[idx] = max(r, g, b) - min(r, g, b)
                }
            }
        }

        // Estimate background luma & chroma from outer border ring
        var borderL: [Double] = []
        var borderC: [Double] = []
        for y in 0..<dh {
            for x in 0..<dw where x < 2 || x >= dw - 2 || y < 2 || y >= dh - 2 {
                let idx = y * dw + x
                borderL.append(luma[idx])
                borderC.append(chroma[idx])
            }
        }
        borderL.sort(); borderC.sort()
        let bgL = borderL.isEmpty ? 128.0 : borderL[borderL.count / 2]
        let bgC = borderC.isEmpty ? 10.0 : borderC[borderC.count / 2]

        // Build foreground salience map + multi-scale DoG blob response so both separated blobs AND touching pipes/logs peak at centers
        let clampedSens = max(0.05, min(0.95, sensitivity))
        let fgThresh = 46.0 - clampedSens * 28.0 // 18..44

        var fgMask = [Bool](repeating: false, count: total)
        var salience = [Double](repeating: 0, count: total)
        for i in 0..<total {
            let diff = abs(luma[i] - bgL) + abs(chroma[i] - bgC) * 0.65
            salience[i] = diff
            fgMask[i] = diff >= fgThresh
        }

        // Compute chessboard/chamfer distance transform inside foreground so touching round objects peak at their centers
        var dist = [Double](repeating: 0, count: total)
        let inf = Double(dw + dh)
        for i in 0..<total {
            dist[i] = fgMask[i] ? inf : 0.0
        }
        for y in 0..<dh {
            for x in 0..<dw where fgMask[y * dw + x] {
                let idx = y * dw + x
                var best = dist[idx]
                if x > 0 { best = min(best, dist[idx - 1] + 1.0) } else { best = min(best, 1.0) }
                if y > 0 { best = min(best, dist[idx - dw] + 1.0) } else { best = min(best, 1.0) }
                if x > 0 && y > 0 { best = min(best, dist[idx - dw - 1] + 1.414) }
                if x + 1 < dw && y > 0 { best = min(best, dist[idx - dw + 1] + 1.414) }
                dist[idx] = best
            }
        }
        for y in stride(from: dh - 1, through: 0, by: -1) {
            for x in stride(from: dw - 1, through: 0, by: -1) where fgMask[y * dw + x] {
                let idx = y * dw + x
                var best = dist[idx]
                if x + 1 < dw { best = min(best, dist[idx + 1] + 1.0) } else { best = min(best, 1.0) }
                if y + 1 < dh { best = min(best, dist[idx + dw] + 1.0) } else { best = min(best, 1.0) }
                if x + 1 < dw && y + 1 < dh { best = min(best, dist[idx + dw + 1] + 1.414) }
                if x > 0 && y + 1 < dh { best = min(best, dist[idx + dw - 1] + 1.414) }
                dist[idx] = best
            }
        }

        // Smooth distance + salience slightly (3x3 box) to suppress single-pixel noise peaks
        var scoreMap = [Double](repeating: 0, count: total)
        let presetMinR: Double = (preset == .timberLogs || preset == .steelPipes) ? 2.0 : 1.5
        for y in 1..<(dh - 1) {
            for x in 1..<(dw - 1) {
                let idx = y * dw + x
                guard dist[idx] >= presetMinR else { continue }
                var sumD = 0.0
                for dy in -1...1 {
                    for dx in -1...1 {
                        sumD += dist[(y + dy) * dw + (x + dx)]
                    }
                }
                scoreMap[idx] = (sumD / 9.0) + salience[idx] * 0.015
            }
        }

        struct CandidatePeak {
            let x: Int
            let y: Int
            let radius: Double
            let score: Double
        }

        var peaks: [CandidatePeak] = []
        for y in 2..<(dh - 2) {
            for x in 2..<(dw - 2) {
                let idx = y * dw + x
                let s = scoreMap[idx]
                guard s > 0 else { continue }
                var isMax = true
                for dy in -2...2 {
                    for dx in -2...2 where !(dx == 0 && dy == 0) {
                        if scoreMap[(y + dy) * dw + (x + dx)] > s {
                            isMax = false
                            break
                        }
                    }
                    if !isMax { break }
                }
                if isMax {
                    peaks.append(CandidatePeak(x: x, y: y, radius: max(2.0, dist[idx]), score: s))
                }
            }
        }

        // Non-maximum suppression (NMS) sorted by peak score
        peaks.sort { $0.score > $1.score }
        var accepted: [CandidatePeak] = []
        for cand in peaks {
            let minSep = max(3.2, cand.radius * 1.35)
            let overlaps = accepted.contains { ex in
                let d = hypot(Double(cand.x - ex.x), Double(cand.y - ex.y))
                return d < max(minSep, ex.radius * 1.25)
            }
            if !overlaps {
                accepted.append(cand)
                if accepted.count >= 500 { break }
            }
        }

        // Sort markers top-to-bottom, left-to-right for intuitive human visual verification
        let rowBand = max(4.0, Double(dh) * 0.06)
        accepted.sort { a, b in
            let bandA = Int(Double(a.y) / rowBand)
            let bandB = Int(Double(b.y) / rowBand)
            return bandA == bandB ? a.x < b.x : bandA < bandB
        }

        let minDim = Double(min(dw, dh))
        return accepted.enumerated().map { idx, p in
            DetectedCountMarker(
                id: "cnt_\(idx + 1)",
                index: idx + 1,
                normX: (Double(p.x) + 0.5) / Double(dw),
                normY: (Double(p.y) + 0.5) / Double(dh),
                normRadius: max(0.014, min(0.14, p.radius / max(1.0, minDim))),
                isManual: false
            )
        }
    }

    /// Tapping inside an existing marker deletes & renumbers 1..N; tapping empty space appends a manual marker.
    public static func toggleOrAddMarker(
        markers: [DetectedCountMarker],
        tapNormX: Double,
        tapNormY: Double,
        defaultRadius: Double = 0.026
    ) -> (markers: [DetectedCountMarker], added: Bool) {
        let tx = max(0.0, min(1.0, tapNormX))
        let ty = max(0.0, min(1.0, tapNormY))

        if let hitIdx = markers.indices.min(by: { i, j in
            hypot(markers[i].normX - tx, markers[i].normY - ty) < hypot(markers[j].normX - tx, markers[j].normY - ty)
        }) {
            let hit = markers[hitIdx]
            let hitThresh = max(0.032, hit.normRadius * 1.25)
            if hypot(hit.normX - tx, hit.normY - ty) <= hitThresh {
                var remaining = markers
                remaining.remove(at: hitIdx)
                for i in remaining.indices {
                    remaining[i].index = i + 1
                }
                return (remaining, false)
            }
        }

        var updated = markers
        updated.append(DetectedCountMarker(
            id: "manual_\(UUID().uuidString.prefix(8))",
            index: updated.count + 1,
            normX: tx,
            normY: ty,
            normRadius: defaultRadius,
            isManual: true
        ))
        return (updated, true)
    }
}

// MARK: - 9. Vertical Pro Tool 4: Business Card Extractor & RFC 2426 vCard 3.0 Builder

public struct BusinessCardContact: Codable, Equatable, Sendable {
    public var fullName: String
    public var jobTitle: String
    public var company: String
    public var department: String
    public var mobilePhones: [String]
    public var workPhones: [String]
    public var emails: [String]
    public var website: String
    public var address: String
    public var note: String

    public init(
        fullName: String = "",
        jobTitle: String = "",
        company: String = "",
        department: String = "",
        mobilePhones: [String] = [],
        workPhones: [String] = [],
        emails: [String] = [],
        website: String = "",
        address: String = "",
        note: String = ""
    ) {
        self.fullName = fullName
        self.jobTitle = jobTitle
        self.company = company
        self.department = department
        self.mobilePhones = mobilePhones
        self.workPhones = workPhones
        self.emails = emails
        self.website = website
        self.address = address
        self.note = note
    }
}

public enum BusinessCardExtractor {

    private static let titleKeywords = [
        "董事长", "总裁", "副总裁", "总经理", "副总经理", "总监", "经理", "主管", "工程师",
        "架构师", "顾问", "合伙人", "主任", "院长", "教授", "研究员", "设计师", "律师",
        "CEO", "CTO", "CFO", "COO", "VP", "Director", "Manager", "Engineer", "Architect", "Founder", "Partner"
    ]

    private static let companyKeywords = [
        "有限公司", "股份公司", "集团", "科技", "信息", "网络", "软件", "研究院", "事务所", "工作室", "银行",
        "Inc.", "Ltd.", "LLC", "Corp.", "Corporation", "Company", "Technologies", "Studio"
    ]

    private static let deptKeywords = [
        "事业部", "研发部", "技术部", "市场部", "销售部", "财务部", "运营部", "法务部", "产品部", "中心", "Department", "Division"
    ]

    private static let addressKeywords = [
        "省", "市", "区", "路", "街", "道", "号", "大厦", "广场", "园区", "中心", "楼", "室", "Road", "Street", "Ave", "Suite", "Building"
    ]

    public static func extractBusinessCard(from text: String, lines: [OcrLineBox] = []) -> BusinessCardContact {
        let rawLines = text
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .components(separatedBy: "\n")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }

        var mobiles: [String] = []
        var landlines: [String] = []
        var emails: [String] = []
        var website = ""
        var company = ""
        var dept = ""
        var jobTitle = ""
        var address = ""
        var fullName = ""

        if let emailRe = try? NSRegularExpression(pattern: #"([A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,})"#) {
            let ns = text as NSString
            for m in emailRe.matches(in: text, range: NSRange(location: 0, length: ns.length)) {
                let em = ns.substring(with: m.range(at: 1))
                if !emails.contains(em) { emails.append(em) }
            }
        }

        if let urlRe = try? NSRegularExpression(pattern: #"(?:https?://|www\.)[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=%]+"#, options: [.caseInsensitive]) {
            let ns = text as NSString
            for m in urlRe.matches(in: text, range: NSRange(location: 0, length: ns.length)) {
                let cand = ns.substring(with: m.range(at: 0))
                if !cand.contains("@") {
                    website = cand.hasPrefix("http") ? cand : "https://\(cand)"
                    break
                }
            }
        }

        if let mobRe = try? NSRegularExpression(pattern: #"(?:\+?86[- ]?)?(1[3-9]\d[- ]?\d{4}[- ]?\d{4})"#) {
            let ns = text as NSString
            for m in mobRe.matches(in: text, range: NSRange(location: 0, length: ns.length)) {
                let digits = ns.substring(with: m.range(at: 1)).filter { $0.isNumber }
                if digits.count == 11 && !mobiles.contains(digits) {
                    mobiles.append(digits)
                }
            }
        }

        if let telRe = try? NSRegularExpression(pattern: #"(?:0\d{2,3}[-\s]?\d{7,8}|\+\d{1,3}[-\s]\d{2,4}[-\s]\d{4,8})"#) {
            let ns = text as NSString
            for m in telRe.matches(in: text, range: NSRange(location: 0, length: ns.length)) {
                let rawTel = ns.substring(with: m.range(at: 0)).trimmingCharacters(in: .whitespaces)
                let onlyDigits = rawTel.filter { $0.isNumber }
                if !mobiles.contains(onlyDigits) && !landlines.contains(rawTel) {
                    landlines.append(rawTel)
                }
            }
        }

        for line in rawLines {
            let clean = stripFieldPrefix(line)
            if company.isEmpty && companyKeywords.contains(where: { clean.localizedCaseInsensitiveContains($0) }) {
                company = clean
                continue
            }
            if address.isEmpty && (line.hasPrefix("地址") || line.lowercased().hasPrefix("addr") || countMatches(clean, in: addressKeywords) >= 2) {
                if !companyKeywords.contains(where: { clean.hasSuffix($0) }) {
                    address = clean
                    continue
                }
            }
            if jobTitle.isEmpty && titleKeywords.contains(where: { clean.localizedCaseInsensitiveContains($0) }) {
                // Handle "张三  技术总监" on the same line
                let parts = clean.components(separatedBy: CharacterSet(charactersIn: " |｜/·\t")).filter { !$0.isEmpty }
                if parts.count >= 2, isLikelyPersonName(parts[0]), fullName.isEmpty {
                    fullName = parts[0]
                    jobTitle = parts.dropFirst().joined(separator: " ")
                } else {
                    jobTitle = clean
                }
                continue
            }
            if dept.isEmpty && deptKeywords.contains(where: { clean.localizedCaseInsensitiveContains($0) }) {
                dept = clean
                continue
            }
        }

        // Find person name from remaining short clean lines (or largest font box in `lines`)
        if fullName.isEmpty {
            let tallCandidates = lines
                .sorted { ($0.bottom - $0.top) > ($1.bottom - $1.top) }
                .map { stripFieldPrefix($0.text) }
            for cand in tallCandidates + rawLines.map(stripFieldPrefix) {
                if isLikelyPersonName(cand) && cand != company && cand != jobTitle && cand != dept {
                    fullName = cand
                    break
                }
            }
        }

        return BusinessCardContact(
            fullName: fullName,
            jobTitle: jobTitle,
            company: company,
            department: dept,
            mobilePhones: mobiles,
            workPhones: landlines,
            emails: emails,
            website: website,
            address: address
        )
    }

    /// Generates an RFC 2426 compliant `.vcf` vCard 3.0 UTF-8 payload.
    public static func buildVCard30(_ contact: BusinessCardContact) -> Data {
        func esc(_ raw: String) -> String {
            raw.replacingOccurrences(of: "\\", with: "\\\\")
                .replacingOccurrences(of: "\r\n", with: "\\n")
                .replacingOccurrences(of: "\n", with: "\\n")
                .replacingOccurrences(of: ";", with: "\\;")
                .replacingOccurrences(of: ",", with: "\\,")
                .trimmingCharacters(in: .whitespacesAndNewlines)
        }

        let fn = contact.fullName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? "未命名联系人"
            : contact.fullName.trimmingCharacters(in: .whitespacesAndNewlines)
        let (family, given) = splitStructuredName(fn)

        var lines: [String] = [
            "BEGIN:VCARD",
            "VERSION:3.0",
            "N:\(esc(family));\(esc(given));;;",
            "FN:\(esc(fn))"
        ]

        let comp = esc(contact.company)
        let dept = esc(contact.department)
        if !comp.isEmpty || !dept.isEmpty {
            lines.append(dept.isEmpty ? "ORG:\(comp)" : "ORG:\(comp);\(dept)")
        }
        if !contact.jobTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            lines.append("TITLE:\(esc(contact.jobTitle))")
        }
        for mob in contact.mobilePhones where !mob.trimmingCharacters(in: .whitespaces).isEmpty {
            lines.append("TEL;TYPE=CELL,VOICE:\(esc(mob))")
        }
        for work in contact.workPhones where !work.trimmingCharacters(in: .whitespaces).isEmpty {
            lines.append("TEL;TYPE=WORK,VOICE:\(esc(work))")
        }
        for (idx, em) in contact.emails.enumerated() where !em.trimmingCharacters(in: .whitespaces).isEmpty {
            let pref = idx == 0 ? ",PREF" : ""
            lines.append("EMAIL;TYPE=INTERNET\(pref):\(esc(em))")
        }
        if !contact.website.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            lines.append("URL:\(esc(contact.website))")
        }
        if !contact.address.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            lines.append("ADR;TYPE=WORK:;;\(esc(contact.address));;;;")
        }
        if !contact.note.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            lines.append("NOTE:\(esc(contact.note))")
        }
        lines.append("END:VCARD")

        let folded = lines.map(foldVCardLine75Octets).joined(separator: "\r\n") + "\r\n"
        return Data(folded.utf8)
    }

    private static func foldVCardLine75Octets(_ line: String) -> String {
        guard line.utf8.count > 75 else { return line }
        var out = ""
        var currentBytes = 0
        for ch in line {
            let bCount = String(ch).utf8.count
            if currentBytes + bCount > 74 {
                out += "\r\n "
                currentBytes = 1
            }
            out.append(ch)
            currentBytes += bCount
        }
        return out
    }

    private static func splitStructuredName(_ fn: String) -> (family: String, given: String) {
        if fn.contains(" ") {
            let parts = fn.split(separator: " ").map(String.init)
            if parts.count >= 2 {
                return (parts.last ?? "", parts.dropLast().joined(separator: " "))
            }
        }
        let chars = Array(fn)
        let allHan = !chars.isEmpty && chars.allSatisfy { c in
            guard let v = c.unicodeScalars.first?.value else { return false }
            return (0x4E00...0x9FFF).contains(v)
        }
        if allHan && chars.count >= 2 && chars.count <= 4 {
            let compoundSurnames: Set<String> = ["欧阳", "司马", "上官", "诸葛", "皇甫", "慕容", "宇文", "长孙"]
            if chars.count >= 3 {
                let prefix2 = String(chars[0...1])
                if compoundSurnames.contains(prefix2) {
                    return (prefix2, String(chars.dropFirst(2)))
                }
            }
            return (String(chars[0]), String(chars.dropFirst()))
        }
        return (fn, "")
    }

    private static func stripFieldPrefix(_ raw: String) -> String {
        let prefixes = ["姓名", "联系人", "职务", "职位", "公司", "单位", "部门", "地址", "电话", "手机", "邮箱", "网址", "Name", "Title", "Tel", "Mobile", "Email", "Addr", "Address"]
        var s = raw.trimmingCharacters(in: .whitespaces)
        for p in prefixes {
            if s.lowercased().hasPrefix(p.lowercased()) {
                let after = s.dropFirst(p.count).trimmingCharacters(in: .whitespaces)
                if after.hasPrefix(":") || after.hasPrefix("：") {
                    s = String(after.dropFirst()).trimmingCharacters(in: .whitespaces)
                    break
                }
            }
        }
        return s
    }

    private static func countMatches(_ text: String, in keywords: [String]) -> Int {
        keywords.filter { text.localizedCaseInsensitiveContains($0) }.count
    }

    private static func isLikelyPersonName(_ s: String) -> Bool {
        guard !s.isEmpty, !s.contains("@"), !s.contains(where: { $0.isNumber }) else { return false }
        if companyKeywords.contains(where: { s.localizedCaseInsensitiveContains($0) }) { return false }
        if titleKeywords.contains(where: { s.localizedCaseInsensitiveContains($0) }) { return false }
        if deptKeywords.contains(where: { s.localizedCaseInsensitiveContains($0) }) { return false }
        let chars = Array(s)
        let allHan = chars.allSatisfy { c in
            guard let v = c.unicodeScalars.first?.value else { return false }
            return (0x4E00...0x9FFF).contains(v) || c == "·"
        }
        if allHan && (2...4).contains(chars.count) { return true }
        let words = s.split(separator: " ")
        if (2...3).contains(words.count) && s.count <= 28 && words.allSatisfy({ w in
            guard let first = w.first else { return false }
            return first.isUppercase && w.allSatisfy({ $0.isASCII && ($0.isLetter || $0 == "." || $0 == "-") })
        }) {
            return true
        }
        return false
    }
}
