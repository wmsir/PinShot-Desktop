import CryptoKit
import Foundation

// ============================================================================
// 1. 4 MB Chunked Resumable Cloud Vault + SHA-256 Instant Upload & Sync Models
// ============================================================================

public let pinShotVaultChunkSizeBytes: Int = 4 * 1024 * 1024

public struct VaultChunkDescriptorV17: Equatable, Sendable {
    public let chunkIndex: Int
    public let offsetBytes: Int
    public let lengthBytes: Int
    public let sha256Hex: String
}

public struct VaultChunkPlanV17: Equatable, Sendable {
    public let fileName: String
    public let totalSizeBytes: Int
    public let fileSha256Hex: String
    public let chunkSizeBytes: Int
    public let chunks: [VaultChunkDescriptorV17]
}

public struct VaultVersionItemV17: Identifiable, Codable, Equatable, Sendable {
    public var id: String { versionId }
    public let versionId: String
    public let versionNumber: Int
    public let sizeBytes: Int64
    public let sha256: String
    public let createdAtMs: Int64
    public let note: String

    public init(versionId: String, versionNumber: Int, sizeBytes: Int64, sha256: String, createdAtMs: Int64, note: String = "") {
        self.versionId = versionId
        self.versionNumber = versionNumber
        self.sizeBytes = sizeBytes
        self.sha256 = sha256
        self.createdAtMs = createdAtMs
        self.note = note
    }
}

public struct VaultShareLinkInfoV17: Codable, Equatable, Sendable {
    public let shareId: String
    public let url: String
    public let extractCode: String
    public let expiresAtMs: Int64
}

public struct VaultOcrSearchHitV17: Identifiable, Codable, Equatable, Sendable {
    public var id: String { itemId }
    public let itemId: String
    public let fileName: String
    public let folderPath: String
    public let snippet: String
    public let score: Double
}

public struct VaultSyncEventV17: Codable, Equatable, Sendable {
    public let seq: Int64
    public let eventType: String
    public let itemId: String
    public let name: String
    public let folderPath: String
    public let timestampMs: Int64

    public init(seq: Int64, eventType: String, itemId: String, name: String, folderPath: String, timestampMs: Int64) {
        self.seq = seq
        self.eventType = eventType
        self.itemId = itemId
        self.name = name
        self.folderPath = folderPath
        self.timestampMs = timestampMs
    }
}

// ============================================================================
// 2. Vocal Isolation DSP, Word Karaoke Sweep, ±0.1s Offset, Audio Tags, PGS & HDR
// ============================================================================

public enum VocalIsolationModeV17: String, CaseIterable, Codable, Equatable, Sendable {
    case original = "原声模式"
    case karaokeAccompaniment = "人声消除 · 伴奏模式"
    case vocalSolo = "人声提取 · 清唱精听"
}

public struct KaraokeWordSpanV17: Equatable, Sendable {
    public let text: String
    public let startMs: Int64
    public let endMs: Int64
}

public struct KaraokeLyricLineV17: Identifiable, Equatable, Sendable {
    public let id: String
    public let startMs: Int64
    public let endMs: Int64
    public let fullText: String
    public let words: [KaraokeWordSpanV17]
}

public struct KaraokeSweepStateV17: Equatable, Sendable {
    public let activeLineIndex: Int
    public let activeWordIndex: Int
    public let lineProgress: Double
    public let wordProgress: Double
    public let effectiveTimeMs: Int64
}

public struct AudioMetadataTagsV17: Equatable, Sendable {
    public var format: String
    public var title: String
    public var artist: String
    public var album: String
    public var year: String
    public var lyrics: String

    public init(format: String = "MP3", title: String = "", artist: String = "", album: String = "", year: String = "", lyrics: String = "") {
        self.format = format
        self.title = title
        self.artist = artist
        self.album = album
        self.year = year
        self.lyrics = lyrics
    }
}

public struct PgsSubtitleFrameV17: Equatable, Sendable {
    public let ptsMs: Int64
    public let width: Int
    public let height: Int
    public let x: Int
    public let y: Int
    public let rgba: [UInt8]
    public let isClearScreen: Bool
}

public enum HdrTransferModeV17: String, CaseIterable, Codable, Equatable, Sendable {
    case hdr10Pq = "HDR10 (ST.2084 PQ)"
    case hlg = "HLG (BT.2100)"
}

public enum ToneMapCurvePresetV17: String, CaseIterable, Codable, Equatable, Sendable {
    case acesFilmic = "电影 ACES 曲线"
    case hableUncharted = "Hable 柔和压制"
    case reinhardBalanced = "Reinhard 均衡"
}

// ============================================================================
// Unified Cloud Vault & Karaoke / Media v1.17 Core Engine
// ============================================================================

public enum CloudVaultAndKaraokeV17Core {
    public static let offsetStepMs: Int64 = 100
    public static let maxOffsetMs: Int64 = 30_000

    // ------------------------------------------------------------------------
    // A. 4 MB Chunked Resumable Cloud Vault + SHA-256 Instant Upload & Reducers
    // ------------------------------------------------------------------------

