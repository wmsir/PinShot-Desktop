import CryptoKit
import Foundation

// ============================================================================
// 1. Offline Smart PII Redaction Engine (GB 11643-1999, Luhn, Phone, Email, IP, API Token, Amount)
// ============================================================================
public enum PiiRedactionEngine {
    private static let idWeights = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2]
    private static let idCheck: [Character] = Array("10X98765432")
    private static let tokenPrefixes = ["sk-", "ghp_", "gho_", "github_pat_", "AKIA", "AIza", "xoxb-", "xoxp-"]

    public static func isValidCnIdCard(_ candidate: String) -> Bool {
        let chars = Array(candidate)
        guard chars.count == 18 else { return false }
        for i in 0..<17 where !chars[i].isASCII || !chars[i].isNumber { return false }
        let last = Character(String(chars[17]).uppercased())
        guard (last.isASCII && last.isNumber) || last == "X" else { return false }
        guard let y = Int(String(chars[6..<10])), (1900...2099).contains(y),
              let m = Int(String(chars[10..<12])), (1...12).contains(m),
              let d = Int(String(chars[12..<14])), (1...31).contains(d) else { return false }
        var sum = 0
        for i in 0..<17 { sum += (Int(String(chars[i])) ?? 0) * idWeights[i] }
        return idCheck[sum % 11] == last
    }

    public static func isValidLuhnCard(_ digits: String) -> Bool {
        let chars = Array(digits)
        guard (16...19).contains(chars.count), chars.allSatisfy({ $0.isASCII && $0.isNumber }) else { return false }
        if chars.allSatisfy({ $0 == chars[0] }) { return false }
        guard "23456".contains(chars[0]) else { return false }
        var sum = 0
        var dbl = false
        for ch in chars.reversed() {
            var d = Int(String(ch)) ?? 0
            if dbl { d *= 2; if d > 9 { d -= 9 } }
            sum += d
            dbl.toggle()
        }
        return sum % 10 == 0
    }

    public static func maskPreview(_ raw: String) -> String {
        let t = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.count <= 6 ? "******" : "\(t.prefix(3))****\(t.suffix(3))"
    }

    private struct SpanHit { let start: Int; let end: Int; let cat: PiiCategory; let conf: Double }

    public static func detectPiiInOcrBlocks(_ blocks: [OcrTextBlock], imageWidth: Int, imageHeight: Int) -> [PiiMatchItem] {
        guard !blocks.isEmpty, imageWidth > 0, imageHeight > 0 else { return [] }
        var out: [PiiMatchItem] = []
        for blk in blocks where !blk.text.isEmpty && blk.bounds.width > 0 && blk.bounds.height > 0 {
            let chars = Array(blk.text)
            let n = chars.count
            var spans: [SpanHit] = []

            // API tokens
            for pfx in tokenPrefixes {
                let pChars = Array(pfx)
                var i = 0
                while i + pChars.count <= n {
                    if Array(chars[i..<(i + pChars.count)]) == pChars {
                        var end = i + pChars.count
                        while end < n && (chars[end].isASCII && (chars[end].isLetter || chars[end].isNumber || "_-.".contains(chars[end]))) { end += 1 }
                        if end - i >= (pfx == "AKIA" ? 20 : 18) { spans.append(SpanHit(start: i, end: end, cat: .apiToken, conf: 0.98)) }
                        i = end
                    } else { i += 1 }
                }
            }
            // Regex scans (email, ipv4, amount)
            func regexScan(_ pat: String, _ cat: PiiCategory, _ conf: Double, filter: ((String) -> Bool)? = nil) {
                guard let re = try? NSRegularExpression(pattern: pat) else { return }
                let ns = blk.text as NSString
                for m in re.matches(in: blk.text, range: NSRange(location: 0, length: ns.length)) {
                    guard let swiftRange = Range(m.range, in: blk.text) else { continue }
                    let sub = String(blk.text[swiftRange])
                    if let f = filter, !f(sub) { continue }
                    let sIdx = blk.text.distance(from: blk.text.startIndex, to: swiftRange.lowerBound)
                    let eIdx = blk.text.distance(from: blk.text.startIndex, to: swiftRange.upperBound)
                    spans.append(SpanHit(start: sIdx, end: eIdx, cat: cat, conf: conf))
                }
            }
            regexScan(#"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}"#, .email, 0.96)
            regexScan(#"(?<![A-Za-z0-9.])\d{1,3}(?:\.\d{1,3}){3}(?![A-Za-z0-9.])"#, .ipv4, 0.92) { ip in
                let parts = ip.split(separator: ".")
                return parts.count == 4 && parts.allSatisfy { Int($0).map { (0...255).contains($0) } ?? false }
            }
            regexScan(#"[¥￥$]\s*\d[\d,]*(?:\.\d{1,2})?"#, .amount, 0.88)

            // CN ID cards
            if n >= 18 {
                for i in 0...(n - 18) {
                    if i > 0 && isAsciiAlnum(chars[i - 1]) { continue }
                    if i + 18 < n && isAsciiAlnum(chars[i + 18]) { continue }
                    let sub = String(chars[i..<(i + 18)])
                    if isValidCnIdCard(sub) { spans.append(SpanHit(start: i, end: i + 18, cat: .idCard, conf: 0.99)) }
                }
            }
            // Bank cards
            var bi = 0
            while bi < n {
                if !(chars[bi].isASCII && chars[bi].isNumber) || (bi > 0 && isAsciiAlnum(chars[bi - 1])) { bi += 1; continue }
                var j = bi; var digits = ""
                while j < n && digits.count <= 19 {
                    if chars[j].isASCII && chars[j].isNumber { digits.append(chars[j]); j += 1 }
                    else if (chars[j] == " " || chars[j] == "-") && j + 1 < n && chars[j + 1].isASCII && chars[j + 1].isNumber { j += 1 }
                    else { break }
                }
                if (j == n || !isAsciiAlnum(chars[j])) && isValidLuhnCard(digits) {
                    spans.append(SpanHit(start: bi, end: j, cat: .bankCard, conf: 0.95)); bi = j
                } else { bi += 1 }
            }
            // CN Phones
            var pi = 0
            while pi < n {
                if chars[pi] != "1" || (pi > 0 && isAsciiAlnum(chars[pi - 1])) { pi += 1; continue }
                var j = pi; var digits = ""
                while j < n && digits.count < 11 {
                    if chars[j].isASCII && chars[j].isNumber { digits.append(chars[j]); j += 1 }
                    else if (chars[j] == " " || chars[j] == "-") && (digits.count == 3 || digits.count == 7) { j += 1 }
                    else { break }
                }
                if digits.count == 11 && (j == n || !isAsciiAlnum(chars[j])) && "3456789".contains(Array(digits)[1]) {
                    spans.append(SpanHit(start: pi, end: j, cat: .phone, conf: 0.94)); pi = j
                } else { pi += 1 }
            }

            spans.sort { $0.start == $1.start ? ($0.end - $0.start) > ($1.end - $1.start) : $0.start < $1.start }
            var accepted: [SpanHit] = []
            for s in spans where !accepted.contains(where: { s.start < $0.end && s.end > $0.start }) {
                accepted.append(s)
            }
            let total = Double(max(1, n))
            for hit in accepted {
                let raw = String(chars[hit.start..<hit.end])
                let rx0 = Int((Double(blk.bounds.x) + Double(blk.bounds.width) * (Double(hit.start) / total)).rounded()) - 4
                let rx1 = Int((Double(blk.bounds.x) + Double(blk.bounds.width) * (Double(hit.end) / total)).rounded()) + 4
                let x = max(0, min(imageWidth - 1, rx0))
                let y = max(0, min(imageHeight - 1, blk.bounds.y - 2))
                let w = max(8, min(imageWidth - x, rx1 - x))
                let h = max(8, min(imageHeight - y, blk.bounds.height + 4))
                out.append(PiiMatchItem(category: hit.cat, maskedPreview: maskPreview(raw), rect: RectAreaInt(x: x, y: y, width: w, height: h), confidence: hit.conf))
            }
        }
        return out
    }

    private static func isAsciiAlnum(_ c: Character) -> Bool {
        c.isASCII && (c.isLetter || c.isNumber)
    }
}

// ============================================================================
// 2. Offline QR Payload Parser
// ============================================================================
public enum QrPayloadParser {
    public struct WifiQrInfo: Equatable, Sendable {
        public let ssid: String
        public let password: String
        public let securityType: String
        public let hidden: Bool
    }

    public static func isSafeHttpUrl(_ raw: String) -> Bool {
        let t = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty, t.count <= 2048, !t.contains("\\"),
              !t.contains(where: { $0.isWhitespace || $0.isNewline }) else { return false }
        guard let url = URL(string: t),
              let scheme = url.scheme?.lowercased(), (scheme == "http" || scheme == "https"),
              let host = url.host, !host.isEmpty,
              url.user == nil, url.password == nil else { return false }
        return true
    }

    public static func parseWifiQrPayload(_ raw: String) -> WifiQrInfo? {
        let t = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard t.uppercased().hasPrefix("WIFI:") else { return nil }
        let body = String(t.dropFirst(5))
        var tokens: [String] = []
        var cur = ""
        var esc = false
        for ch in body {
            if esc { cur.append("\\"); cur.append(ch); esc = false }
            else if ch == "\\" { esc = true }
            else if ch == ";" { tokens.append(cur); cur = "" }
            else { cur.append(ch) }
        }
        if !cur.isEmpty { tokens.append(cur) }

        func unesc(_ s: String) -> String {
            var res = ""; var e = false
            for c in s {
                if e { res.append(c); e = false }
                else if c == "\\" { e = true }
                else { res.append(c) }
            }
            return res
        }

        var ssid = ""; var pass = ""; var sec = "WPA"; var hidden = false
        for tok in tokens {
            guard let idx = tok.firstIndex(of: ":") else { continue }
            let k = tok[..<idx].uppercased()
            let v = unesc(String(tok[tok.index(after: idx)...]))
            switch k {
            case "S": ssid = v
            case "P": pass = v
            case "T": if !v.isEmpty { sec = v }
            case "H": hidden = v.lowercased() == "true" || v == "1"
            default: break
            }
        }
        return ssid.isEmpty ? nil : WifiQrInfo(ssid: ssid, password: pass, securityType: sec, hidden: hidden)
    }

    public static func parseQrPayload(_ rawValue: String, scanTypeLabel: String = "QR 二维码") -> QrDecodedItem {
        let t = rawValue.trimmingCharacters(in: .whitespacesAndNewlines)
        let lbl = scanTypeLabel.isEmpty ? "QR 二维码" : scanTypeLabel
        if let w = parseWifiQrPayload(t) {
            return QrDecodedItem(rawValue: t, kind: .wifi, scanTypeLabel: lbl, displayTitle: "Wi-Fi · \(w.ssid)", wifiSsid: w.ssid, wifiPassword: w.password)
        }
        if isSafeHttpUrl(t) {
            return QrDecodedItem(rawValue: t, kind: .url, scanTypeLabel: lbl, displayTitle: "网页链接", safeHttpUrl: t)
        }
        let low = t.lowercased()
        if low.hasPrefix("mailto:") && low.contains("@") {
            return QrDecodedItem(rawValue: t, kind: .email, scanTypeLabel: lbl, displayTitle: "电子邮箱")
        }
        if low.hasPrefix("tel:") && t.count > 4 {
            return QrDecodedItem(rawValue: t, kind: .phone, scanTypeLabel: lbl, displayTitle: "电话号码")
        }
        return QrDecodedItem(rawValue: t, kind: .text, scanTypeLabel: lbl, displayTitle: "纯文本内容")
    }
}

// ============================================================================
// 3. Color Picker Toolkit (HEX/RGB/HSL/Tailwind + WCAG 2.1 + 9-Step Scale)
// ============================================================================
public enum ColorToolkit {
    public struct TailwindMatch: Equatable, Sendable {
        public let token: String; public let className: String; public let hex: String; public let exact: Bool
    }
    public struct WcagContrastResult: Equatable, Sendable {
        public let onWhite: Double; public let onBlack: Double; public let preferredTextHex: String
        public let whiteLevel: String; public let blackLevel: String
    }
    public struct TintShadeStep: Identifiable, Equatable, Sendable {
        public var id: String { label }
        public let label: String; public let hex: String
    }
    public struct ColorInfo: Equatable, Sendable {
        public let r: Int; public let g: Int; public let b: Int
        public let hex: String; public let rgb: String; public let hsl: String
        public let tailwind: TailwindMatch; public let wcag: WcagContrastResult; public let scale: [TintShadeStep]
    }

    private static let tailwindPalette: [(String, (Int, Int, Int), String)] = [
        ("white", (255, 255, 255), "#FFFFFF"), ("black", (0, 0, 0), "#000000"),
        ("slate-50", (248, 250, 252), "#F8FAFC"), ("slate-400", (148, 163, 184), "#94A3B8"),
        ("slate-800", (30, 41, 59), "#1E293B"), ("slate-900", (15, 23, 42), "#0F172A"),
        ("red-500", (239, 68, 68), "#EF4444"), ("orange-500", (249, 115, 22), "#F97316"),
        ("amber-500", (245, 158, 11), "#F59E0B"), ("emerald-500", (16, 185, 129), "#10B981"),
        ("teal-500", (20, 184, 166), "#14B8A6"), ("cyan-500", (6, 182, 212), "#06B6D4"),
        ("sky-400", (56, 189, 248), "#38BDF8"), ("blue-500", (59, 130, 246), "#3B82F6"),
        ("blue-600", (37, 99, 235), "#2563EB"), ("indigo-500", (99, 102, 241), "#6366F1"),
        ("purple-500", (168, 85, 247), "#A855F7"), ("pink-500", (236, 72, 153), "#EC4899"),
        ("rose-500", (244, 63, 94), "#F43F5E")
    ]

    public static func rgbToHex(_ r: Int, _ g: Int, _ b: Int) -> String {
        String(format: "#%02X%02X%02X", max(0, min(255, r)), max(0, min(255, g)), max(0, min(255, b)))
    }

    public static func rgbToHslString(_ r: Int, _ g: Int, _ b: Int) -> String {
        let rn = Double(max(0, min(255, r))) / 255.0
        let gn = Double(max(0, min(255, g))) / 255.0
        let bn = Double(max(0, min(255, b))) / 255.0
        let maxV = max(rn, gn, bn); let minV = min(rn, gn, bn); let delta = maxV - minV
        let l = (maxV + minV) / 2.0
        var h = 0.0; var s = 0.0
        if delta > 0.0001 {
            s = delta / (1.0 - abs(2.0 * l - 1.0))
            if maxV == rn { h = 60.0 * (((gn - bn) / delta).truncatingRemainder(dividingBy: 6.0)) }
            else if maxV == gn { h = 60.0 * ((bn - rn) / delta + 2.0) }
            else { h = 60.0 * ((rn - gn) / delta + 4.0) }
            if h < 0 { h += 360.0 }
        }
        return "hsl(\(Int(h.rounded())), \(Int((s * 100).rounded()))%, \(Int((l * 100).rounded()))%)"
    }

    public static func nearestTailwind(_ r: Int, _ g: Int, _ b: Int) -> TailwindMatch {
        var best = tailwindPalette[0]; var bestD = Int.max
        for p in tailwindPalette {
            let dr = r - p.1.0; let dg = g - p.1.1; let db = b - p.1.2
            let d = dr * dr + dg * dg + db * db
            if d < bestD { bestD = d; best = p }
        }
        let hex = rgbToHex(r, g, b)
        return bestD <= 1800
            ? TailwindMatch(token: best.0, className: "bg-\(best.0)", hex: best.2, exact: bestD == 0)
            : TailwindMatch(token: "bg-[\(hex)]", className: "bg-[\(hex)]", hex: hex, exact: false)
    }

    public static func computeWcag(_ r: Int, _ g: Int, _ b: Int) -> WcagContrastResult {
        func ch(_ v: Int) -> Double {
            let s = Double(max(0, min(255, v))) / 255.0
            return s <= 0.03928 ? s / 12.92 : pow((s + 0.055) / 1.055, 2.4)
        }
        let l = 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
        let onW = (((1.05) / (l + 0.05)) * 100).rounded() / 100
        let onB = (((l + 0.05) / 0.05) * 100).rounded() / 100
        func lvl(_ x: Double) -> String { x >= 7.0 ? "AAA" : (x >= 4.5 ? "AA" : "FAIL") }
        return WcagContrastResult(onWhite: onW, onBlack: onB, preferredTextHex: onW >= onB ? "#FFFFFF" : "#0F172A", whiteLevel: lvl(onW), blackLevel: lvl(onB))
    }

    public static func analyze(_ r: Int, _ g: Int, _ b: Int) -> ColorInfo {
        let cr = max(0, min(255, r)); let cg = max(0, min(255, g)); let cb = max(0, min(255, b))
        func mix(_ tr: Int, _ tg: Int, _ tb: Int, _ f: Double) -> String {
            rgbToHex(Int((Double(cr) + Double(tr - cr) * f).rounded()),
                     Int((Double(cg) + Double(tg - cg) * f).rounded()),
                     Int((Double(cb) + Double(tb - cb) * f).rounded()))
        }
        let scale = [
            TintShadeStep(label: "100", hex: mix(255, 255, 255, 0.80)),
            TintShadeStep(label: "200", hex: mix(255, 255, 255, 0.60)),
            TintShadeStep(label: "300", hex: mix(255, 255, 255, 0.40)),
            TintShadeStep(label: "400", hex: mix(255, 255, 255, 0.20)),
            TintShadeStep(label: "500", hex: rgbToHex(cr, cg, cb)),
            TintShadeStep(label: "600", hex: mix(0, 0, 0, 0.18)),
            TintShadeStep(label: "700", hex: mix(0, 0, 0, 0.36)),
            TintShadeStep(label: "800", hex: mix(0, 0, 0, 0.54)),
            TintShadeStep(label: "900", hex: mix(0, 0, 0, 0.72))
        ]
        return ColorInfo(r: cr, g: cg, b: cb, hex: rgbToHex(cr, cg, cb), rgb: "rgb(\(cr), \(cg), \(cb))", hsl: rgbToHslString(cr, cg, cb), tailwind: nearestTailwind(cr, cg, cb), wcag: computeWcag(cr, cg, cb), scale: scale)
    }

    public static func makeSwatch(_ r: Int, _ g: Int, _ b: Int) -> ColorSwatchItem {
        let info = analyze(r, g, b)
        return ColorSwatchItem(id: "sw_\(Int(Date().timeIntervalSince1970 * 1000))_\(r)_\(g)_\(b)", hex: info.hex, rgb: info.rgb, hsl: info.hsl, tailwind: info.tailwind.token)
    }

    public static func formatColorValue(_ item: ColorSwatchItem, format: ColorCopyFormat) -> String {
        switch format {
        case .hex: return item.hex
        case .hexNoHash: return item.hex.hasPrefix("#") ? String(item.hex.dropFirst()) : item.hex
        case .rgb: return item.rgb
        case .hsl: return item.hsl
        case .tailwind: return item.tailwind
        }
    }

    public static func exportSwatchesCss(_ swatches: [ColorSwatchItem]) -> String {
        let lines = swatches.enumerated().map { idx, s in "  --pinshot-color-\(idx + 1): \(s.hex); /* \(s.rgb) · \(s.tailwind) */" }
        return ":root {\n" + lines.joined(separator: "\n") + "\n}"
    }
}

// ============================================================================
// 4. OCR Post-Formatter (CJK Unwrap, Code Indent, Excel Table CSV/TSV/Markdown)
// ============================================================================
public enum OcrPostFormatter {
    public struct FormattedOcrTable: Equatable, Sendable {
        public let rows: [[String]]; public let tsv: String; public let csv: String; public let markdown: String
    }

    private static func isCjk(_ c: Character) -> Bool {
        guard let v = c.unicodeScalars.first?.value else { return false }
        return (0x4E00...0x9FFF).contains(v) || (0x3400...0x4DBF).contains(v) || (0x3000...0x303F).contains(v) || (0xFF00...0xFFEF).contains(v)
    }

    public static func smartRemoveNewlines(_ text: String) -> String {
        let lines = text.components(separatedBy: .newlines).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        var out = ""
        for line in lines {
            if let prev = out.last, let next = line.first {
                if "。！？；：.!?;:".contains(prev) { out.append("\n") }
                else if !(isCjk(prev) && isCjk(next)) { out.append(" ") }
            }
            out.append(line)
        }
        return out
    }

    private static func groupRows(_ blocks: [OcrTextBlock]) -> [[OcrTextBlock]] {
        let sorted = blocks.filter { !$0.text.trimmingCharacters(in: .whitespaces).isEmpty }
            .sorted {
                let ay = Double($0.bounds.y) + Double($0.bounds.height) * 0.5
                let by = Double($1.bounds.y) + Double($1.bounds.height) * 0.5
                return ay == by ? $0.bounds.x < $1.bounds.x : ay < by
            }
        var rows: [(avgY: Double, avgH: Double, items: [OcrTextBlock])] = []
        for b in sorted {
            let h = Double(max(8, b.bounds.height))
            let cy = Double(b.bounds.y) + h * 0.5
            if let idx = rows.indices.min(by: { abs(cy - rows[$0].avgY) < abs(cy - rows[$1].avgY) }),
               abs(cy - rows[idx].avgY) <= max(6.0, min(rows[idx].avgH, h) * 0.6) {
                let n = Double(rows[idx].items.count)
                rows[idx].avgY = (rows[idx].avgY * n + cy) / (n + 1)
                rows[idx].avgH = (rows[idx].avgH * n + h) / (n + 1)
                rows[idx].items.append(b)
            } else {
                rows.append((cy, h, [b]))
            }
        }
        return rows.sorted { $0.avgY < $1.avgY }.map { $0.items.sorted { $0.bounds.x < $1.bounds.x } }
    }

    public static func formatOcrAsCode(_ blocks: [OcrTextBlock]) -> String {
        let rows = groupRows(blocks)
        guard !rows.isEmpty else { return "" }
        let minLeft = rows.compactMap { $0.first?.bounds.x }.min() ?? 0
        return rows.map { row in
            let first = row[0]
            let indent = min(24, max(0, ((first.bounds.x - minLeft) / 16) * 2))
            let body = row.map { $0.text.trimmingCharacters(in: .whitespaces) }.joined(separator: " ")
            return String(repeating: " ", count: indent) + body
        }.joined(separator: "\n")
    }

    public static func normalizeNumber(_ raw: String) -> String {
        var w = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !w.isEmpty else { return w }
        var neg = false
        if w.hasPrefix("(") && w.hasSuffix(")") { neg = true; w = String(w.dropFirst().dropLast()).trimmingCharacters(in: .whitespaces) }
        if w.hasPrefix("-") { neg.toggle(); w = String(w.dropFirst()).trimmingCharacters(in: .whitespaces) }
        let hadCur = w.hasPrefix("¥") || w.hasPrefix("￥") || w.hasPrefix("$") || w.hasSuffix("元")
        w = w.replacingOccurrences(of: "¥", with: "").replacingOccurrences(of: "￥", with: "").replacingOccurrences(of: "$", with: "").replacingOccurrences(of: "元", with: "").trimmingCharacters(in: .whitespaces)
        let clean = w.replacingOccurrences(of: ",", with: "").replacingOccurrences(of: "，", with: "")
        guard Double(clean) != nil else { return raw.trimmingCharacters(in: .whitespacesAndNewlines) }
        if !hadCur && !neg && !w.contains(",") && !clean.contains(".") && (clean.count >= 11 || (clean.count > 1 && clean.hasPrefix("0"))) {
            return raw.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return neg ? "-\(clean)" : clean
    }

    public static func formatOcrAsTable(_ blocks: [OcrTextBlock], cleanNumbers: Bool = true) -> FormattedOcrTable {
        let rows = groupRows(blocks)
        guard !rows.isEmpty else { return FormattedOcrTable(rows: [], tsv: "", csv: "", markdown: "") }
        let rawRows: [[String]] = rows.map { r in
            r.map { cleanNumbers ? normalizeNumber($0.text) : $0.text.trimmingCharacters(in: .whitespaces) }
        }
        let cols = rawRows.map(\.count).max() ?? 1
        let norm = rawRows.map { $0 + Array(repeating: "", count: max(0, cols - $0.count)) }
        let tsv = norm.map { $0.joined(separator: "\t") }.joined(separator: "\n")
        let csv = "\u{FEFF}" + norm.map { row in
            row.map { c in (c.contains(",") || c.contains("\"")) ? "\"\(c.replacingOccurrences(of: "\"", with: "\"\""))\"" : c }.joined(separator: ",")
        }.joined(separator: "\n")
        var md = "| " + norm[0].joined(separator: " | ") + " |\n"
        md += "| " + Array(repeating: "---", count: cols).joined(separator: " | ") + " |"
        for r in norm.dropFirst() { md += "\n| " + r.joined(separator: " | ") + " |" }
        return FormattedOcrTable(rows: norm, tsv: tsv, csv: csv, markdown: md)
    }
}

