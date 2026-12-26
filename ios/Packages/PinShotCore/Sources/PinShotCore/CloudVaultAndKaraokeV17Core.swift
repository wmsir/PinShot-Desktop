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
    // D. MP3 (ID3v2) / FLAC (Vorbis) / M4A (ilst) / OGG / OPUS / WAV / APE / WV Tag & Lyrics Editor
    // ------------------------------------------------------------------------

    public static func readAudioTags(_ data: Data) -> AudioMetadataTagsV17 {
        let b = [UInt8](data)
        if b.count >= 4, String(bytes: b[0..<4], encoding: .ascii) == "fLaC" { return readFlac(b) }
        if b.count >= 12, String(bytes: b[4..<8], encoding: .ascii) == "ftyp" { return readM4a(b) }
        if b.count >= 12,
           String(bytes: b[0..<4], encoding: .ascii) == "RIFF",
           String(bytes: b[8..<12], encoding: .ascii) == "WAVE" {
            return readWavTagsV18(b)
        }
        if b.count >= 4, String(bytes: b[0..<4], encoding: .ascii) == "OggS" {
            return readOggOrOpusTagsV18(b)
        }
        if b.count >= 4,
           (String(bytes: b[0..<4], encoding: .ascii) == "MAC " || String(bytes: b[0..<4], encoding: .ascii) == "wvpk") {
            return readApeOrWvTagsV18(b)
        }
        if b.count >= 32,
           String(bytes: b[(b.count - 32)..<(b.count - 24)], encoding: .ascii) == "APETAGEX" {
            return readApeOrWvTagsV18(b)
        }
        if b.count >= 10, String(bytes: b[0..<3], encoding: .ascii) == "ID3" { return readMp3(b) }
        return AudioMetadataTagsV17(format: "MP3")
    }

    public static func writeAudioTags(_ data: Data, tags: AudioMetadataTagsV17) -> Data {
        let b = [UInt8](data)
        if b.count >= 4, String(bytes: b[0..<4], encoding: .ascii) == "fLaC" { return Data(writeFlac(b, tags: tags)) }
        if b.count >= 12, String(bytes: b[4..<8], encoding: .ascii) == "ftyp" { return Data(writeM4a(b, tags: tags)) }
        if b.count >= 12,
           String(bytes: b[0..<4], encoding: .ascii) == "RIFF",
           String(bytes: b[8..<12], encoding: .ascii) == "WAVE" {
            return Data(writeWavTagsV18(b, tags: tags))
        }
        if b.count >= 4, String(bytes: b[0..<4], encoding: .ascii) == "OggS" {
            return Data(writeOggOrOpusTagsV18(b, tags: tags))
        }
        if b.count >= 4,
           (String(bytes: b[0..<4], encoding: .ascii) == "MAC " || String(bytes: b[0..<4], encoding: .ascii) == "wvpk") {
            return Data(writeApeOrWvTagsV18(b, tags: tags))
        }
        if b.count >= 32,
           String(bytes: b[(b.count - 32)..<(b.count - 24)], encoding: .ascii) == "APETAGEX" {
            return Data(writeApeOrWvTagsV18(b, tags: tags))
        }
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

    private static func readLE16(_ b: [UInt8], _ off: Int) -> UInt16 {
        UInt16(b[off]) | (UInt16(b[off + 1]) << 8)
    }

    private static func appendLE16(_ out: inout [UInt8], _ v: UInt16) {
        out.append(UInt8(v & 0xFF)); out.append(UInt8((v >> 8) & 0xFF))
    }

    // ------------------------------------------------------------------------
    // G. v1.18 Cloud Vault Format Whitelist & Folder Collection Share Client
    // ------------------------------------------------------------------------

    public static let vaultAllowedExtensionMimeMapV18: [String: String] = [
        // Archives
        "zip": "application/zip",
        "7z": "application/x-7z-compressed",
        "rar": "application/vnd.rar",
        "tar": "application/x-tar",
        "gz": "application/gzip",
        "tgz": "application/gzip",
        // Design / CAD / RAW / Photo
        "png": "image/png",
        "jpg": "image/jpeg",
        "jpeg": "image/jpeg",
        "webp": "image/webp",
        "gif": "image/gif",
        "psd": "image/vnd.adobe.photoshop",
        "psb": "image/vnd.adobe.photoshop",
        "dwg": "application/acad",
        "dxf": "application/dxf",
        "heic": "image/heic",
        "heif": "image/heif",
        "avif": "image/avif",
        "jxl": "image/jxl",
        "svg": "image/svg+xml",
        "ico": "image/x-icon",
        "cur": "image/x-icon",
        "tiff": "image/tiff",
        "tif": "image/tiff",
        "bmp": "image/bmp",
        "exr": "image/x-exr",
        "hdr": "image/vnd.radiance",
        "dng": "image/x-adobe-dng",
        "cr2": "image/x-canon-cr2",
        "cr3": "image/x-canon-cr3",
        "nef": "image/x-nikon-nef",
        "arw": "image/x-sony-arw",
        "orf": "image/x-olympus-orf",
        "rw2": "image/x-panasonic-rw2",
        "raf": "image/x-fuji-raf",
        // Docs / Books
        "pdf": "application/pdf",
        "ofd": "application/ofd",
        "docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "doc": "application/msword",
        "xls": "application/vnd.ms-excel",
        "ppt": "application/vnd.ms-powerpoint",
        "wps": "application/vnd.ms-works",
        "et": "application/vnd.ms-excel",
        "dps": "application/vnd.ms-powerpoint",
        "rtf": "application/rtf",
        "epub": "application/epub+zip",
        "html": "text/html",
        "htm": "text/html",
        "txt": "text/plain",
        "md": "text/markdown",
        "csv": "text/csv",
        "vcf": "text/vcard",
        // Audio / Video
        "mp3": "audio/mpeg",
        "flac": "audio/flac",
        "m4a": "audio/mp4",
        "wav": "audio/wav",
        "ogg": "audio/ogg",
        "opus": "audio/opus",
        "ape": "audio/x-ape",
        "wv": "audio/x-wavpack",
        "mp4": "video/mp4",
        "webm": "video/webm",
        "mov": "video/quicktime",
        "mkv": "video/x-matroska"
    ]

    public static func isVaultExtensionAllowedV18(_ fileName: String) -> Bool {
        let ext = (fileName as NSString).pathExtension.lowercased()
        return !ext.isEmpty && vaultAllowedExtensionMimeMapV18[ext] != nil
    }

    public static func mimeTypeForVaultFileV18(_ fileName: String) -> String {
        let ext = (fileName as NSString).pathExtension.lowercased()
        return vaultAllowedExtensionMimeMapV18[ext] ?? "application/octet-stream"
    }

    public static func buildCreateCollectionShareRequest(
        apiBase: String = "https://fwpt.cn/pinshot-api",
        accessToken: String,
        spec: VaultCollectionShareSpecV18
    ) -> URLRequest? {
        var payload: [String: Any] = [
            "folderPath": spec.folderPath.isEmpty ? "/" : spec.folderPath,
            "expiresInHours": max(1, min(720, spec.expiresInHours))
        ]
        if !spec.itemIds.isEmpty {
            payload["itemIds"] = spec.itemIds
        }
        if !spec.title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            payload["title"] = spec.title.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        if !spec.password.isEmpty {
            payload["password"] = spec.password
        }
        return buildVaultApiRequest(
            apiBase: apiBase,
            path: "/api/v1/vault/collections/share",
            method: "POST",
            accessToken: accessToken,
            jsonBody: payload
        )
    }

    public static func buildListCollectionSharesRequest(
        apiBase: String = "https://fwpt.cn/pinshot-api",
        accessToken: String
    ) -> URLRequest? {
        buildVaultApiRequest(
            apiBase: apiBase,
            path: "/api/v1/vault/collections",
            method: "GET",
            accessToken: accessToken
        )
    }

    public static func buildRevokeCollectionShareRequest(
        apiBase: String = "https://fwpt.cn/pinshot-api",
        accessToken: String,
        shareId: String
    ) -> URLRequest? {
        let safeId = shareId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !safeId.isEmpty else { return nil }
        return buildVaultApiRequest(
            apiBase: apiBase,
            path: "/api/v1/vault/collections/\(safeId)",
            method: "DELETE",
            accessToken: accessToken
        )
    }

    public static func buildFetchCollectionDetailRequest(
        apiBase: String = "https://fwpt.cn/pinshot-api",
        shareId: String,
        unlockToken: String = ""
    ) -> URLRequest? {
        let base = apiBase.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let safeId = shareId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !safeId.isEmpty, let url = URL(string: "\(base)/api/v1/vault/collections/\(safeId)") else { return nil }
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        if !unlockToken.isEmpty {
            req.setValue(unlockToken, forHTTPHeaderField: "X-Vault-Collection-Token")
            req.setValue("Bearer \(unlockToken)", forHTTPHeaderField: "Authorization")
        }
        return req
    }

    public static func buildUnlockCollectionShareRequest(
        apiBase: String = "https://fwpt.cn/pinshot-api",
        shareId: String,
        password: String
    ) -> URLRequest? {
        let base = apiBase.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let safeId = shareId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !safeId.isEmpty, let url = URL(string: "\(base)/api/v1/vault/collections/\(safeId)/unlock") else { return nil }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["password": password], options: [.sortedKeys])
        return req
    }

    public static func buildCollectionItemContentURL(
        apiBase: String = "https://fwpt.cn/pinshot-api",
        shareId: String,
        itemId: String,
        unlockToken: String = ""
    ) -> URL? {
        let base = apiBase.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let safeShare = shareId.trimmingCharacters(in: .whitespacesAndNewlines)
        let safeItem = itemId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !safeShare.isEmpty, !safeItem.isEmpty else { return nil }
        guard var comps = URLComponents(string: "\(base)/api/v1/vault/collections/\(safeShare)/items/\(safeItem)/content") else { return nil }
        if !unlockToken.isEmpty {
            comps.queryItems = [URLQueryItem(name: "token", value: unlockToken)]
        }
        return comps.url
    }

    public static func buildCollectionArchiveZipURL(
        apiBase: String = "https://fwpt.cn/pinshot-api",
        shareId: String,
        unlockToken: String = ""
    ) -> URL? {
        let base = apiBase.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let safeShare = shareId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !safeShare.isEmpty else { return nil }
        guard var comps = URLComponents(string: "\(base)/api/v1/vault/collections/\(safeShare)/archive.zip") else { return nil }
        if !unlockToken.isEmpty {
            comps.queryItems = [URLQueryItem(name: "token", value: unlockToken)]
        }
        return comps.url
    }

    public static func parseCollectionShareResponse(_ data: Data) -> Result<VaultCollectionShareResponseV18, Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(NSError(domain: "PinShotVault", code: 401, userInfo: [NSLocalizedDescriptionKey: "无法解析文件夹合集分享响应"]))
        }
        let shareId = (root["shareId"] as? String) ?? ""
        guard !shareId.isEmpty else {
            let msg = (root["error"] as? String) ?? (root["message"] as? String) ?? "创建文件夹合集分享失败"
            return .failure(NSError(domain: "PinShotVault", code: 402, userInfo: [NSLocalizedDescriptionKey: msg]))
        }
        let shareUrl = (root["shareUrl"] as? String) ?? "https://fwpt.cn/pinshot-vault.html?collection=\(shareId)"
        let hasPassword = (root["hasPassword"] as? Bool) ?? false
        let expiresAt = (root["expiresAt"] as? Int64)
            ?? (root["expiresAt"] as? NSNumber)?.int64Value
            ?? 0
        let itemCount = (root["itemCount"] as? Int) ?? (root["itemCount"] as? NSNumber)?.intValue ?? 0
        let title = (root["title"] as? String) ?? ""
        let folderPath = (root["folderPath"] as? String) ?? "/"
        return .success(VaultCollectionShareResponseV18(
            shareId: shareId,
            shareUrl: shareUrl,
            title: title,
            folderPath: folderPath,
            hasPassword: hasPassword,
            expiresAtMs: expiresAt,
            itemCount: itemCount
        ))
    }

    public static func parseCollectionDetailResponse(_ data: Data) -> Result<VaultCollectionDetailV18, Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(NSError(domain: "PinShotVault", code: 403, userInfo: [NSLocalizedDescriptionKey: "无法解析合集分享详情"]))
        }
        let shareId = (root["shareId"] as? String) ?? ""
        guard !shareId.isEmpty else {
            let msg = (root["error"] as? String) ?? "合集分享不存在或已失效"
            return .failure(NSError(domain: "PinShotVault", code: 404, userInfo: [NSLocalizedDescriptionKey: msg]))
        }
        let rawItems = (root["items"] as? [[String: Any]]) ?? []
        let items: [VaultCollectionItemV18] = rawItems.compactMap { obj in
            let itemId = (obj["itemId"] as? String) ?? (obj["id"] as? String) ?? ""
            guard !itemId.isEmpty else { return nil }
            let fileName = (obj["fileName"] as? String) ?? (obj["name"] as? String) ?? "file"
            let sizeBytes = (obj["sizeBytes"] as? Int64) ?? (obj["sizeBytes"] as? NSNumber)?.int64Value ?? 0
            let mime = (obj["mimeType"] as? String) ?? mimeTypeForVaultFileV18(fileName)
            let folder = (obj["folderPath"] as? String) ?? "/"
            return VaultCollectionItemV18(
                itemId: itemId,
                fileName: fileName,
                folderPath: folder,
                sizeBytes: sizeBytes,
                mimeType: mime
            )
        }
        return .success(VaultCollectionDetailV18(
            shareId: shareId,
            title: (root["title"] as? String) ?? "云文档合集",
            folderPath: (root["folderPath"] as? String) ?? "/",
            hasPassword: (root["hasPassword"] as? Bool) ?? false,
            locked: (root["locked"] as? Bool) ?? false,
            expiresAtMs: (root["expiresAt"] as? NSNumber)?.int64Value ?? 0,
            items: items
        ))
    }

    public static func parseCollectionUnlockResponse(_ data: Data) -> Result<VaultCollectionUnlockResponseV18, Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(NSError(domain: "PinShotVault", code: 405, userInfo: [NSLocalizedDescriptionKey: "无法解析提取码解锁响应"]))
        }
        let tok = (root["unlockToken"] as? String) ?? (root["token"] as? String) ?? ""
        guard !tok.isEmpty else {
            let msg = (root["error"] as? String) ?? "提取码错误或已过期"
            return .failure(NSError(domain: "PinShotVault", code: 406, userInfo: [NSLocalizedDescriptionKey: msg]))
        }
        let exp = (root["expiresAt"] as? NSNumber)?.int64Value ?? 0
        return .success(VaultCollectionUnlockResponseV18(unlockToken: tok, expiresAtMs: exp))
    }

    // ------------------------------------------------------------------------
    // H. v1.18 Multi-Format WAV (8/16/24/32-bit PCM & 32-bit IEEE Float) Vocal Isolation
    // ------------------------------------------------------------------------

    public static func decodeWavMultiFormatV18(_ data: Data) -> Result<WavDecodedAudioV18, Error> {
        let b = [UInt8](data)
        guard b.count >= 44,
              String(bytes: b[0..<4], encoding: .ascii) == "RIFF",
              String(bytes: b[8..<12], encoding: .ascii) == "WAVE" else {
            return .failure(NSError(domain: "PinShotAudio", code: 501, userInfo: [NSLocalizedDescriptionKey: "无效的 WAV 音频文件头"]))
        }
        var formatTag: UInt16 = 0
        var channels: Int = 0
        var sampleRate: Int = 44_100
        var bitsPerSample: Int = 16
        var isFloat: Bool = false
        var pcmChunk: [UInt8] = []

        var pos = 12
        while pos + 8 <= b.count {
            let cid = String(bytes: b[pos..<(pos + 4)], encoding: .ascii) ?? ""
            let csz = Int(readLE32(b, pos + 4))
            pos += 8
            guard csz >= 0, pos + csz <= b.count else { break }
            if cid == "fmt " && csz >= 16 {
                formatTag = readLE16(b, pos)
                channels = Int(readLE16(b, pos + 2))
                sampleRate = Int(readLE32(b, pos + 4))
                bitsPerSample = Int(readLE16(b, pos + 14))
                if formatTag == 3 {
                    isFloat = true
                } else if formatTag == 0xFFFE && csz >= 40 {
                    let subTag = readLE16(b, pos + 24)
                    isFloat = (subTag == 3)
                    let validBits = Int(readLE16(b, pos + 18))
                    if validBits > 0 && validBits <= bitsPerSample {
                        // Preserve container bit depth for stride, record valid format
                    }
                    formatTag = subTag
                }
            } else if cid == "data" {
                pcmChunk = Array(b[pos..<(pos + csz)])
            }
            pos += csz + (csz & 1)
        }

        guard (formatTag == 1 || formatTag == 3), channels >= 1, sampleRate >= 8000, !pcmChunk.isEmpty else {
            return .failure(NSError(domain: "PinShotAudio", code: 502, userInfo: [NSLocalizedDescriptionKey: "不支持的 WAV 编码格式（format=\(formatTag), bits=\(bitsPerSample)）"]))
        }
        let bytesPerSample = max(1, bitsPerSample / 8)
        guard [8, 16, 24, 32].contains(bitsPerSample) else {
            return .failure(NSError(domain: "PinShotAudio", code: 503, userInfo: [NSLocalizedDescriptionKey: "仅支持 8/16/24/32 位 PCM 与 32 位浮点 WAV"]))
        }

        let frameBytes = bytesPerSample * channels
        let frameCount = pcmChunk.count / max(1, frameBytes)
        var stereo = [Int16](repeating: 0, count: frameCount * 2)

        func decodeSampleNormalized(_ offset: Int) -> Double {
            if isFloat && bitsPerSample == 32 {
                let bits = readLE32(pcmChunk, offset)
                let f = Double(Float(bitPattern: bits))
                return f.isFinite ? max(-1.0, min(1.0, f)) : 0.0
            }
            switch bitsPerSample {
            case 8:
                return (Double(pcmChunk[offset]) - 128.0) / 128.0
            case 16:
                let v = Int16(bitPattern: readLE16(pcmChunk, offset))
                return Double(v) / 32768.0
            case 24:
                let raw = Int32(pcmChunk[offset])
                    | (Int32(pcmChunk[offset + 1]) << 8)
                    | (Int32(pcmChunk[offset + 2]) << 16)
                let signed = (raw & 0x0080_0000) != 0 ? (raw | Int32(bitPattern: 0xFF00_0000)) : raw
                return Double(signed) / 8_388_608.0
            case 32:
                let v = Int32(bitPattern: readLE32(pcmChunk, offset))
                return Double(v) / 2_147_483_648.0
            default:
                return 0.0
            }
        }

        for f in 0..<frameCount {
            let base = f * frameBytes
            let lNorm = decodeSampleNormalized(base)
            let rNorm = channels >= 2 ? decodeSampleNormalized(base + bytesPerSample) : lNorm
            stereo[f * 2] = Int16(max(-32768, min(32767, Int((lNorm * 32767.0).rounded()))))
            stereo[f * 2 + 1] = Int16(max(-32768, min(32767, Int((rNorm * 32767.0).rounded()))))
        }

        return .success(WavDecodedAudioV18(
            sampleRateHz: sampleRate,
            sourceChannels: channels,
            sourceBitsPerSample: bitsPerSample,
            isFloatSource: isFloat,
            stereoPcm16: stereo
        ))
    }

    public static func encodeStereoPcm16WavV18(interleaved: [Int16], sampleRateHz: Int = 44_100) -> Data {
        let dataBytes = interleaved.count * 2
        var out: [UInt8] = []
        out.reserveCapacity(44 + dataBytes)
        out.append(contentsOf: "RIFF".utf8)
        appendLE32(&out, UInt32(36 + dataBytes))
        out.append(contentsOf: "WAVEfmt ".utf8)
        appendLE32(&out, 16)
        appendLE16(&out, 1) // PCM
        appendLE16(&out, 2) // stereo
        appendLE32(&out, UInt32(sampleRateHz))
        appendLE32(&out, UInt32(sampleRateHz * 4))
        appendLE16(&out, 4)
        appendLE16(&out, 16)
        out.append(contentsOf: "data".utf8)
        appendLE32(&out, UInt32(dataBytes))
        for s in interleaved {
            appendLE16(&out, UInt16(bitPattern: s))
        }
        return Data(out)
    }

    public static func isolateVocalsFromWavDataV18(
        _ wavData: Data,
        mode: VocalIsolationModeV17,
        strength: Double = 0.92
    ) -> Result<Data, Error> {
        switch decodeWavMultiFormatV18(wavData) {
        case .failure(let err):
            return .failure(err)
        case .success(let decoded):
            let processed = processStereoPcm16(
                interleaved: decoded.stereoPcm16,
                sampleRateHz: decoded.sampleRateHz,
                mode: mode,
                strength: strength
            )
            return .success(encodeStereoPcm16WavV18(interleaved: processed, sampleRateHz: decoded.sampleRateHz))
        }
    }

    public static func buildSyntheticWavV18(
        stereoSamples: [(Double, Double)],
        sampleRateHz: Int = 44_100,
        bitsPerSample: Int = 24,
        asFloat: Bool = false,
        extensible: Bool = false
    ) -> Data {
        let bps = asFloat ? 32 : bitsPerSample
        let bytesPerSample = bps / 8
        let payloadLen = stereoSamples.count * 2 * bytesPerSample
        let fmtSize: UInt32 = extensible ? 40 : 16
        var out: [UInt8] = []
        out.append(contentsOf: "RIFF".utf8)
        appendLE32(&out, UInt32(4 + 8 + Int(fmtSize) + 8 + payloadLen))
        out.append(contentsOf: "WAVEfmt ".utf8)
        appendLE32(&out, fmtSize)
        appendLE16(&out, extensible ? 0xFFFE : (asFloat ? 3 : 1))
        appendLE16(&out, 2)
        appendLE32(&out, UInt32(sampleRateHz))
        appendLE32(&out, UInt32(sampleRateHz * 2 * bytesPerSample))
        appendLE16(&out, UInt16(2 * bytesPerSample))
        appendLE16(&out, UInt16(bps))
        if extensible {
            appendLE16(&out, 22)
            appendLE16(&out, UInt16(bps))
            appendLE32(&out, 3) // FL | FR
            let subTag: UInt16 = asFloat ? 3 : 1
            appendLE16(&out, subTag)
            out.append(contentsOf: [0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71])
        }
        out.append(contentsOf: "data".utf8)
        appendLE32(&out, UInt32(payloadLen))
        for (l, r) in stereoSamples {
            for val in [max(-1.0, min(1.0, l)), max(-1.0, min(1.0, r))] {
                if asFloat {
                    appendLE32(&out, Float(val).bitPattern)
                } else if bps == 8 {
                    out.append(UInt8(max(0, min(255, Int((val * 127.0 + 128.0).rounded())))))
                } else if bps == 16 {
                    appendLE16(&out, UInt16(bitPattern: Int16(max(-32768, min(32767, Int((val * 32767.0).rounded()))))))
                } else if bps == 24 {
                    let s = Int32(max(-8_388_608, min(8_388_607, Int((val * 8_388_607.0).rounded()))))
                    out.append(UInt8(s & 0xFF))
                    out.append(UInt8((s >> 8) & 0xFF))
                    out.append(UInt8((s >> 16) & 0xFF))
                } else {
                    let s = Int32(max(-2_147_483_647, min(2_147_483_647, Int((val * 2_147_483_647.0).rounded()))))
                    appendLE32(&out, UInt32(bitPattern: s))
                }
            }
        }
        return Data(out)
    }

    // ------------------------------------------------------------------------
    // I. v1.18 Offline Audio Tag & Embedded LRC Lyrics (.ogg, .opus, .wav, .ape, .wv)
    // ------------------------------------------------------------------------

    private static func readWavTagsV18(_ b: [UInt8]) -> AudioMetadataTagsV17 {
        var t = AudioMetadataTagsV17(format: "WAV")
        var pos = 12
        while pos + 8 <= b.count {
            let cid = String(bytes: b[pos..<(pos + 4)], encoding: .ascii) ?? ""
            let csz = Int(readLE32(b, pos + 4))
            pos += 8
            guard csz >= 0, pos + csz <= b.count else { break }
            if cid == "LIST" && csz >= 4 && String(bytes: b[pos..<(pos + 4)], encoding: .ascii) == "INFO" {
                var ip = pos + 4
                let iEnd = pos + csz
                while ip + 8 <= iEnd {
                    let subId = String(bytes: b[ip..<(ip + 4)], encoding: .ascii) ?? ""
                    let subLen = Int(readLE32(b, ip + 4))
                    ip += 8
                    guard subLen >= 0, ip + subLen <= iEnd else { break }
                    let val = (String(bytes: b[ip..<(ip + subLen)], encoding: .utf8) ?? "")
                        .trimmingCharacters(in: CharacterSet(charactersIn: "\0 \r\n"))
                    switch subId {
                    case "INAM": if t.title.isEmpty { t.title = val }
                    case "IART": if t.artist.isEmpty { t.artist = val }
                    case "IPRD": if t.album.isEmpty { t.album = val }
                    case "ICRD": if t.year.isEmpty { t.year = val }
                    default: break
                    }
                    ip += subLen + (subLen & 1)
                }
            } else if (cid == "id3 " || cid == "ID3 ") && csz >= 10 {
                let id3 = readMp3(Array(b[pos..<(pos + csz)]))
                if !id3.title.isEmpty { t.title = id3.title }
                if !id3.artist.isEmpty { t.artist = id3.artist }
                if !id3.album.isEmpty { t.album = id3.album }
                if !id3.year.isEmpty { t.year = id3.year }
                if !id3.lyrics.isEmpty { t.lyrics = id3.lyrics }
            }
            pos += csz + (csz & 1)
        }
        return t
    }

    private static func writeWavTagsV18(_ b: [UInt8], tags: AudioMetadataTagsV17) -> [UInt8] {
        var chunks: [(String, [UInt8])] = []
        var pos = 12
        while pos + 8 <= b.count {
            let cid = String(bytes: b[pos..<(pos + 4)], encoding: .ascii) ?? ""
            let csz = Int(readLE32(b, pos + 4))
            pos += 8
            guard csz >= 0, pos + csz <= b.count else { break }
            let isInfo = (cid == "LIST" && csz >= 4 && String(bytes: b[pos..<(pos + 4)], encoding: .ascii) == "INFO")
            let isId3 = (cid == "id3 " || cid == "ID3 ")
            if !isInfo && !isId3 {
                chunks.append((cid, Array(b[pos..<(pos + csz)])))
            }
            pos += csz + (csz & 1)
        }

        // Build LIST-INFO chunk
        var infoBody: [UInt8] = [UInt8]("INFO".utf8)
        func addInfo(_ key: String, _ val: String) {
            guard !val.isEmpty else { return }
            let vb = [UInt8](val.utf8) + [0]
            infoBody.append(contentsOf: key.utf8)
            appendLE32(&infoBody, UInt32(vb.count))
            infoBody.append(contentsOf: vb)
            if (vb.count & 1) != 0 { infoBody.append(0) }
        }
        addInfo("INAM", tags.title)
        addInfo("IART", tags.artist)
        addInfo("IPRD", tags.album)
        addInfo("ICRD", tags.year)
        if infoBody.count > 4 {
            chunks.append(("LIST", infoBody))
        }

        // Build ID3v2.4 chunk (carries UTF-8 title/artist/album/year + USLT lyrics)
        let id3Chunk = writeMp3([], tags: tags)
        chunks.append(("id3 ", id3Chunk))

        var body: [UInt8] = [UInt8]("WAVE".utf8)
        for (cid, payload) in chunks {
            body.append(contentsOf: cid.utf8.prefix(4))
            appendLE32(&body, UInt32(payload.count))
            body.append(contentsOf: payload)
            if (payload.count & 1) != 0 { body.append(0) }
        }
        var out: [UInt8] = [UInt8]("RIFF".utf8)
        appendLE32(&out, UInt32(body.count))
        out.append(contentsOf: body)
        return out
    }

    private struct OggPageV18 {
        var version: UInt8
        var headerType: UInt8
        var granulePos: [UInt8]
        var serial: UInt32
        var seqNum: UInt32
        var payload: [UInt8]
    }

    private static func oggCrc32(_ data: [UInt8]) -> UInt32 {
        var crc: UInt32 = 0
        for byte in data {
            crc ^= UInt32(byte) << 24
            for _ in 0..<8 {
                if (crc & 0x8000_0000) != 0 {
                    crc = (crc << 1) ^ 0x04C1_1DB7
                } else {
                    crc <<= 1
                }
            }
        }
        return crc
    }

    private static func parseOggPages(_ b: [UInt8]) -> [OggPageV18] {
        var pages: [OggPageV18] = []
        var pos = 0
        while pos + 27 <= b.count {
            guard b[pos] == 0x4F && b[pos + 1] == 0x67 && b[pos + 2] == 0x67 && b[pos + 3] == 0x53 else { break }
            let ver = b[pos + 4]
            let hType = b[pos + 5]
            let gran = Array(b[(pos + 6)..<(pos + 14)])
            let serial = readLE32(b, pos + 14)
            let seq = readLE32(b, pos + 18)
            let segCount = Int(b[pos + 26])
            let segStart = pos + 27
            guard segStart + segCount <= b.count else { break }
            var bodyLen = 0
            for i in 0..<segCount { bodyLen += Int(b[segStart + i]) }
            let bodyStart = segStart + segCount
            guard bodyStart + bodyLen <= b.count else { break }
            let payload = Array(b[bodyStart..<(bodyStart + bodyLen)])
            pages.append(OggPageV18(version: ver, headerType: hType, granulePos: gran, serial: serial, seqNum: seq, payload: payload))
            pos = bodyStart + bodyLen
        }
        return pages
    }

    private static func serializeOggPage(_ page: OggPageV18) -> [UInt8] {
        var segs: [UInt8] = []
        var rem = page.payload.count
        while rem >= 255 {
            segs.append(255)
            rem -= 255
        }
        segs.append(UInt8(rem))
        var out: [UInt8] = [0x4F, 0x67, 0x67, 0x53, page.version, page.headerType]
        out.append(contentsOf: page.granulePos.count == 8 ? page.granulePos : [UInt8](repeating: 0, count: 8))
        appendLE32(&out, page.serial)
        appendLE32(&out, page.seqNum)
        let crcPos = out.count
        appendLE32(&out, 0)
        out.append(UInt8(segs.count))
        out.append(contentsOf: segs)
        out.append(contentsOf: page.payload)
        let crc = oggCrc32(out)
        out[crcPos] = UInt8(crc & 0xFF)
        out[crcPos + 1] = UInt8((crc >> 8) & 0xFF)
        out[crcPos + 2] = UInt8((crc >> 16) & 0xFF)
        out[crcPos + 3] = UInt8((crc >> 24) & 0xFF)
        return out
    }

    private static func parseVorbisCommentBlock(_ blk: [UInt8], into t: inout AudioMetadataTagsV17) {
        var bp = 0
        guard bp + 4 <= blk.count else { return }
        let vLen = Int(readLE32(blk, bp)); bp += 4 + max(0, vLen)
        guard bp + 4 <= blk.count else { return }
        let cnt = Int(readLE32(blk, bp)); bp += 4
        for _ in 0..<cnt {
            guard bp + 4 <= blk.count else { break }
            let cl = Int(readLE32(blk, bp)); bp += 4
            guard bp + cl <= blk.count else { break }
            let kv = String(bytes: blk[bp..<(bp + cl)], encoding: .utf8) ?? ""
            bp += cl
            if let eq = kv.firstIndex(of: "=") {
                let k = kv[..<eq].uppercased()
                let v = String(kv[kv.index(after: eq)...])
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

    private static func buildVorbisCommentPayload(_ tags: AudioMetadataTagsV17) -> [UInt8] {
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
        return vc
    }

    private static func readOggOrOpusTagsV18(_ b: [UInt8]) -> AudioMetadataTagsV17 {
        let pages = parseOggPages(b)
        var t = AudioMetadataTagsV17(format: "OGG")
        for pg in pages {
            let p = pg.payload
            if p.count >= 8 && String(bytes: p[0..<8], encoding: .ascii) == "OpusTags" {
                t.format = "OPUS"
                parseVorbisCommentBlock(Array(p.dropFirst(8)), into: &t)
                break
            }
            if p.count >= 7 && p[0] == 0x03 && String(bytes: p[1..<7], encoding: .ascii) == "vorbis" {
                t.format = "OGG"
                parseVorbisCommentBlock(Array(p.dropFirst(7)), into: &t)
                break
            }
        }
        return t
    }

    private static func writeOggOrOpusTagsV18(_ b: [UInt8], tags: AudioMetadataTagsV17) -> [UInt8] {
        var pages = parseOggPages(b)
        guard !pages.isEmpty else { return b }
        let isOpus = pages.contains {
            ($0.payload.count >= 8 && String(bytes: $0.payload[0..<8], encoding: .ascii) == "OpusHead")
                || ($0.payload.count >= 8 && String(bytes: $0.payload[0..<8], encoding: .ascii) == "OpusTags")
        }
        let commentBody = buildVorbisCommentPayload(tags)
        let newCommentPacket: [UInt8] = isOpus
            ? ([UInt8]("OpusTags".utf8) + commentBody)
            : ([0x03] + [UInt8]("vorbis".utf8) + commentBody + [0x01])

        var replaced = false
        for idx in pages.indices {
            let p = pages[idx].payload
            if isOpus && p.count >= 8 && String(bytes: p[0..<8], encoding: .ascii) == "OpusTags" {
                pages[idx].payload = newCommentPacket
                replaced = true
                break
            }
            if !isOpus && p.count >= 7 && p[0] == 0x03 && String(bytes: p[1..<7], encoding: .ascii) == "vorbis" {
                pages[idx].payload = newCommentPacket
                replaced = true
                break
            }
        }
        if !replaced {
            let serial = pages[0].serial
            let inserted = OggPageV18(version: 0, headerType: 0, granulePos: [UInt8](repeating: 0, count: 8), serial: serial, seqNum: 1, payload: newCommentPacket)
            pages.insert(inserted, at: min(1, pages.count))
            for i in pages.indices { pages[i].seqNum = UInt32(i) }
        }
        var out: [UInt8] = []
        for pg in pages {
            out.append(contentsOf: serializeOggPage(pg))
        }
        return out
    }

    public static func buildSyntheticOggOrOpusV18(isOpus: Bool) -> Data {
        let headPayload: [UInt8] = isOpus
            ? ([UInt8]("OpusHead".utf8) + [1, 2, 0, 0, 0x80, 0xBB, 0, 0, 0, 0, 0])
            : ([0x01] + [UInt8]("vorbis".utf8) + [0, 0, 0, 0, 2, 0x44, 0xAC, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xB8, 0x01])
        let emptyTags = buildVorbisCommentPayload(AudioMetadataTagsV17())
        let tagPayload: [UInt8] = isOpus
            ? ([UInt8]("OpusTags".utf8) + emptyTags)
            : ([0x03] + [UInt8]("vorbis".utf8) + emptyTags + [0x01])
        let p0 = OggPageV18(version: 0, headerType: 0x02, granulePos: [UInt8](repeating: 0, count: 8), serial: 0x12345678, seqNum: 0, payload: headPayload)
        let p1 = OggPageV18(version: 0, headerType: 0x00, granulePos: [UInt8](repeating: 0, count: 8), serial: 0x12345678, seqNum: 1, payload: tagPayload)
        return Data(serializeOggPage(p0) + serializeOggPage(p1))
    }

    private static func readApeOrWvTagsV18(_ b: [UInt8]) -> AudioMetadataTagsV17 {
        let fmt = (b.count >= 4 && String(bytes: b[0..<4], encoding: .ascii) == "wvpk") ? "WV" : "APE"
        var t = AudioMetadataTagsV17(format: fmt)
        guard b.count >= 32 else { return t }
        let footerStart = b.count - 32
        guard String(bytes: b[footerStart..<(footerStart + 8)], encoding: .ascii) == "APETAGEX" else { return t }
        let tagSize = Int(readLE32(b, footerStart + 12)) // items + 32-byte footer
        let itemCount = Int(readLE32(b, footerStart + 16))
        guard tagSize >= 32, tagSize <= b.count else { return t }
        var pos = b.count - tagSize
        let end = footerStart
        for _ in 0..<min(itemCount, 128) {
            guard pos + 8 <= end else { break }
            let valLen = Int(readLE32(b, pos))
            pos += 8
            var keyEnd = pos
            while keyEnd < end && b[keyEnd] != 0 { keyEnd += 1 }
            guard keyEnd < end else { break }
            let key = (String(bytes: b[pos..<keyEnd], encoding: .utf8) ?? "").uppercased()
            pos = keyEnd + 1
            guard valLen >= 0, pos + valLen <= end else { break }
            let val = String(bytes: b[pos..<(pos + valLen)], encoding: .utf8) ?? ""
            pos += valLen
            switch key {
            case "TITLE": t.title = val
            case "ARTIST": t.artist = val
            case "ALBUM": t.album = val
            case "YEAR", "DATE": t.year = val
            case "LYRICS", "UNSYNCEDLYRICS": t.lyrics = val
            default: break
            }
        }
        return t
    }

    private static func writeApeOrWvTagsV18(_ b: [UInt8], tags: AudioMetadataTagsV17) -> [UInt8] {
        var audioEnd = b.count
        if b.count >= 32 {
            let footerStart = b.count - 32
            if String(bytes: b[footerStart..<(footerStart + 8)], encoding: .ascii) == "APETAGEX" {
                let tagSize = Int(readLE32(b, footerStart + 12))
                let flags = readLE32(b, footerStart + 20)
                let hasHeader = (flags & 0x8000_0000) != 0
                let totalSpan = tagSize + (hasHeader ? 32 : 0)
                if totalSpan <= b.count {
                    audioEnd = b.count - totalSpan
                }
            }
        }
        var pairs: [(String, String)] = []
        if !tags.title.isEmpty { pairs.append(("Title", tags.title)) }
        if !tags.artist.isEmpty { pairs.append(("Artist", tags.artist)) }
        if !tags.album.isEmpty { pairs.append(("Album", tags.album)) }
        if !tags.year.isEmpty { pairs.append(("Year", tags.year)) }
        if !tags.lyrics.isEmpty { pairs.append(("Lyrics", tags.lyrics)) }

        var itemsData: [UInt8] = []
        for (k, v) in pairs {
            let vb = [UInt8](v.utf8)
            appendLE32(&itemsData, UInt32(vb.count))
            appendLE32(&itemsData, 0) // UTF-8 text item
            itemsData.append(contentsOf: k.utf8)
            itemsData.append(0)
            itemsData.append(contentsOf: vb)
        }
        let tagSize = UInt32(itemsData.count + 32)
        func apeFrame(isHeader: Bool) -> [UInt8] {
            var f: [UInt8] = [UInt8]("APETAGEX".utf8)
            appendLE32(&f, 2000)
            appendLE32(&f, tagSize)
            appendLE32(&f, UInt32(pairs.count))
            let flags: UInt32 = isHeader ? 0xA000_0000 : 0x8000_0000
            appendLE32(&f, flags)
            f.append(contentsOf: [UInt8](repeating: 0, count: 8))
            return f
        }
        var out = Array(b[0..<audioEnd])
        out.append(contentsOf: apeFrame(isHeader: true))
        out.append(contentsOf: itemsData)
        out.append(contentsOf: apeFrame(isHeader: false))
        return out
    }
}

// ============================================================================
// 3. v1.18 Cloud Vault Folder Collection Share & Multi-Format WAV Models
// ============================================================================

public struct VaultCollectionShareSpecV18: Codable, Equatable, Sendable {
    public var folderPath: String
    public var itemIds: [String]
    public var title: String
    public var password: String
    public var expiresInHours: Int

    public init(
        folderPath: String = "/",
        itemIds: [String] = [],
        title: String = "",
        password: String = "",
        expiresInHours: Int = 72
    ) {
        self.folderPath = folderPath
        self.itemIds = itemIds
        self.title = title
        self.password = password
        self.expiresInHours = expiresInHours
    }
}

public struct VaultCollectionShareResponseV18: Identifiable, Codable, Equatable, Sendable {
    public var id: String { shareId }
    public let shareId: String
    public let shareUrl: String
    public let title: String
    public let folderPath: String
    public let hasPassword: Bool
    public let expiresAtMs: Int64
    public let itemCount: Int

    public init(
        shareId: String,
        shareUrl: String,
        title: String = "",
        folderPath: String = "/",
        hasPassword: Bool,
        expiresAtMs: Int64,
        itemCount: Int
    ) {
        self.shareId = shareId
        self.shareUrl = shareUrl
        self.title = title
        self.folderPath = folderPath
        self.hasPassword = hasPassword
        self.expiresAtMs = expiresAtMs
        self.itemCount = itemCount
    }
}

public struct VaultCollectionItemV18: Identifiable, Codable, Equatable, Sendable {
    public var id: String { itemId }
    public let itemId: String
    public let fileName: String
    public let folderPath: String
    public let sizeBytes: Int64
    public let mimeType: String

    public init(itemId: String, fileName: String, folderPath: String, sizeBytes: Int64, mimeType: String) {
        self.itemId = itemId
        self.fileName = fileName
        self.folderPath = folderPath
        self.sizeBytes = sizeBytes
        self.mimeType = mimeType
    }
}

public struct VaultCollectionDetailV18: Equatable, Sendable {
    public let shareId: String
    public let title: String
    public let folderPath: String
    public let hasPassword: Bool
    public let locked: Bool
    public let expiresAtMs: Int64
    public let items: [VaultCollectionItemV18]
}

public struct VaultCollectionUnlockResponseV18: Equatable, Sendable {
    public let unlockToken: String
    public let expiresAtMs: Int64
}

public struct WavDecodedAudioV18: Equatable, Sendable {
    public let sampleRateHz: Int
    public let sourceChannels: Int
    public let sourceBitsPerSample: Int
    public let isFloatSource: Bool
    public let stereoPcm16: [Int16]
}
