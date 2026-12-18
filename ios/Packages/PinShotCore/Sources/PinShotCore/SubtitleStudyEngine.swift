import Foundation

public struct BilingualSubtitleCue: Identifiable, Equatable, Codable, Sendable {
    public let id: String
    public let startMs: Int64
    public let endMs: Int64
    public let primaryText: String
    public let secondaryText: String

    public init(id: String, startMs: Int64, endMs: Int64, primaryText: String, secondaryText: String = "") {
        self.id = id
        self.startMs = startMs
        self.endMs = endMs
        self.primaryText = primaryText
        self.secondaryText = secondaryText
    }
}

public struct SubtitleWordToken: Identifiable, Equatable, Sendable {
    public let id: Int
    public let text: String
    public let clickable: Bool
    public let normalizedWord: String
}

public struct WordLookupResult: Equatable, Sendable {
    public let query: String
    public let lemma: String
    public let phonetic: String
    public let pos: String
    public let meaningZh: String
    public let found: Bool
}

public struct VocabCardItem: Identifiable, Equatable, Codable, Sendable {
    public let id: String
    public let word: String
    public let lemma: String
    public let phonetic: String
    public let pos: String
    public let meaningZh: String
    public let contextSentence: String
    public let contextTranslation: String
    public let mediaTitle: String
    public let timestampMs: Int64

    public init(
        id: String,
        word: String,
        lemma: String,
        phonetic: String,
        pos: String,
        meaningZh: String,
        contextSentence: String,
        contextTranslation: String,
        mediaTitle: String,
        timestampMs: Int64
    ) {
        self.id = id
        self.word = word
        self.lemma = lemma
        self.phonetic = phonetic
        self.pos = pos
        self.meaningZh = meaningZh
        self.contextSentence = contextSentence
        self.contextTranslation = contextTranslation
        self.mediaTitle = mediaTitle
        self.timestampMs = timestampMs
    }
}

public enum TouchGestureIntent: Equatable, Sendable {
    case none, seek, brightness, volume
}