// ============================================================================
// 5. Smart Clipboard Engine (Classify, Sensitive Auto-Burn, 10 Transforms, Vars)
// ============================================================================
public enum ClipboardStudioEngine {
    public static func sha256Hex(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    public static func classifyText(_ text: String) -> (ClipboardItemKind, String) {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.hasPrefix("#") && (t.count == 4 || t.count == 7) && t.dropFirst().allSatisfy({ $0.isHexDigit }) {
            return (.color, t.uppercased())
        }
        if QrPayloadParser.isSafeHttpUrl(t) { return (.link, "") }
        let markers = ["function ", "const ", "import ", "func ", "class ", "SELECT ", "def ", "=>"]
        if (markers.contains(where: { t.contains($0) }) || (t.hasPrefix("{") && t.hasSuffix("}"))) && t.count >= 20 {
            return (.code, "")
        }
        return (.text, "")
    }

    public static func detectSensitiveText(_ text: String) -> String? {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.contains("-----BEGIN ") && t.contains("PRIVATE KEY-----") { return "私钥凭据" }
        for p in ["sk-", "ghp_", "gho_", "github_pat_", "AKIA", "AIza", "Bearer "] {
            if let r = t.range(of: p), t[r.upperBound...].count >= 14 { return "API 密钥" }
        }
        let compact = String(t.filter { $0.isLetter || $0.isNumber })
        if t.count <= 32 {
            if PiiRedactionEngine.isValidCnIdCard(compact) { return "身份证号" }
            if PiiRedactionEngine.isValidLuhnCard(compact) { return "银行卡号" }
        }
        return nil
    }

    public static func createTextEntry(_ raw: String, autoBurnSec: Int = 300, nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> ClipboardEntryItem {
        let (kind, hex) = classifyText(raw)
        let sens = detectSensitiveText(raw)
        let isSens = sens != nil
        let preview: String
        if isSens {
            let tr = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            preview = tr.count <= 8 ? "••••••••" : "\(tr.prefix(4))••••••••\(tr.suffix(4))"
        } else {
            let tr = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            preview = tr.count <= 200 ? tr : "\(tr.prefix(199))…"
        }
        let exp = (isSens && autoBurnSec > 0) ? (nowMs + Int64(autoBurnSec) * 1000) : 0
        return ClipboardEntryItem(
            id: "cb_\(nowMs)_\(UUID().uuidString.prefix(6))",
            kind: kind,
            contentHash: sha256Hex(Data("cb:text:v1:\(raw)".utf8)),
            textContent: raw,
            previewText: preview,
            colorHex: hex,
            isSensitive: isSens,
            sensitiveLabel: sens ?? "",
            expiresAtMs: exp,
            createdAtMs: nowMs
        )
    }

    public static func purgeExpiredSensitive(_ entries: [ClipboardEntryItem], nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> [ClipboardEntryItem] {
        entries.filter { !$0.isSensitive || $0.expiresAtMs <= 0 || $0.expiresAtMs > nowMs }
    }

    public static func expandSnippetVariables(_ raw: String, date: Date = Date()) -> String {
        let df = DateFormatter(); df.locale = Locale(identifier: "en_US_POSIX")
        df.dateFormat = "yyyy-MM-dd"; let dStr = df.string(from: date)
        df.dateFormat = "HH:mm:ss"; let tStr = df.string(from: date)
        return raw.replacingOccurrences(of: "{{date}}", with: dStr)
            .replacingOccurrences(of: "{{time}}", with: tStr)
            .replacingOccurrences(of: "{{datetime}}", with: "\(dStr) \(tStr)")
            .replacingOccurrences(of: "{{uuid}}", with: UUID().uuidString.lowercased())
    }

    public static func transformText(_ raw: String, mode: ClipboardTextTransform) -> Result<String, Error> {
        switch mode {
        case .plainText:
            return .success(raw.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines))
        case .pdfMergeLines:
            return .success(OcrPostFormatter.smartRemoveNewlines(raw))
        case .jsonPretty, .jsonMinify:
            guard let data = raw.trimmingCharacters(in: .whitespacesAndNewlines).data(using: .utf8),
                  let obj = try? JSONSerialization.jsonObject(with: data),
                  let out = try? JSONSerialization.data(withJSONObject: obj, options: mode == .jsonPretty ? [.prettyPrinted, .sortedKeys] : []),
                  let str = String(data: out, encoding: .utf8) else {
                return .failure(NSError(domain: "PinShot", code: 1, userInfo: [NSLocalizedDescriptionKey: "不是有效的 JSON 格式"]))
            }
            return .success(str)
        case .removeEmptyLines:
            return .success(raw.components(separatedBy: .newlines).filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.joined(separator: "\n"))
        case .uppercase: return .success(raw.uppercased())
        case .lowercase: return .success(raw.lowercased())
        case .base64Encode: return .success(Data(raw.utf8).base64EncodedString())
        case .base64Decode:
            guard let d = Data(base64Encoded: raw.trimmingCharacters(in: .whitespacesAndNewlines)),
                  let s = String(data: d, encoding: .utf8) else {
                return .failure(NSError(domain: "PinShot", code: 2, userInfo: [NSLocalizedDescriptionKey: "不是有效的 Base64 文本"]))
            }
            return .success(s)
        case .timestampConvert:
            let t = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            let df = DateFormatter(); df.locale = Locale(identifier: "en_US_POSIX"); df.dateFormat = "yyyy-MM-dd HH:mm:ss"
            if let num = Int64(t) {
                let sec = abs(num) < 10_000_000_000 ? Double(num) : Double(num) / 1000.0
                return .success(df.string(from: Date(timeIntervalSince1970: sec)))
            }
            if let dt = df.date(from: t) { return .success(String(Int64(dt.timeIntervalSince1970))) }
            return .failure(NSError(domain: "PinShot", code: 3, userInfo: [NSLocalizedDescriptionKey: "无法识别时间戳或日期"]))
        }
    }
}

// ============================================================================
// 6. Export Filename Template & Pinyin Search Engine
// ============================================================================
public enum FilenameTemplateEngine {
    public static func formatExportFileName(_ template: String, typeTag: String, date: Date = Date(), seq: Int = 1) -> String {
        let df = DateFormatter(); df.locale = Locale(identifier: "en_US_POSIX")
        df.dateFormat = "yyyyMMdd"; let ymd = df.string(from: date)
        df.dateFormat = "HHmmss"; let hms = df.string(from: date)
        let tpl = template.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "PinShot_{type}_{yyyyMMdd}_{HHmmss}" : template
        let expanded = tpl
            .replacingOccurrences(of: "{type}", with: typeTag)
            .replacingOccurrences(of: "{yyyyMMdd}", with: ymd)
            .replacingOccurrences(of: "{HHmmss}", with: hms)
            .replacingOccurrences(of: "{seq}", with: String(format: "%03d", max(1, seq)))
        let bad = CharacterSet(charactersIn: "\\/:*?\"<>|")
        return expanded.components(separatedBy: bad).joined(separator: "_")
    }
}

public enum PinyinSearchEngine {
    /// Extracts Latin pinyin initials using Apple's native CFStringTransform (100% offline, covers all CJK).
    public static func extractPinyinInitials(_ text: String) -> String {
        var out = ""
        for ch in text {
            if ch.isASCII && (ch.isLetter || ch.isNumber) {
                out.append(ch.lowercased())
            } else if let scalar = ch.unicodeScalars.first?.value, (0x4E00...0x9FFF).contains(scalar) {
                let mutable = NSMutableString(string: String(ch))
                if CFStringTransform(mutable, nil, kCFStringTransformToLatin, false) {
                    CFStringTransform(mutable, nil, kCFStringTransformStripDiacritics, false)
                    if let first = (mutable as String).lowercased().first, first.isASCII && first.isLetter {
                        out.append(first)
                    }
                }
            }
        }
        return out
    }

    public static func matchHistoryItem(_ item: HistoryRecordItem, query: String, includeOcr: Bool = true) -> (score: Int, snippet: String)? {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if q.isEmpty { return (1, String(item.ocrText.prefix(60))) }
        let terms = q.split(separator: " ").map(String.init)
        let tLow = item.title.lowercased(); let tPy = extractPinyinInitials(item.title)
        let oLow = includeOcr ? item.ocrText.lowercased() : ""
        let oPy = includeOcr ? extractPinyinInitials(item.ocrText) : ""
        var score = 0; var ocrHit = false
        for term in terms {
            let ascii = term.allSatisfy { $0.isASCII && $0.isLetter }
            let inT = tLow.contains(term) || (ascii && tPy.contains(term))
            let inO = includeOcr && (oLow.contains(term) || (ascii && oPy.contains(term)))
            if !inT && !inO { return nil }
            if inO { score += 30; ocrHit = true }
            if inT { score += 20 }
        }
        return (score, ocrHit ? String(item.ocrText.prefix(70)) : item.title)
    }
}

// ============================================================================
// 7. Pure Swift Multi-Page PDF 1.4, SOP HTML/MD, GIF89a, Scroll Stitch & Cloud SigV4
// ============================================================================
public enum PdfPageSizeMode: String, Codable, CaseIterable, Sendable {
    case fitImage, a4Portrait
    public var label: String { self == .fitImage ? "原图自适应" : "A4 纵向排版" }
}

public struct PdfPageInput: Sendable {
    public let widthPx: Int; public let heightPx: Int; public let jpegData: Data
    public init(widthPx: Int, heightPx: Int, jpegData: Data) { self.widthPx = widthPx; self.heightPx = heightPx; self.jpegData = jpegData }
}

public enum Pdf14Exporter {
    public static func buildPdfFromJpegs(_ pages: [PdfPageInput], mode: PdfPageSizeMode = .fitImage, marginPt: Double = 24.0) -> Result<Data, Error> {
        guard !pages.isEmpty else {
            return .failure(NSError(domain: "PinShot", code: 10, userInfo: [NSLocalizedDescriptionKey: "PDF 导出需要至少 1 张图片"]))
        }
        var out = Data()
        func w(_ s: String) { out.append(contentsOf: s.utf8) }
        out.append(Data([0x25, 0x50, 0x44, 0x46, 0x2D, 0x31, 0x2E, 0x34, 0x0A, 0x25, 0xE2, 0xE3, 0xCF, 0xD3, 0x0A]))
        let total = 2 + pages.count * 3
        var offsets = Array(repeating: 0, count: total + 1)
        offsets[1] = out.count; w("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")
        offsets[2] = out.count
        let kids = (0..<pages.count).map { "\(3 + $0 * 3) 0 R" }.joined(separator: " ")
        w("2 0 obj\n<< /Type /Pages /Kids [\(kids)] /Count \(pages.count) >>\nendobj\n")

        for (idx, p) in pages.enumerated() {
            let pid = 3 + idx * 3; let iid = pid + 1; let cid = pid + 2
            let pw: Double; let ph: Double; let dx: Double; let dy: Double; let dw: Double; let dh: Double
            if mode == .a4Portrait {
                pw = 595.28; ph = 841.89
                let sc = min((pw - marginPt * 2) / Double(max(1, p.widthPx)), (ph - marginPt * 2) / Double(max(1, p.heightPx)))
                dw = Double(max(1, p.widthPx)) * sc; dh = Double(max(1, p.heightPx)) * sc
                dx = (pw - dw) * 0.5; dy = (ph - dh) * 0.5
            } else {
                dw = Double(max(1, p.widthPx)) * 0.75; dh = Double(max(1, p.heightPx)) * 0.75
                pw = dw + marginPt * 2; ph = dh + marginPt * 2; dx = marginPt; dy = marginPt
            }
            offsets[pid] = out.count
            w(String(format: "%d 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.2f %.2f] /Resources << /XObject << /Im0 %d 0 R >> /ProcSet [/PDF /ImageC] >> /Contents %d 0 R >>\nendobj\n", pid, pw, ph, iid, cid))
            offsets[iid] = out.count
            w("\(iid) 0 obj\n<< /Type /XObject /Subtype /Image /Width \(p.widthPx) /Height \(p.heightPx) /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length \(p.jpegData.count) >>\nstream\n")
            out.append(p.jpegData)
            w("\nendstream\nendobj\n")
            let content = String(format: "q\n%.2f 0 0 %.2f %.2f %.2f cm\n/Im0 Do\nQ\n", dw, dh, dx, dy)
            offsets[cid] = out.count
            w("\(cid) 0 obj\n<< /Length \(content.utf8.count) >>\nstream\n\(content)endstream\nendobj\n")
        }
        let xref = out.count
        w("xref\n0 \(total + 1)\n0000000000 65535 f \n")
        for i in 1...total { w(String(format: "%010d 00000 n \n", offsets[i])) }
        w("trailer\n<< /Size \(total + 1) /Root 1 0 R >>\nstartxref\n\(xref)\n%%EOF\n")
        return .success(out)
    }
}

public enum SopGuideExporter {
    public struct GuideStepInput: Sendable {
        public let stepNumber: Int; public let title: String; public let note: String; public let imageSrc: String
        public init(stepNumber: Int, title: String, note: String, imageSrc: String) {
            self.stepNumber = stepNumber; self.title = title; self.note = note; self.imageSrc = imageSrc
        }
    }

    public static func escapeHtml(_ s: String) -> String {
        s.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
            .replacingOccurrences(of: "'", with: "&#39;")
    }

    private static func safeSrc(_ raw: String) -> String? {
        let t = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let low = t.lowercased()
        if (low.hasPrefix("data:image/") && !low.hasPrefix("data:image/svg")) || low.hasPrefix("https://") || low.hasPrefix("http://") || (t.hasPrefix("./") && !t.contains("..")) {
            return t
        }
        return nil
    }

    public static func renderGuideHtml(docTitle: String, subtitle: String, dateStr: String, steps: [GuideStepInput]) -> String {
        var html = "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\"/><meta name=\"viewport\" content=\"width=device-width,initial-scale=1.0\"/><title>\(escapeHtml(docTitle))</title><style>body{margin:0;padding:20px;background:#f8fafc;color:#0f172a;font-family:-apple-system,sans-serif}.card{background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:18px;margin-bottom:16px}.badge{background:#2563eb;color:#fff;padding:2px 10px;border-radius:8px;margin-right:8px}img{max-width:100%;border-radius:10px}</style></head><body><main style=\"max-width:880px;margin:0 auto\">"
        html += "<header class=\"card\"><h1>\(escapeHtml(docTitle))</h1><p>\(escapeHtml(subtitle)) · \(escapeHtml(dateStr)) · 共 \(steps.count) 步</p></header>"
        for s in steps {
            html += "<section class=\"card\"><h2><span class=\"badge\">步骤 \(s.stepNumber)</span>\(escapeHtml(s.title))</h2>"
            if !s.note.isEmpty { html += "<p>\(escapeHtml(s.note))</p>" }
            if let src = safeSrc(s.imageSrc) { html += "<img src=\"\(escapeHtml(src))\" alt=\"步骤 \(s.stepNumber)\"/>" }
            html += "</section>"
        }
        html += "</main></body></html>"
        return html
    }

    public static func renderGuideMarkdown(docTitle: String, subtitle: String, dateStr: String, steps: [GuideStepInput]) -> String {
        var md = "# \(docTitle)\n\n> \(subtitle) · \(dateStr) · 共 \(steps.count) 步\n\n"
        for s in steps {
            md += "## 步骤 \(s.stepNumber)：\(s.title)\n\n"
            if !s.note.isEmpty { md += "\(s.note)\n\n" }
            if let src = safeSrc(s.imageSrc) { md += "![步骤 \(s.stepNumber)](\(src))\n\n" }
        }
        return md
    }
}

public enum Gif89aEncoder {
    public static func encodeGif89a(framesRgba: [Data], width: Int, height: Int, fps: Int = 8) -> Result<Data, Error> {
        let pxCount = width * height
        guard !framesRgba.isEmpty, width > 0, height > 0, width <= 65535, height <= 65535 else {
            return .failure(NSError(domain: "PinShot", code: 20, userInfo: [NSLocalizedDescriptionKey: "GIF 编码需要有效图像帧"]))
        }
        let delayCs = max(2, Int((100.0 / Double(max(1, min(30, fps)))).rounded()))
        // Uniform 6×6×6 web-safe cube + 40 grayscale ramp = 256-entry fast global palette (zero alloc churn, crisp gradients)
        var palette = Data(capacity: 256 * 3)
        var palRgb: [(Int, Int, Int)] = []
        for r in 0..<6 { for g in 0..<6 { for b in 0..<6 {
            let rv = r * 51; let gv = g * 51; let bv = b * 51
            palette.append(contentsOf: [UInt8(rv), UInt8(gv), UInt8(bv)])
            palRgb.append((rv, gv, bv))
        }}}
        for i in 0..<40 {
            let v = Int(Double(i) * 255.0 / 39.0)
            palette.append(contentsOf: [UInt8(v), UInt8(v), UInt8(v)])
            palRgb.append((v, v, v))
        }

        var out = Data()
        func u16(_ v: Int) { out.append(UInt8(v & 0xFF)); out.append(UInt8((v >> 8) & 0xFF)) }
        out.append(contentsOf: "GIF89a".utf8)
        u16(width); u16(height)
        out.append(contentsOf: [0xF7, 0x00, 0x00])
        out.append(palette)
        out.append(contentsOf: [0x21, 0xFF, 0x0B] + Array("NETSCAPE2.0".utf8) + [0x03, 0x01, 0x00, 0x00, 0x00])

        for frame in framesRgba {
            guard frame.count >= pxCount * 4 else { continue }
            var indices = [UInt8](repeating: 0, count: pxCount)
            frame.withUnsafeBytes { raw in
                let ptr = raw.bindMemory(to: UInt8.self)
                for i in 0..<pxCount {
                    let r = Int(ptr[i * 4]); let g = Int(ptr[i * 4 + 1]); let b = Int(ptr[i * 4 + 2])
                    let ri = (r * 5 + 127) / 255; let gi = (g * 5 + 127) / 255; let bi = (b * 5 + 127) / 255
                    indices[i] = UInt8(ri * 36 + gi * 6 + bi)
                }
            }
            out.append(contentsOf: [0x21, 0xF9, 0x04, 0x04]); u16(delayCs); out.append(contentsOf: [0x00, 0x00])
            out.append(0x2C); u16(0); u16(0); u16(width); u16(height); out.append(0x00)
            lzwEncode(indices, into: &out)
        }
        out.append(0x3B)
        return .success(out)
    }

    private static func lzwEncode(_ indices: [UInt8], into out: inout Data) {
        let minCode = 8; out.append(UInt8(minCode))
        let clear = 1 << minCode; let eoi = clear + 1
        var nextCode = eoi + 1; var codeSize = minCode + 1
        var sub = [UInt8](repeating: 0, count: 255); var subLen = 0
        var bitBuf = 0; var bitCnt = 0
        func flushSub() { if subLen > 0 { out.append(UInt8(subLen)); out.append(contentsOf: sub[0..<subLen]); subLen = 0 } }
        func emit(_ code: Int) {
            bitBuf |= (code << bitCnt); bitCnt += codeSize
            while bitCnt >= 8 {
                sub[subLen] = UInt8(bitBuf & 0xFF); subLen += 1
                if subLen == 255 { flushSub() }
                bitBuf >>= 8; bitCnt -= 8
            }
        }
        var dict: [Int: Int] = [:]; dict.reserveCapacity(4096)
        emit(clear)
        if !indices.isEmpty {
            var prefix = Int(indices[0])
            for i in 1..<indices.count {
                let k = Int(indices[i]); let key = (prefix << 8) | k
                if let found = dict[key] {
                    prefix = found
                } else {
                    emit(prefix)
                    if nextCode < 4096 {
                        dict[key] = nextCode
                        if nextCode == (1 << codeSize) && codeSize < 12 { codeSize += 1 }
                        nextCode += 1
                    } else {
                        emit(clear); dict.removeAll(keepingCapacity: true); nextCode = eoi + 1; codeSize = minCode + 1
                    }
                    prefix = k
                }
            }
            emit(prefix)
        }
        emit(eoi)
        if bitCnt > 0 { sub[subLen] = UInt8(bitBuf & 0xFF); subLen += 1 }
        flushSub(); out.append(0x00)
    }
}

public enum ScrollStitchCore {
    public static let statusStatic = 0
    public static let statusMatched = 1
    public static let statusUnmatched = 4
    private static let sigCols = 64

    public struct ScrollMatchResult: Equatable, Sendable {
        public let statusCode: Int; public let deltaY: Int; public let stickyHeaderPx: Int; public let stickyFooterPx: Int; public let confidence: Double
    }

    private static func buildSigs(_ rgba: Data, _ w: Int, _ h: Int) -> [[Double]] {
        rgba.withUnsafeBytes { raw in
            let p = raw.bindMemory(to: UInt8.self)
            return (0..<h).map { y in
                let off = y * w * 4
                return (0..<sigCols).map { c in
                    let idx = off + ((c * w) / sigCols) * 4
                    return 0.299 * Double(p[idx]) + 0.587 * Double(p[idx + 1]) + 0.114 * Double(p[idx + 2])
                }
            }
        }
    }

    private static func rowSad(_ a: [Double], _ b: [Double]) -> Double {
        var s = 0.0
        for i in 0..<sigCols { s += abs(a[i] - b[i]) }
        return s / Double(sigCols)
    }

    public static func analyzeScrollFrame(prevRgba: Data, currRgba: Data, width: Int, height: Int, minDeltaPx: Int = 8) -> ScrollMatchResult {
        guard width >= 16, height >= 32, prevRgba.count >= width * height * 4, currRgba.count >= width * height * 4 else {
            return ScrollMatchResult(statusCode: statusUnmatched, deltaY: 0, stickyHeaderPx: 0, stickyFooterPx: 0, confidence: 0)
        }
        let pSig = buildSigs(prevRgba, width, height)
        let cSig = buildSigs(currRgba, width, height)
        let diffs = (0..<height).map { rowSad(pSig[$0], cSig[$0]) }
        if diffs.reduce(0, +) / Double(height) < 1.2 {
            return ScrollMatchResult(statusCode: statusStatic, deltaY: 0, stickyHeaderPx: 0, stickyFooterPx: 0, confidence: 1)
        }
        var sh = 0; while sh < (height * 30) / 100 && diffs[sh] < 1.5 { sh += 1 }; if sh < 8 { sh = 0 }
        var sf = 0; while sf < (height * 25) / 100 && diffs[height - 1 - sf] < 1.5 { sf += 1 }; if sf < 8 { sf = 0 }
        let bottom = height - sf
        let activeH = bottom - sh
        guard activeH > 24 else { return ScrollMatchResult(statusCode: statusStatic, deltaY: 0, stickyHeaderPx: sh, stickyFooterPx: sf, confidence: 0) }
        let minDy = max(4, min(minDeltaPx, activeH / 2))
        let maxDy = max(minDy + 1, (activeH * 82) / 100)
        var bestDy = 0; var bestScore = -1.0
        for dy in minDy...maxDy {
            let ov = activeH - dy; if ov < 16 { break }
            let rStep = max(1, ov / 40)
            var sad = 0.0; var cnt = 0; var r = 0
            while r < ov { sad += rowSad(pSig[sh + r + dy], cSig[sh + r]); cnt += 1; r += rStep }
            let sc = max(0.0, min(1.0, 1.0 - (sad / Double(max(1, cnt))) / 60.0))
            if sc > bestScore { bestScore = sc; bestDy = dy }
        }
        return bestScore >= 0.78
            ? ScrollMatchResult(statusCode: statusMatched, deltaY: bestDy, stickyHeaderPx: sh, stickyFooterPx: sf, confidence: bestScore)
            : ScrollMatchResult(statusCode: statusUnmatched, deltaY: 0, stickyHeaderPx: sh, stickyFooterPx: sf, confidence: bestScore)
    }

    public static func composeScrollRgba(frames: [(Data, Int)], width: Int, frameHeight: Int, stickyHeaderPx: Int, stickyFooterPx: Int) -> (Data, Int, Int)? {
        guard !frames.isEmpty, width > 0, frameHeight > 0 else { return nil }
        let rowB = width * 4
        let sh = min(stickyHeaderPx, frameHeight / 3)
        let sf = min(stickyFooterPx, frameHeight / 4)
        let contentEnd = frameHeight - sf
        guard contentEnd > sh else { return nil }
        var out = Data()
        out.append(frames[0].0.subdata(in: 0..<(contentEnd * rowB)))
        var curH = contentEnd
        for i in 1..<frames.count {
            let dy = min(frames[i].1, contentEnd - sh)
            if dy <= 0 || curH + dy > 16_000 { continue }
            let s = (contentEnd - dy) * rowB
            out.append(frames[i].0.subdata(in: s..<(s + dy * rowB)))
            curH += dy
        }
        if sf > 0 {
            let last = frames[frames.count - 1].0
            out.append(last.subdata(in: ((frameHeight - sf) * rowB)..<(frameHeight * rowB)))
            curH += sf
        }
        return (out, width, curH)
    }
}

public enum CloudUploadCore {
    public struct CloudPreset: Identifiable, Sendable {
        public let id: String; public let name: String; public let provider: ImageUploadProvider
        public let endpointHint: String; public let defaultRegion: String; public let defaultPathStyle: Bool
    }
    public static let presets: [CloudPreset] = [
        CloudPreset(id: "synology_nas", name: "群晖 Synology NAS", provider: .webdav, endpointHint: "https://nas.example.com:5006", defaultRegion: "auto", defaultPathStyle: true),
        CloudPreset(id: "fnos_nas", name: "飞牛 fnOS NAS", provider: .webdav, endpointHint: "http://192.168.1.100:5005", defaultRegion: "auto", defaultPathStyle: true),
        CloudPreset(id: "jianguoyun", name: "坚果云 WebDAV", provider: .webdav, endpointHint: "https://dav.jianguoyun.com/dav", defaultRegion: "auto", defaultPathStyle: true),
        CloudPreset(id: "nextcloud", name: "Nextcloud", provider: .webdav, endpointHint: "https://cloud.example.com/remote.php/dav/files/user", defaultRegion: "auto", defaultPathStyle: true),
        CloudPreset(id: "aliyun_oss", name: "阿里云 OSS (S3)", provider: .s3Compatible, endpointHint: "https://oss-cn-hangzhou.aliyuncs.com", defaultRegion: "cn-hangzhou", defaultPathStyle: false),
        CloudPreset(id: "tencent_cos", name: "腾讯云 COS (S3)", provider: .s3Compatible, endpointHint: "https://cos.ap-shanghai.myqcloud.com", defaultRegion: "ap-shanghai", defaultPathStyle: false),
        CloudPreset(id: "cloudflare_r2", name: "Cloudflare R2", provider: .s3Compatible, endpointHint: "https://<account>.r2.cloudflarestorage.com", defaultRegion: "auto", defaultPathStyle: true),
        CloudPreset(id: "minio", name: "MinIO 对象存储", provider: .s3Compatible, endpointHint: "https://minio.example.com", defaultRegion: "us-east-1", defaultPathStyle: true),
        CloudPreset(id: "custom_http", name: "自定义 HTTP 图床", provider: .customHttp, endpointHint: "https://img.example.com/api/upload", defaultRegion: "auto", defaultPathStyle: true)
    ]

    public struct S3SignedRequest: Equatable, Sendable {
        public let url: String; public let host: String; public let authorization: String
        public let amzDate: String; public let payloadHash: String
    }

    public static func sha256Hex(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    private static func hmac(_ key: Data, _ msg: String) -> Data {
        Data(HMAC<SHA256>.authenticationCode(for: Data(msg.utf8), using: SymmetricKey(data: key)))
    }

    public static func normalizeObjectKey(prefix: String, fileName: String) -> String {
        let segs = (prefix.split(separator: "/") + fileName.split(separator: "/"))
            .map { String($0).trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty && $0 != "." && $0 != ".." }
        return segs.isEmpty ? "pinshot_image.png" : segs.joined(separator: "/")
    }

    public static func signS3Request(
        endpoint: String, bucket: String, objectKey: String, region: String,
        accessKey: String, secretKey: String, payloadSha256Hex: String,
        amzDate: String, pathStyle: Bool = true, method: String = "PUT"
    ) -> Result<S3SignedRequest, Error> {
        guard let u = URL(string: endpoint.trimmingCharacters(in: .whitespacesAndNewlines)),
              let scheme = u.scheme?.lowercased(), (scheme == "http" || scheme == "https"),
              let rawHost = u.host?.lowercased(), !rawHost.isEmpty else {
            return .failure(NSError(domain: "PinShot", code: 30, userInfo: [NSLocalizedDescriptionKey: "图床服务地址无效"]))
        }
        let bkt = bucket.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !bkt.isEmpty, !accessKey.isEmpty, !secretKey.isEmpty, amzDate.count == 16 else {
            return .failure(NSError(domain: "PinShot", code: 31, userInfo: [NSLocalizedDescriptionKey: "请填写完整的 Bucket、Access Key 与 Secret Key"]))
        }
        let portPart = u.port.map { ($0 == 80 && scheme == "http") || ($0 == 443 && scheme == "https") ? "" : ":\($0)" } ?? ""
        let authority = rawHost + portPart
        let host = pathStyle ? authority : "\(bkt.lowercased()).\(authority)"
        let normKey = normalizeObjectKey(prefix: "", fileName: objectKey)
        let uriPath = pathStyle ? "/\(bkt)/\(normKey)" : "/\(normKey)"
        let urlStr = "\(scheme)://\(host)\(uriPath)"
        let dateStamp = String(amzDate.prefix(8))
        let reg = region.isEmpty ? "auto" : region
        let signedHeaders = "host;x-amz-content-sha256;x-amz-date"
        let canonicalHeaders = "host:\(host)\nx-amz-content-sha256:\(payloadSha256Hex)\nx-amz-date:\(amzDate)\n"
        let canonicalReq = "\(method.uppercased())\n\(uriPath)\n\n\(canonicalHeaders)\n\(signedHeaders)\n\(payloadSha256Hex)"
        let scope = "\(dateStamp)/\(reg)/s3/aws4_request"
        let strToSign = "AWS4-HMAC-SHA256\n\(amzDate)\n\(scope)\n\(sha256Hex(Data(canonicalReq.utf8)))"
        let kDate = hmac(Data("AWS4\(secretKey)".utf8), dateStamp)
        let kReg = hmac(kDate, reg)
        let kSvc = hmac(kReg, "s3")
        let kSign = hmac(kSvc, "aws4_request")
        let sig = hmac(kSign, strToSign).map { String(format: "%02x", $0) }.joined()
        return .success(S3SignedRequest(
            url: urlStr, host: host,
            authorization: "AWS4-HMAC-SHA256 Credential=\(accessKey)/\(scope), SignedHeaders=\(signedHeaders), Signature=\(sig)",
            amzDate: amzDate, payloadHash: payloadSha256Hex
        ))
    }

    public static func formatUploadedLink(_ url: String, alt: String, format: UploadLinkFormat) -> String {
        let safeAlt = alt.isEmpty ? "PinShot" : alt
        switch format {
        case .markdown: return "![\(safeAlt)](\(url))"
        case .html: return "<img src=\"\(url)\" alt=\"\(safeAlt)\" />"
        case .url: return url
        }
    }

    public static func currentAmzDate(_ date: Date = Date()) -> String {
        let df = DateFormatter(); df.locale = Locale(identifier: "en_US_POSIX")
        df.timeZone = TimeZone(secondsFromGMT: 0); df.dateFormat = "yyyyMMdd'T'HHmmss'Z'"
        return df.string(from: date)
    }
}