    public static func sha256Hex(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    public static func planChunkedUpload(
        fileName: String,
        data: Data,
        chunkSizeBytes: Int = pinShotVaultChunkSizeBytes
    ) -> VaultChunkPlanV17 {
        let safeChunk = max(64 * 1024, chunkSizeBytes)
        var chunks: [VaultChunkDescriptorV17] = []
        var off = 0
        var idx = 0
        while off < data.count {
            let len = min(safeChunk, data.count - off)
            let slice = data.subdata(in: off..<(off + len))
            chunks.append(VaultChunkDescriptorV17(chunkIndex: idx, offsetBytes: off, lengthBytes: len, sha256Hex: sha256Hex(slice)))
            idx += 1
            off += len
        }
        return VaultChunkPlanV17(
            fileName: fileName,
            totalSizeBytes: data.count,
            fileSha256Hex: sha256Hex(data),
            chunkSizeBytes: safeChunk,
            chunks: chunks
        )
    }

    public static func computeRemainingChunks(plan: VaultChunkPlanV17, uploadedIndices: Set<Int>) -> [VaultChunkDescriptorV17] {
        plan.chunks.filter { !uploadedIndices.contains($0.chunkIndex) }
    }

    public static func pruneToMaxFiveVersions(_ versions: [VaultVersionItemV17]) -> [VaultVersionItemV17] {
        Array(versions.sorted { $0.versionNumber > $1.versionNumber }.prefix(5))
    }

    public static func applySyncEventsLocally(
        existing: [String: (name: String, folderPath: String)],
        events: [VaultSyncEventV17]
    ) -> [String: (name: String, folderPath: String)] {
        var out = existing
        for ev in events.sorted(by: { $0.seq < $1.seq }) {
            switch ev.eventType.lowercased() {
            case "upsert", "rename", "move", "restore":
                out[ev.itemId] = (ev.name, ev.folderPath)
            case "trash", "purge":
                out.removeValue(forKey: ev.itemId)
            default: break
            }
        }
        return out
    }

    public static func buildVaultApiRequest(
        apiBase: String = "https://fwpt.cn",
        path: String,
        method: String = "POST",
        accessToken: String,
        jsonBody: [String: Any]? = nil
    ) -> URLRequest? {
        let base = apiBase.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard let url = URL(string: "\(base)\(path)") else { return nil }
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue("Bearer \(accessToken.trimmingCharacters(in: .whitespaces))", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        if let body = jsonBody, let encoded = try? JSONSerialization.data(withJSONObject: body, options: [.sortedKeys]) {
            req.httpBody = encoded
            req.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        }
        return req
    }

    // ------------------------------------------------------------------------
    // B. Vocal Isolation PCM DSP Engine
    // ------------------------------------------------------------------------

    public static func processStereoPcm16(
        interleaved: [Int16],
        sampleRateHz: Int = 44_100,
        mode: VocalIsolationModeV17,
        strength: Double = 0.92
    ) -> [Int16] {
        guard mode != .original, interleaved.count >= 2 else { return interleaved }
        let k = max(0.0, min(1.0, strength))
        var out = [Int16](repeating: 0, count: interleaved.count)
        let dt = 1.0 / Double(max(8000, sampleRateHz))
        let alphaBass = dt / ((1.0 / (2.0 * .pi * 180.0)) + dt)
        let alphaHigh = dt / ((1.0 / (2.0 * .pi * 5500.0)) + dt)

        var bassMid = 0.0
        var highMid = 0.0
        var i = 0
        while i + 1 < interleaved.count {
            let l = Double(interleaved[i])
            let r = Double(interleaved[i + 1])
            let mid = (l + r) * 0.5
            let side = (l - r) * 0.5
            bassMid += alphaBass * (mid - bassMid)
            highMid += alphaHigh * (mid - highMid)
            let vocalBand = highMid - bassMid
            let airMid = mid - highMid

            let outL: Double
            let outR: Double
            switch mode {
            case .karaokeAccompaniment:
                let suppressed = bassMid + airMid + vocalBand * (1.0 - k)
                outL = suppressed + side
                outR = suppressed - side
            case .vocalSolo:
                let em = abs(vocalBand); let es = abs(side)
                let cw = (em + es) > 1.0 ? max(0.0, min(1.0, em / (em + es * 1.4))) : 0.0
                let v = vocalBand * (0.25 + 0.75 * cw) * (1.0 + 0.25 * k)
                outL = v * k + l * (1.0 - k)
                outR = v * k + r * (1.0 - k)
            case .original:
                outL = l; outR = r
            }
            out[i] = Int16(max(-32768, min(32767, Int(outL.rounded()))))
            out[i + 1] = Int16(max(-32768, min(32767, Int(outR.rounded()))))
            i += 2
        }
        return out
    }

    // ------------------------------------------------------------------------
    // C. Word-Level Karaoke Sweep + ±0.1s Lyrics Offset
    // ------------------------------------------------------------------------

    public static func adjustLyricsOffsetMs(_ currentMs: Int64, deltaStepsOf100Ms: Int) -> Int64 {
        max(-maxOffsetMs, min(maxOffsetMs, currentMs + Int64(deltaStepsOf100Ms) * offsetStepMs))
    }

    public static func formatOffsetBadge(_ offsetMs: Int64) -> String {
        let sec = Double(offsetMs) / 1000.0
        return String(format: "%@%.1fs", offsetMs > 0 ? "+" : "", sec)
    }

    public static func parseEnhancedKaraokeLyrics(_ raw: String) -> [KaraokeLyricLineV17] {
        let lineRe = try? NSRegularExpression(pattern: #"\[(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?\]"#)
        let wordRe = try? NSRegularExpression(pattern: #"<(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?>([^<\n]*)"#)
        let assKRe = try? NSRegularExpression(pattern: #"\{\\[kK][fo]?(\d+)\}([^{]*)"#)

        var parsed: [KaraokeLyricLineV17] = []
        let lines = raw.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n", omittingEmptySubsequences: true)

        for (idx, rawSub) in lines.enumerated() {
            let trimmed = rawSub.trimmingCharacters(in: .whitespaces)
            if trimmed.lowercased().hasPrefix("dialogue:"), let kr = assKRe {
                let payload = String(trimmed.dropFirst(9)).trimmingCharacters(in: .whitespaces)
                let fields = payload.split(separator: ",", maxSplits: 9, omittingEmptySubsequences: false).map(String.init)
                if fields.count >= 10 {
                    let sMs = SubtitleStudyEngine.parseTimestampToMs(fields[1])
                    let eMs = SubtitleStudyEngine.parseTimestampToMs(fields[2])
                    let body = fields[9]
                    let matches = kr.matches(in: body, range: NSRange(body.startIndex..<body.endIndex, in: body))
                    var cur = sMs; var words: [KaraokeWordSpanV17] = []; var full = ""
                    for m in matches {
                        let cs = Range(m.range(at: 1), in: body).flatMap { Int64(body[$0]) } ?? 20
                        let txt = Range(m.range(at: 2), in: body).map { String(body[$0]) } ?? ""
                        let d = max(30, cs * 10)
                        words.append(KaraokeWordSpanV17(text: txt, startMs: cur, endMs: cur + d))
                        full += txt; cur += d
                    }
                    if !words.isEmpty {
                        parsed.append(KaraokeLyricLineV17(id: "ass_k_\(idx)", startMs: sMs, endMs: max(eMs, cur), fullText: full.trimmingCharacters(in: .whitespaces), words: words))
                    }
                    continue
                }
            }
            guard let lr = lineRe,
                  let lm = lr.firstMatch(in: trimmed, range: NSRange(trimmed.startIndex..<trimmed.endIndex, in: trimmed)),
                  let fullR = Range(lm.range, in: trimmed) else { continue }
            let startMs = extractTagMs(trimmed, match: lm)
            let body = String(trimmed[fullR.upperBound...]).trimmingCharacters(in: .whitespaces)
            guard !body.isEmpty else { continue }
            let wMatches = wordRe?.matches(in: body, range: NSRange(body.startIndex..<body.endIndex, in: body)) ?? []
            if !wMatches.isEmpty {
                var words: [KaraokeWordSpanV17] = []
                var full = ""
                for i in wMatches.indices {
                    let ws = extractTagMs(body, match: wMatches[i])
                    let we = i + 1 < wMatches.count ? extractTagMs(body, match: wMatches[i + 1]) : ws + 600
                    let txt = Range(wMatches[i].range(at: 4), in: body).map { String(body[$0]) } ?? ""
                    if !txt.isEmpty {
                        words.append(KaraokeWordSpanV17(text: txt, startMs: ws, endMs: max(ws + 50, we)))
                        full += txt
                    }
                }
                parsed.append(KaraokeLyricLineV17(id: "elrc_\(idx)", startMs: startMs, endMs: words.last?.endMs ?? (startMs + 3000), fullText: full.trimmingCharacters(in: .whitespaces), words: words))
            } else {
                parsed.append(KaraokeLyricLineV17(id: "lrc_\(idx)", startMs: startMs, endMs: startMs + 3500, fullText: body, words: []))
            }
        }
        let sorted = parsed.sorted { $0.startMs < $1.startMs }
        return sorted.enumerated().map { idx, line in
            let nextStart = idx + 1 < sorted.count ? sorted[idx + 1].startMs : line.startMs + 3500
            let endMs = !line.words.isEmpty ? max(line.endMs, line.startMs + 250) : max(line.startMs + 400, nextStart)
            let words = !line.words.isEmpty ? line.words : synthesizeWords(line.fullText, startMs: line.startMs, endMs: endMs)
            return KaraokeLyricLineV17(id: line.id, startMs: line.startMs, endMs: endMs, fullText: line.fullText, words: words)
        }
    }

    public static func evaluateKaraokeSweep(lines: [KaraokeLyricLineV17], positionMs: Int64, offsetMs: Int64) -> KaraokeSweepStateV17 {
        let eff = positionMs - offsetMs
        guard let lineIdx = lines.lastIndex(where: { eff >= $0.startMs }) else {
            return KaraokeSweepStateV17(activeLineIndex: -1, activeWordIndex: -1, lineProgress: 0, wordProgress: 0, effectiveTimeMs: eff)
        }
        let line = lines[lineIdx]
        let lProg = max(0.0, min(1.0, Double(eff - line.startMs) / Double(max(1, line.endMs - line.startMs))))
        guard let wIdx = line.words.lastIndex(where: { eff >= $0.startMs }) else {
            return KaraokeSweepStateV17(activeLineIndex: lineIdx, activeWordIndex: 0, lineProgress: lProg, wordProgress: 0, effectiveTimeMs: eff)
        }
        let w = line.words[wIdx]
        let wProg = max(0.0, min(1.0, Double(eff - w.startMs) / Double(max(1, w.endMs - w.startMs))))
        return KaraokeSweepStateV17(activeLineIndex: lineIdx, activeWordIndex: wIdx, lineProgress: lProg, wordProgress: wProg, effectiveTimeMs: eff)
    }

    // ------------------------------------------------------------------------
    // D. MP3 (ID3v2) / FLAC (Vorbis Comment) / M4A (ilst) Tag & Lyrics Editor
    // ------------------------------------------------------------------------

    public static func readAudioTags(_ data: Data) -> AudioMetadataTagsV17 {
        let b = [UInt8](data)
        if b.count >= 4, String(bytes: b[0..<4], encoding: .ascii) == "fLaC" { return readFlac(b) }
        if b.count >= 12, String(bytes: b[4..<8], encoding: .ascii) == "ftyp" { return readM4a(b) }
        if b.count >= 10, String(bytes: b[0..<3], encoding: .ascii) == "ID3" { return readMp3(b) }
        return AudioMetadataTagsV17(format: "MP3")
    }

    public static func writeAudioTags(_ data: Data, tags: AudioMetadataTagsV17) -> Data {
        let b = [UInt8](data)
        if b.count >= 4, String(bytes: b[0..<4], encoding: .ascii) == "fLaC" { return Data(writeFlac(b, tags: tags)) }
        if b.count >= 12, String(bytes: b[4..<8], encoding: .ascii) == "ftyp" { return Data(writeM4a(b, tags: tags)) }
        return Data(writeMp3(b, tags: tags))
    }

    private static func readMp3(_ b: [UInt8]) -> AudioMetadataTagsV17 {
        let sz = decodeSyncSafe(b, 6)
        let end = min(b.count, 10 + sz)
        var pos = 10
        var t = AudioMetadataTagsV17(format: "MP3")
        while pos + 10 <= end {
            let id = String(bytes: b[pos..<(pos + 4)], encoding: .ascii) ?? ""
            if id.isEmpty || b[pos] == 0 { break }
            let flen = Int(readBE32(b, pos + 4)); pos += 10
            guard flen > 0, pos + flen <= end else { break }
            let p = Array(b[pos..<(pos + flen)]); pos += flen
            switch id {
            case "TIT2": t.title = decodeId3Text(p)
            case "TPE1": t.artist = decodeId3Text(p)
            case "TALB": t.album = decodeId3Text(p)
            case "TYER", "TDRC": t.year = decodeId3Text(p)
            case "USLT": t.lyrics = decodeId3Uslt(p)
            default: break
            }
        }
        return t
    }

    private static func writeMp3(_ b: [UInt8], tags: AudioMetadataTagsV17) -> [UInt8] {
        let audioOff = (b.count >= 10 && String(bytes: b[0..<3], encoding: .ascii) == "ID3") ? min(b.count, 10 + decodeSyncSafe(b, 6)) : 0
        var body: [UInt8] = []
        func addText(_ id: String, _ val: String) {
            guard !val.isEmpty else { return }
            let p = [UInt8(3)] + [UInt8](val.utf8)
            body.append(contentsOf: id.utf8)
            appendBE32(&body, UInt32(p.count))
            body.append(contentsOf: [0, 0])
            body.append(contentsOf: p)
        }
        addText("TIT2", tags.title); addText("TPE1", tags.artist); addText("TALB", tags.album); addText("TYER", tags.year)
        if !tags.lyrics.isEmpty {
            let p = [UInt8(3)] + [UInt8]("und".utf8) + [0] + [UInt8](tags.lyrics.utf8)
            body.append(contentsOf: "USLT".utf8)
            appendBE32(&body, UInt32(p.count))
            body.append(contentsOf: [0, 0])
            body.append(contentsOf: p)
        }
        var out: [UInt8] = [UInt8]("ID3".utf8) + [4, 0, 0] + encodeSyncSafe(body.count) + body
        if audioOff < b.count { out.append(contentsOf: b[audioOff..<b.count]) }
        return out
    }

    private static func readFlac(_ b: [UInt8]) -> AudioMetadataTagsV17 {
        var pos = 4
        var t = AudioMetadataTagsV17(format: "FLAC")
        while pos + 4 <= b.count {
            let hdr = b[pos]
            let isLast = (hdr & 0x80) != 0
            let bType = hdr & 0x7F
            let len = (Int(b[pos + 1]) << 16) | (Int(b[pos + 2]) << 8) | Int(b[pos + 3])
            pos += 4
            guard pos + len <= b.count else { break }
            if bType == 4 {
                let blk = Array(b[pos..<(pos + len)])
                var bp = 0
                if bp + 4 <= blk.count {
                    let vLen = Int(readLE32(blk, bp)); bp += 4 + max(0, vLen)
                    if bp + 4 <= blk.count {
                        let cnt = Int(readLE32(blk, bp)); bp += 4
                        for _ in 0..<cnt {
                            guard bp + 4 <= blk.count else { break }
                            let cl = Int(readLE32(blk, bp)); bp += 4
                            guard bp + cl <= blk.count else { break }
                            let kv = String(bytes: blk[bp..<(bp + cl)], encoding: .utf8) ?? ""
                            bp += cl
                            if let eq = kv.firstIndex(of: "=") {
                                let k = kv[..<eq].uppercased(); let v = String(kv[kv.index(after: eq)...])
                                switch k {
                                case "TITLE": t.title = v
                                case "ARTIST": t.artist = v
                                case "ALBUM": t.album = v
                                case "DATE", "YEAR": t.year = v
                                case "LYRICS", "UNSYNCEDLYRICS": t.lyrics = v
                                default: break
                                }
                            }
                        }
                    }
                }
            }
            pos += len
            if isLast { break }
        }
        return t
    }

    private static func writeFlac(_ b: [UInt8], tags: AudioMetadataTagsV17) -> [UInt8] {
        var blocks: [(UInt8, [UInt8])] = []
        var pos = 4
        while pos + 4 <= b.count {
            let hdr = b[pos]; let isLast = (hdr & 0x80) != 0; let bType = hdr & 0x7F
            let len = (Int(b[pos + 1]) << 16) | (Int(b[pos + 2]) << 8) | Int(b[pos + 3])
            pos += 4
            guard pos + len <= b.count else { break }
            if bType != 4 { blocks.append((bType, Array(b[pos..<(pos + len)]))) }
            pos += len
            if isLast { break }
        }
        let tail = pos < b.count ? Array(b[pos..<b.count]) : []
        var comments: [String] = []
        if !tags.title.isEmpty { comments.append("TITLE=\(tags.title)") }
        if !tags.artist.isEmpty { comments.append("ARTIST=\(tags.artist)") }
        if !tags.album.isEmpty { comments.append("ALBUM=\(tags.album)") }
        if !tags.year.isEmpty { comments.append("DATE=\(tags.year)") }
        if !tags.lyrics.isEmpty { comments.append("LYRICS=\(tags.lyrics)") }
        var vc: [UInt8] = []
        let vend = [UInt8]("PinShot".utf8)
        appendLE32(&vc, UInt32(vend.count)); vc.append(contentsOf: vend)
        appendLE32(&vc, UInt32(comments.count))
        for c in comments {
            let cb = [UInt8](c.utf8)
            appendLE32(&vc, UInt32(cb.count)); vc.append(contentsOf: cb)
        }
        blocks.append((4, vc))

        var out: [UInt8] = [UInt8]("fLaC".utf8)
        for (i, blk) in blocks.enumerated() {
            out.append((i == blocks.count - 1 ? 0x80 : 0x00) | (blk.0 & 0x7F))
            let n = blk.1.count
            out.append(UInt8((n >> 16) & 0xFF)); out.append(UInt8((n >> 8) & 0xFF)); out.append(UInt8(n & 0xFF))
            out.append(contentsOf: blk.1)
        }
        out.append(contentsOf: tail)
        return out
    }

    private static func readM4a(_ b: [UInt8]) -> AudioMetadataTagsV17 {
        var t = AudioMetadataTagsV17(format: "M4A")
        func scan(_ start: Int, _ end: Int, _ depth: Int) {
            if depth > 8 { return }
            var p = start
            while p + 8 <= end {
                let sz = Int(readBE32(b, p))
                if sz < 8 || p + sz > end { break }
                let atom = String(bytes: b[(p + 4)..<(p + 8)], encoding: .isoLatin1) ?? ""
                let bs = p + 8; let be = p + sz
                switch atom {
                case "moov", "udta", "ilst": scan(bs, be, depth + 1)
                case "meta": if bs + 4 <= be { scan(bs + 4, be, depth + 1) }
                case "\u{00A9}nam": t.title = extractMp4Text(b, bs, be)
                case "\u{00A9}ART": t.artist = extractMp4Text(b, bs, be)
                case "\u{00A9}alb": t.album = extractMp4Text(b, bs, be)
                case "\u{00A9}day": t.year = extractMp4Text(b, bs, be)
                case "\u{00A9}lyr": t.lyrics = extractMp4Text(b, bs, be)
                default: break
                }
                p = be
            }
        }
        scan(0, b.count, 0)
        return t
    }

    private static func writeM4a(_ b: [UInt8], tags: AudioMetadataTagsV17) -> [UInt8] {
        func atom(_ type: String, _ body: [UInt8]) -> [UInt8] {
            var r: [UInt8] = []
            appendBE32(&r, UInt32(8 + body.count))
            r.append(contentsOf: type.data(using: .isoLatin1) ?? Data())
            r.append(contentsOf: body)
            return r
        }
        func ilstItem(_ code: String, _ val: String) -> [UInt8] {
            guard !val.isEmpty else { return [] }
            var d: [UInt8] = []
            appendBE32(&d, 1); appendBE32(&d, 0); d.append(contentsOf: val.utf8)
            return atom(code, atom("data", d))
        }
        let ilst = atom("ilst",
            ilstItem("\u{00A9}nam", tags.title)
            + ilstItem("\u{00A9}ART", tags.artist)
            + ilstItem("\u{00A9}alb", tags.album)
            + ilstItem("\u{00A9}day", tags.year)
            + ilstItem("\u{00A9}lyr", tags.lyrics)
        )
        let udta = atom("udta", atom("meta", [0, 0, 0, 0] + ilst))
        var out: [UInt8] = []; var foundMoov = false; var p = 0
        while p + 8 <= b.count {
            let sz = Int(readBE32(b, p))
            if sz < 8 || p + sz > b.count { break }
            let tp = String(bytes: b[(p + 4)..<(p + 8)], encoding: .isoLatin1) ?? ""
            if tp == "moov" {
                foundMoov = true
                var kids: [UInt8] = []; var cp = p + 8; let cEnd = p + sz
                while cp + 8 <= cEnd {
                    let csz = Int(readBE32(b, cp))
                    if csz < 8 || cp + csz > cEnd { break }
                    let ctp = String(bytes: b[(cp + 4)..<(cp + 8)], encoding: .isoLatin1) ?? ""
                    if ctp != "udta" { kids.append(contentsOf: b[cp..<(cp + csz)]) }
                    cp += csz
                }
                kids.append(contentsOf: udta)
                out.append(contentsOf: atom("moov", kids))
            } else {
                out.append(contentsOf: b[p..<(p + sz)])
            }
            p += sz
        }
        if !foundMoov { out.append(contentsOf: atom("moov", udta)) }
        return out
    }

    // ------------------------------------------------------------------------
    // E. Blu-ray PGS (.sup) Binary Graphic Subtitle Parser
    // ------------------------------------------------------------------------

    public static func parsePgsSupStream(_ data: Data) -> [PgsSubtitleFrameV17] {
        let b = [UInt8](data)
        var frames: [PgsSubtitleFrameV17] = []
        var palette = Array(repeating: [UInt8](repeating: 0, count: 4), count: 256)
        var ptsMs: Int64 = 0; var objW = 0; var objH = 0; var objX = 0; var objY = 0
        var rle: [UInt8] = []; var hasObj = false

        var pos = 0
        while pos + 13 <= b.count {
            if b[pos] != 0x50 || b[pos + 1] != 0x47 { pos += 1; continue }
            let pts90 = Int64(readBE32(b, pos + 2))
            let segType = b[pos + 10]
            let segSize = Int(readBE16(b, pos + 11))
            pos += 13
            guard pos + segSize <= b.count else { break }
            let payload = Array(b[pos..<(pos + segSize)])
            pos += segSize
            switch segType {
            case 0x16:
                ptsMs = pts90 / 90
                hasObj = payload.count >= 11 && payload[10] > 0
                if hasObj && payload.count >= 19 {
                    objX = Int(readBE16(payload, 15)); objY = Int(readBE16(payload, 17))
                }
            case 0x14:
                var pp = 2
                while pp + 5 <= payload.count {
                    let idx = Int(payload[pp])
                    let y = Double(payload[pp + 1])
                    let cr = Double(payload[pp + 2]) - 128.0
                    let cb = Double(payload[pp + 3]) - 128.0
                    let r = UInt8(max(0, min(255, Int((y + 1.402 * cr).rounded()))))
                    let g = UInt8(max(0, min(255, Int((y - 0.344136 * cb - 0.714136 * cr).rounded()))))
                    let bl = UInt8(max(0, min(255, Int((y + 1.772 * cb).rounded()))))
                    palette[idx] = [r, g, bl, payload[pp + 4]]
                    pp += 5
                }
            case 0x15:
                if payload.count >= 11 {
                    objW = Int(readBE16(payload, 7)); objH = Int(readBE16(payload, 9))
                    rle = Array(payload.dropFirst(11))
                }
            case 0x80:
                if !hasObj || objW <= 0 || objH <= 0 {
                    frames.append(PgsSubtitleFrameV17(ptsMs: ptsMs, width: 0, height: 0, x: 0, y: 0, rgba: [], isClearScreen: true))
                } else {
                    frames.append(PgsSubtitleFrameV17(ptsMs: ptsMs, width: objW, height: objH, x: objX, y: objY, rgba: decodePgsRle(rle, w: objW, h: objH, palette: palette), isClearScreen: false))
                }
                objW = 0; objH = 0; rle = []
            default: break
            }
        }
        return frames
    }

    public static func buildSyntheticSupPacket(ptsMs: Int64, width: Int, height: Int) -> Data {
        var out: [UInt8] = []
        func seg(_ type: UInt8, _ payload: [UInt8]) {
            out.append(contentsOf: [0x50, 0x47])
            appendBE32(&out, UInt32(ptsMs * 90))
            appendBE32(&out, 0)
            out.append(type)
            appendBE16(&out, UInt16(payload.count))
            out.append(contentsOf: payload)
        }
        var pcs = [UInt8](repeating: 0, count: 19)
        pcs[0] = 0x07; pcs[1] = 0x80; pcs[2] = 0x04; pcs[3] = 0x38; pcs[10] = 1
        pcs[15] = 0; pcs[16] = 100; pcs[17] = 0x03; pcs[18] = 0x84
        seg(0x16, pcs)
        seg(0x14, [0, 0, 1, 235, 128, 128, 255])
        var rle: [UInt8] = []
        for _ in 0..<height { rle.append(contentsOf: [0x00, UInt8(0x80 | min(63, width)), 1, 0x00, 0x00]) }
        let dLen = 4 + rle.count
        var ods: [UInt8] = [0, 0, 0, 0xC0, UInt8((dLen >> 16) & 0xFF), UInt8((dLen >> 8) & 0xFF), UInt8(dLen & 0xFF)]
        appendBE16(&ods, UInt16(width)); appendBE16(&ods, UInt16(height))
        ods.append(contentsOf: rle)
        seg(0x15, ods)
        seg(0x80, [])
        return Data(out)
    }

    // ------------------------------------------------------------------------
    // F. HDR10 (PQ ST.2084) & HLG -> SDR Tone Mapping LUT & Pixel Filter
    // ------------------------------------------------------------------------

    public static func pqEotfNits(_ signal: Double) -> Double {
        let e = max(0.0, min(1.0, signal))
        let p = pow(e, 1.0 / 78.84375)
        let num = max(0.0, p - 0.8359375)
        let den = max(1e-9, 18.8515625 - 18.6875 * p)
        return pow(num / den, 1.0 / 0.1593017578125) * 10_000.0
    }

    public static func hlgEotfNits(_ signal: Double, peakNits: Double = 1000.0) -> Double {
        let e = max(0.0, min(1.0, signal))
        let a = 0.17883277; let b = 1.0 - 4.0 * a; let c = 0.5 - a * log(4.0 * a)
        let scene = e <= 0.5 ? (e * e) / 3.0 : (exp((e - c) / a) + b) / 12.0
        return pow(scene, 1.2) * peakNits
    }

    public static func applyToneCurve(_ x: Double, preset: ToneMapCurvePresetV17) -> Double {
        let v = max(0.0, x)
        switch preset {
        case .acesFilmic:
            return max(0.0, min(1.0, (v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14)))
        case .hableUncharted:
            func h(_ u: Double) -> Double { ((u * (0.15 * u + 0.05) + 0.004) / (u * (0.15 * u + 0.50) + 0.06)) - 0.02 / 0.30 }
            return max(0.0, min(1.0, h(v * 2.0) / h(11.2)))
        case .reinhardBalanced:
            return max(0.0, min(1.0, v / (1.0 + v)))
        }
    }

    public static func buildToneMappingLut1D(
        transfer: HdrTransferModeV17 = .hdr10Pq,
        curve: ToneMapCurvePresetV17 = .acesFilmic,
        sdrTargetNits: Double = 203.0,
        size: Int = 256
    ) -> [Int] {
        let n = max(16, size)
        return (0..<n).map { i in
            let norm = Double(i) / Double(n - 1)
            let nits = transfer == .hdr10Pq ? pqEotfNits(norm) : hlgEotfNits(norm)
            let lin = applyToneCurve(nits / max(80.0, sdrTargetNits), preset: curve)
            let srgb = lin <= 0.0031308 ? 12.92 * lin : 1.055 * pow(lin, 1.0 / 2.4) - 0.055
            return max(0, min(255, Int((srgb * 255.0).rounded())))
        }
    }

    public static func toneMapRgbaBuffer(
        _ input: RgbaBufferV17,
        transfer: HdrTransferModeV17 = .hdr10Pq,
        curve: ToneMapCurvePresetV17 = .acesFilmic,
        sdrTargetNits: Double = 203.0
    ) -> RgbaBufferV17 {
        var out = input.rgba
        let safeTarget = max(80.0, sdrTargetNits)
        func toSrgb(_ c: Double) -> UInt8 {
            let lin = max(0.0, min(1.0, c))
            let s = lin <= 0.0031308 ? 12.92 * lin : 1.055 * pow(lin, 1.0 / 2.4) - 0.055
            return UInt8(max(0, min(255, Int((s * 255.0).rounded()))))
        }
        for px in 0..<(input.width * input.height) {
            let rn = transfer == .hdr10Pq ? pqEotfNits(Double(input.rgba[px * 4]) / 255.0) : hlgEotfNits(Double(input.rgba[px * 4]) / 255.0)
            let gn = transfer == .hdr10Pq ? pqEotfNits(Double(input.rgba[px * 4 + 1]) / 255.0) : hlgEotfNits(Double(input.rgba[px * 4 + 1]) / 255.0)
            let bn = transfer == .hdr10Pq ? pqEotfNits(Double(input.rgba[px * 4 + 2]) / 255.0) : hlgEotfNits(Double(input.rgba[px * 4 + 2]) / 255.0)
            let r7 = max(0.0, 1.6605 * rn - 0.5876 * gn - 0.0728 * bn) / safeTarget
            let g7 = max(0.0, -0.1246 * rn + 1.1329 * gn - 0.0083 * bn) / safeTarget
            let b7 = max(0.0, -0.0182 * rn - 0.1006 * gn + 1.1187 * bn) / safeTarget
            out[px * 4] = toSrgb(applyToneCurve(r7, preset: curve))
            out[px * 4 + 1] = toSrgb(applyToneCurve(g7, preset: curve))
            out[px * 4 + 2] = toSrgb(applyToneCurve(b7, preset: curve))
        }
        return RgbaBufferV17(rgba: out, width: input.width, height: input.height)
    }

    // ------------------------------------------------------------------------
    // Private Helpers
    // ------------------------------------------------------------------------

    private static func extractTagMs(_ s: String, match: NSTextCheckingResult) -> Int64 {
        let mins = Range(match.range(at: 1), in: s).flatMap { Int64(s[$0]) } ?? 0
        let secs = Range(match.range(at: 2), in: s).flatMap { Int64(s[$0]) } ?? 0
        let frac = Range(match.range(at: 3), in: s).map { String(s[$0]) } ?? ""
        let ms: Int64 = frac.count == 1 ? (Int64(frac) ?? 0) * 100 : (frac.count == 2 ? (Int64(frac) ?? 0) * 10 : (Int64(frac) ?? 0))
        return mins * 60_000 + secs * 1000 + ms
    }

    private static func synthesizeWords(_ text: String, startMs: Int64, endMs: Int64) -> [KaraokeWordSpanV17] {
        let chars = Array(text)
        guard !chars.isEmpty else { return [] }
        let span = max(100, endMs - startMs)
        let step = max(40, span / Int64(chars.count))
        var cur = startMs
        return chars.enumerated().map { idx, ch in
            let wEnd = idx == chars.count - 1 ? max(cur + 40, endMs) : cur + step
            defer { cur = wEnd }
            return KaraokeWordSpanV17(text: String(ch), startMs: cur, endMs: wEnd)
        }
    }

    private static func decodePgsRle(_ rle: [UInt8], w: Int, h: Int, palette: [[UInt8]]) -> [UInt8] {
        var rgba = [UInt8](repeating: 0, count: w * h * 4)
        var x = 0; var y = 0; var i = 0
        func put(_ cIdx: Int, _ cnt: Int) {
            let c = palette[cIdx & 0xFF]
            for _ in 0..<cnt {
                if x >= w || y >= h { break }
                let d = (y * w + x) * 4
                rgba[d] = c[0]; rgba[d + 1] = c[1]; rgba[d + 2] = c[2]; rgba[d + 3] = c[3]
                x += 1
            }
        }
        while i < rle.count && y < h {
            let b = Int(rle[i]); i += 1
            if b != 0 { put(b, 1) }
            else {
                guard i < rle.count else { break }
                let fl = Int(rle[i]); i += 1
                if fl == 0 { x = 0; y += 1 }
                else {
                    let mode = fl >> 6; let low6 = fl & 0x3F
                    switch mode {
                    case 0: put(0, low6)
                    case 1: if i < rle.count { put(0, (low6 << 8) | Int(rle[i])); i += 1 }
                    case 2: if i < rle.count { put(Int(rle[i]), low6); i += 1 }
                    case 3: if i + 1 < rle.count { let len = (low6 << 8) | Int(rle[i]); let col = Int(rle[i + 1]); i += 2; put(col, len) }
                    default: break
                    }
                }
            }
        }
        return rgba
    }

    private static func decodeId3Text(_ p: [UInt8]) -> String {
        guard p.count > 1 else { return "" }
        let body = Data(p.dropFirst())
        let enc: String.Encoding = p[0] == 1 ? .utf16 : (p[0] == 2 ? .utf16BigEndian : (p[0] == 3 ? .utf8 : .isoLatin1))
        return (String(data: body, encoding: enc) ?? "").trimmingCharacters(in: CharacterSet(charactersIn: "\0"))
    }

    private static func decodeId3Uslt(_ p: [UInt8]) -> String {
        guard p.count >= 5 else { return "" }
        var pos = 4
        while pos < p.count && p[pos] != 0 { pos += 1 }
        if pos < p.count { pos += 1 }
        if p[0] == 1 && pos < p.count && p[pos] == 0 { pos += 1 }
        let body = Data(p[min(pos, p.count)..<p.count])
        let enc: String.Encoding = p[0] == 1 ? .utf16 : (p[0] == 3 ? .utf8 : .isoLatin1)
        return (String(data: body, encoding: enc) ?? "").trimmingCharacters(in: CharacterSet(charactersIn: "\0"))
    }

    private static func extractMp4Text(_ b: [UInt8], _ start: Int, _ end: Int) -> String {
        var p = start
        while p + 16 <= end {
            let sz = Int(readBE32(b, p))
            if sz < 16 || p + sz > end { break }
            if String(bytes: b[(p + 4)..<(p + 8)], encoding: .ascii) == "data" {
                return String(bytes: b[(p + 16)..<(p + sz)], encoding: .utf8) ?? ""
            }
            p += sz
        }
        return ""
    }

    private static func decodeSyncSafe(_ b: [UInt8], _ off: Int) -> Int {
        (Int(b[off] & 0x7F) << 21) | (Int(b[off + 1] & 0x7F) << 14) | (Int(b[off + 2] & 0x7F) << 7) | Int(b[off + 3] & 0x7F)
    }

    private static func encodeSyncSafe(_ v: Int) -> [UInt8] {
        [UInt8((v >> 21) & 0x7F), UInt8((v >> 14) & 0x7F), UInt8((v >> 7) & 0x7F), UInt8(v & 0x7F)]
    }

    private static func appendLE32(_ out: inout [UInt8], _ v: UInt32) {
        out.append(UInt8(v & 0xFF)); out.append(UInt8((v >> 8) & 0xFF))
        out.append(UInt8((v >> 16) & 0xFF)); out.append(UInt8((v >> 24) & 0xFF))
    }

    private static func appendBE16(_ out: inout [UInt8], _ v: UInt16) {
        out.append(UInt8((v >> 8) & 0xFF)); out.append(UInt8(v & 0xFF))
    }

    private static func appendBE32(_ out: inout [UInt8], _ v: UInt32) {
        out.append(UInt8((v >> 24) & 0xFF)); out.append(UInt8((v >> 16) & 0xFF))
        out.append(UInt8((v >> 8) & 0xFF)); out.append(UInt8(v & 0xFF))
    }

    private static func readBE16(_ b: [UInt8], _ off: Int) -> UInt16 {
        (UInt16(b[off]) << 8) | UInt16(b[off + 1])
    }

    private static func readBE32(_ b: [UInt8], _ off: Int) -> UInt32 {
        (UInt32(b[off]) << 24) | (UInt32(b[off + 1]) << 16) | (UInt32(b[off + 2]) << 8) | UInt32(b[off + 3])
    }

    private static func readLE32(_ b: [UInt8], _ off: Int) -> UInt32 {
        UInt32(b[off]) | (UInt32(b[off + 1]) << 8) | (UInt32(b[off + 2]) << 16) | (UInt32(b[off + 3]) << 24)
    }
}