public enum SubtitleStudyEngine {
    private static let assOverrideRegex = try? NSRegularExpression(pattern: #"\{[^}]*\}"#)
    private static let htmlTagRegex = try? NSRegularExpression(pattern: #"<[^>]+>"#)
    private static let lrcDetectRegex = try? NSRegularExpression(pattern: #"^\[\d{1,2}:\d{2}(?:\.\d{1,3})?\]"#, options: [.anchorsMatchLines])
    private static let lrcTagRegex = try? NSRegularExpression(pattern: #"\[(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?\]"#)
    private static let wordTokenRegex = try? NSRegularExpression(pattern: #"([A-Za-z]+(?:['’\-][A-Za-z]+)*)|([^A-Za-z]+)"#)

    private static let offlineDict: [String: (String, String, String)] = [
        "synchronize": ("/ˈsɪŋkrənaɪz/", "v.", "同步；使同时发生"),
        "subtitle": ("/ˈsʌbtaɪtl/", "n./v.", "字幕；副标题；加字幕"),
        "transcribe": ("/trænˈskraɪb/", "v.", "转录；把语音写成文字"),
        "algorithm": ("/ˈælɡərɪðəm/", "n.", "算法；运算法则"),
        "architecture": ("/ˈɑːrkɪtektʃər/", "n.", "架构；体系结构"),
        "latency": ("/ˈleɪtənsi/", "n.", "延迟；潜伏期"),
        "fidelity": ("/fɪˈdeləti/", "n.", "保真度；精确度"),
        "inference": ("/ˈɪnfərəns/", "n.", "推理；AI 模型推理"),
        "context": ("/ˈkɑːntekst/", "n.", "上下文；语境"),
        "nuance": ("/ˈnuːɑːns/", "n.", "细微差别"),
        "comprehension": ("/ˌkɑːmprɪˈhenʃn/", "n.", "听力理解；理解力"),
        "pronunciation": ("/prəˌnʌnsiˈeɪʃn/", "n.", "发音；读音"),
        "vocabulary": ("/vəˈkæbjəleri/", "n.", "词汇；生词表"),
        "paradigm": ("/ˈpærədaɪm/", "n.", "范式；典范"),
        "resilient": ("/rɪˈzɪliənt/", "adj.", "有弹性的；高容错的"),
        "inevitable": ("/ɪnˈevɪtəbl/", "adj.", "不可避免的"),
        "ubiquitous": ("/juːˈbɪkwɪtəs/", "adj.", "无处不在的"),
        "pragmatic": ("/præɡˈmætɪk/", "adj.", "务实的；实用主义的"),
        "coherent": ("/koʊˈhɪrənt/", "adj.", "连贯的；有条理的"),
        "profound": ("/prəˈfaʊnd/", "adj.", "深刻的；深远的"),
        "optimize": ("/ˈɑːptɪmaɪz/", "v.", "优化；使最优化"),
        "iterate": ("/ˈɪtəreɪt/", "v.", "迭代；反复改进"),
        "scalable": ("/ˈskeɪləbl/", "adj.", "可扩展的"),
        "codec": ("/ˈkoʊdek/", "n.", "编解码器"),
        "bitrate": ("/ˈbɪtreɪt/", "n.", "码率；比特率"),
        "sharpen": ("/ˈʃɑːrpən/", "v.", "锐化；使清晰"),
        "immerse": ("/ɪˈmɜːrs/", "v.", "沉浸；专心于"),
        "stream": ("/striːm/", "n./v.", "流媒体；串流播放"),
        "dialogue": ("/ˈdaɪəlɔːɡ/", "n.", "对话；台词"),
        "perspective": ("/pərˈspektɪv/", "n.", "视角；观点"),
        "fundamental": ("/ˌfʌndəˈmentl/", "adj.", "基础的；根本的"),
        "essential": ("/ɪˈsenʃl/", "adj.", "必不可少的；核心的"),
        "crucial": ("/ˈkruːʃl/", "adj.", "至关重要的"),
        "efficient": ("/ɪˈfɪʃnt/", "adj.", "高效的"),
        "enhance": ("/ɪnˈhæns/", "v.", "增强；提升画质")
    ]

    public static func parseTimestampToMs(_ raw: String) -> Int64 {
        let cleaned = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: ",", with: ".")
        let parts = cleaned.split(separator: ":").map(String.init)
        func safeSecondsMs(_ token: String) -> Int64 {
            guard let s = Double(token), s.isFinite, s >= 0 else { return 0 }
            return Int64((min(s, 86_400.0) * 1000.0).rounded())
        }
        if parts.count == 3 {
            let h = max(0, min(999, Int64(parts[0]) ?? 0))
            let m = max(0, min(5999, Int64(parts[1]) ?? 0))
            return (h * 3600 + m * 60) * 1000 + safeSecondsMs(parts[2])
        } else if parts.count == 2 {
            let m = max(0, min(5999, Int64(parts[0]) ?? 0))
            return m * 60 * 1000 + safeSecondsMs(parts[1])
        }
        return safeSecondsMs(cleaned)
    }

    public static func formatMsToClock(_ ms: Int64) -> String {
        let total = max(0, ms / 1000)
        let h = total / 3600
        let m = (total % 3600) / 60
        let s = total % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, s) : String(format: "%02d:%02d", m, s)
    }

    public static func splitBilingualLines(_ rawText: String) -> (String, String) {
        var normalized = rawText
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .replacingOccurrences(of: "\\N", with: "\n")
            .replacingOccurrences(of: "\\n", with: "\n")
        if let re = assOverrideRegex {
            normalized = re.stringByReplacingMatches(in: normalized, range: NSRange(normalized.startIndex..<normalized.endIndex, in: normalized), withTemplate: "")
        }
        if let re = htmlTagRegex {
            normalized = re.stringByReplacingMatches(in: normalized, range: NSRange(normalized.startIndex..<normalized.endIndex, in: normalized), withTemplate: "")
        }
        let lines = normalized.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if lines.isEmpty { return ("", "") }
        if lines.count == 1 { return (lines[0], "") }
        let cjk = lines.filter { containsCJK($0) }
        let nonCjk = lines.filter { !containsCJK($0) }
        if !cjk.isEmpty && !nonCjk.isEmpty {
            return (nonCjk.joined(separator: " "), cjk.joined(separator: " "))
        }
        return (lines[0], lines.dropFirst().joined(separator: " "))
    }

    private static func containsCJK(_ s: String) -> Bool {
        s.unicodeScalars.contains { ($0.value >= 0x4E00 && $0.value <= 0x9FFF) || ($0.value >= 0x3400 && $0.value <= 0x4DBF) }
    }

    public static func parseSubtitleText(_ content: String, formatHint: String = "srt") -> [BilingualSubtitleCue] {
        let clean = content.replacingOccurrences(of: "\u{FEFF}", with: "")
        let ext = formatHint.lowercased()
        if ext == "ass" || ext == "ssa" || clean.contains("[Events]") {
            return parseAss(clean)
        }
        if ext == "lrc" || (lrcDetectRegex?.firstMatch(in: clean, range: NSRange(clean.startIndex..<clean.endIndex, in: clean)) != nil) {
            return parseLrc(clean)
        }
        return parseSrtOrVtt(clean)
    }

    private static func parseSrtOrVtt(_ text: String) -> [BilingualSubtitleCue] {
        let blocks = text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n\n")
        var out: [BilingualSubtitleCue] = []
        var idx = 0
        for block in blocks {
            let lines = block.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            guard let arrowIdx = lines.firstIndex(where: { $0.contains("-->") }) else { continue }
            let parts = lines[arrowIdx].components(separatedBy: "-->")
            guard parts.count >= 2 else { continue }
            let startMs = parseTimestampToMs(parts[0].split(separator: " ").first.map(String.init) ?? "")
            let endMs = parseTimestampToMs(parts[1].split(separator: " ").first.map(String.init) ?? "")
            let body = lines[(arrowIdx + 1)...].joined(separator: "\n")
            let (p, s) = splitBilingualLines(body)
            if p.isEmpty && s.isEmpty { continue }
            idx += 1
            out.append(BilingualSubtitleCue(id: "cue_\(idx)", startMs: startMs, endMs: max(endMs, startMs + 250), primaryText: p, secondaryText: s))
        }
        return out.sorted { $0.startMs < $1.startMs }
    }

    private static func parseAss(_ text: String) -> [BilingualSubtitleCue] {
        var out: [BilingualSubtitleCue] = []
        var idx = 0
        for line in text.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n") {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            guard trimmed.lowercased().hasPrefix("dialogue:") else { continue }
            let payload = String(trimmed.dropFirst(9)).trimmingCharacters(in: .whitespaces)
            let fields = payload.split(separator: ",", maxSplits: 9, omittingEmptySubsequences: false).map(String.init)
            guard fields.count >= 10 else { continue }
            let startMs = parseTimestampToMs(fields[1])
            let endMs = parseTimestampToMs(fields[2])
            let (p, s) = splitBilingualLines(fields[9])
            if p.isEmpty && s.isEmpty { continue }
            idx += 1
            out.append(BilingualSubtitleCue(id: "ass_\(idx)", startMs: startMs, endMs: max(endMs, startMs + 250), primaryText: p, secondaryText: s))
        }
        return out.sorted { $0.startMs < $1.startMs }
    }

    private static func parseLrc(_ text: String) -> [BilingualSubtitleCue] {
        guard let re = lrcTagRegex else { return [] }
        var rows: [(Int64, String)] = []
        for rawLine in text.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n") {
            let line = String(rawLine)
            let matches = re.matches(in: line, range: NSRange(line.startIndex..<line.endIndex, in: line))
            if matches.isEmpty { continue }
            let lyric = re.stringByReplacingMatches(in: line, range: NSRange(line.startIndex..<line.endIndex, in: line), withTemplate: "")
                .trimmingCharacters(in: .whitespaces)
            if lyric.isEmpty { continue }
            for m in matches {
                let mins = Range(m.range(at: 1), in: line).flatMap { Int64(line[$0]) } ?? 0
                let secs = Range(m.range(at: 2), in: line).flatMap { Int64(line[$0]) } ?? 0
                let frac = Range(m.range(at: 3), in: line).map { String(line[$0]) } ?? ""
                let ms: Int64 = frac.count == 1 ? (Int64(frac) ?? 0) * 100 : frac.count == 2 ? (Int64(frac) ?? 0) * 10 : (Int64(frac) ?? 0)
                rows.append((mins * 60_000 + secs * 1000 + ms, lyric))
            }
        }
        rows.sort { $0.0 < $1.0 }
        var out: [BilingualSubtitleCue] = []
        for i in rows.indices {
            let nextStart = i + 1 < rows.count ? rows[i + 1].0 : rows[i].0 + 4000
            let (p, s) = splitBilingualLines(rows[i].1)
            out.append(BilingualSubtitleCue(id: "lrc_\(i + 1)", startMs: rows[i].0, endMs: max(rows[i].0 + 500, nextStart), primaryText: p, secondaryText: s))
        }
        return out
    }

    public static func findActiveCue(in cues: [BilingualSubtitleCue], atMs positionMs: Int64, offsetMs: Int64 = 0) -> BilingualSubtitleCue? {
        guard !cues.isEmpty else { return nil }
        let target = positionMs - offsetMs
        var lo = 0
        var hi = cues.count - 1
        var rightmost = -1
        while lo <= hi {
            let mid = lo + (hi - lo) / 2
            if cues[mid].startMs <= target {
                rightmost = mid
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }
        guard rightmost >= 0 else { return nil }
        let minIdx = max(0, rightmost - 32)
        for i in stride(from: rightmost, through: minIdx, by: -1) {
            let cue = cues[i]
            if target >= cue.startMs && target <= cue.endMs {
                return cue
            }
        }
        return nil
    }

    public static func tokenizeSentence(_ sentence: String) -> [SubtitleWordToken] {
        guard let re = wordTokenRegex else { return [] }
        let matches = re.matches(in: sentence, range: NSRange(sentence.startIndex..<sentence.endIndex, in: sentence))
        return matches.enumerated().compactMap { idx, m in
            if let r = Range(m.range(at: 1), in: sentence) {
                let txt = String(sentence[r])
                return SubtitleWordToken(id: idx, text: txt, clickable: txt.count >= 2, normalizedWord: txt.lowercased())
            } else if let r = Range(m.range(at: 2), in: sentence) {
                return SubtitleWordToken(id: idx, text: String(sentence[r]), clickable: false, normalizedWord: "")
            }
            return nil
        }
    }

    public static func lemmatizeWord(_ raw: String) -> String {
        let w = raw.lowercased().trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        if offlineDict[w] != nil { return w }
        var candidates: [String] = []
        if w.hasSuffix("ies") && w.count > 4 { candidates.append(String(w.dropLast(3)) + "y") }
        if w.hasSuffix("ing") && w.count > 5 {
            let stem = String(w.dropLast(3))
            candidates.append(stem)
            candidates.append(stem + "e")
        }
        if w.hasSuffix("ed") && w.count > 4 {
            let stem = String(w.dropLast(2))
            candidates.append(stem)
            candidates.append(stem + "e")
        }
        if w.hasSuffix("s") && !w.hasSuffix("ss") && w.count > 3 { candidates.append(String(w.dropLast(1))) }
        for c in candidates where offlineDict[c] != nil { return c }
        return candidates.first ?? w
    }

    public static func lookupWordOffline(_ raw: String) -> WordLookupResult {
        let clean = raw.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        let lower = clean.lowercased()
        let lemma = lemmatizeWord(lower)
        if let hit = offlineDict[lower] ?? offlineDict[lemma] {
            return WordLookupResult(query: clean, lemma: lemma, phonetic: hit.0, pos: hit.1, meaningZh: hit.2, found: true)
        }
        return WordLookupResult(query: clean, lemma: lemma, phonetic: "", pos: "word", meaningZh: "本地词库暂未收录，可直接收藏到精听生词本", found: false)
    }

    public static func clampPlaybackSpeed(_ speed: Double) -> Double {
        guard speed.isFinite else { return 1.0 }
        let clamped = min(4.0, max(0.1, speed))
        return (clamped * 20.0).rounded() / 20.0
    }

    public static func stepFrameMs(currentMs: Int64, durationMs: Int64, fps: Double = 24.0, deltaFrames: Int) -> Int64 {
        let safeFps = (fps >= 1.0 && fps <= 240.0) ? fps : 24.0
        let frameMs = Int64((1000.0 / safeFps).rounded())
        return max(0, min(max(0, durationMs), currentMs + Int64(deltaFrames) * frameMs))
    }

    public static func classifyTouchGesture(deltaX: Double, deltaY: Double, startXRatio: Double) -> TouchGestureIntent {
        let ax = abs(deltaX)
        let ay = abs(deltaY)
        if ax < 14 && ay < 14 { return .none }
        if ax > ay * 1.15 { return .seek }
        return startXRatio < 0.5 ? .brightness : .volume
    }

    public static func exportVocabToAnkiTsv(_ cards: [VocabCardItem]) -> String {
        func sanitize(_ s: String) -> String {
            s.replacingOccurrences(of: "\t", with: " ")
                .replacingOccurrences(of: "\r", with: " ")
                .replacingOccurrences(of: "\n", with: " ")
        }
        return cards.map { c in
            let front = sanitize("\(c.word) \(c.phonetic)".trimmingCharacters(in: .whitespaces))
            let back = sanitize("\(c.pos) \(c.meaningZh)<br><i>\(c.contextSentence)</i><br>\(c.contextTranslation)")
            return "\(front)\t\(back)\tPinShot_iOS_Study"
        }.joined(separator: "\n")
    }
}
