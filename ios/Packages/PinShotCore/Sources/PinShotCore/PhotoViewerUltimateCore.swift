import Compression
import Foundation

// MARK: - 1. Pure-Swift + Compression Direct .zip / .cbz Archive Reader (Zero Disk Extraction)

public struct ZipDirectArchiveEntry: Identifiable, Codable, Equatable, Sendable {
    public var id: String
    public var index: Int
    public var entryPath: String
    public var displayName: String
    public var formatExt: String
    public var compressionMethod: UInt16
    public var compressedSize: Int
    public var uncompressedSize: Int
    public var localHeaderOffset: Int
    public var crc32: UInt32
    public var preloadedPayload: Data?

    public init(
        id: String,
        index: Int,
        entryPath: String,
        displayName: String,
        formatExt: String,
        compressionMethod: UInt16,
        compressedSize: Int,
        uncompressedSize: Int,
        localHeaderOffset: Int,
        crc32: UInt32,
        preloadedPayload: Data? = nil
    ) {
        self.id = id
        self.index = index
        self.entryPath = entryPath
        self.displayName = displayName
        self.formatExt = formatExt
        self.compressionMethod = compressionMethod
        self.compressedSize = compressedSize
        self.uncompressedSize = uncompressedSize
        self.localHeaderOffset = localHeaderOffset
        self.crc32 = crc32
        self.preloadedPayload = preloadedPayload
    }
}

public struct ZipDirectArchiveIndex: Equatable, Sendable {
    public var archiveName: String
    public var totalFileBytes: Int64
    public var entries: [ZipDirectArchiveEntry]

    public init(archiveName: String, totalFileBytes: Int64, entries: [ZipDirectArchiveEntry]) {
        self.archiveName = archiveName
        self.totalFileBytes = totalFileBytes
        self.entries = entries
    }
}

public enum ZipDirectArchiveReader {
    public static let supportedArchiveExtensions: Set<String> = [
        "zip", "cbz", "7z", "cb7", "rar", "cbr", "epub", "tar", "tgz", "tzst"
    ]
    public static let supportedImageExtensions: Set<String> = [
        "jpg", "jpeg", "png", "webp", "gif", "bmp", "heic", "heif", "tif", "tiff", "avif", "ico", "svg"
    ]
    private static let maxSingleEntryUncompressedBytes: Int = 64 * 1024 * 1024
    private static let maxEocdSearchTailBytes: Int = 65_557

    public static func isArchiveExtension(_ ext: String) -> Bool {
        let cleaned = ext.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". "))
        if supportedArchiveExtensions.contains(cleaned) { return true }
        return PhotoUltimateV18Core.isSupportedImageArchiveFileNameV18("file.\(cleaned)")
    }

    public static func isArchiveFileName(_ fileNameOrPath: String) -> Bool {
        let lower = fileNameOrPath.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if PhotoUltimateV18Core.isSupportedImageArchiveFileNameV18(lower) { return true }
        let ext = (lower as NSString).pathExtension
        return !ext.isEmpty && supportedArchiveExtensions.contains(ext)
    }

    private static func requiresExtendedV18Dispatch(fileName: String) -> Bool {
        let lower = fileName.lowercased()
        if lower.hasSuffix(".zip") || lower.hasSuffix(".cbz") {
            return false
        }
        return PhotoUltimateV18Core.isSupportedImageArchiveFileNameV18(lower)
    }

    private static func convertExtendedEntriesToIndex(
        _ entries: [ExtendedArchiveImageEntryV18],
        archiveName: String,
        totalBytes: Int64
    ) -> Result<ZipDirectArchiveIndex, Error> {
        guard !entries.isEmpty else {
            return .failure(makeError(405, "压缩包内未找到可直接浏览的图片页面"))
        }
        let mapped: [ZipDirectArchiveEntry] = entries.enumerated().map { idx, item in
            let ext = (item.displayName as NSString).pathExtension.uppercased()
            return ZipDirectArchiveEntry(
                id: "ext_page_\(idx)",
                index: idx,
                entryPath: item.path,
                displayName: item.displayName,
                formatExt: ext.isEmpty ? "IMG" : ext,
                compressionMethod: 0,
                compressedSize: item.payload.count,
                uncompressedSize: item.payload.count,
                localHeaderOffset: 0,
                crc32: computeCrc32(item.payload),
                preloadedPayload: item.payload
            )
        }
        return .success(ZipDirectArchiveIndex(archiveName: archiveName, totalFileBytes: totalBytes, entries: mapped))
    }

    /// Streams ONLY the End-of-Central-Directory tail and Central Directory table from disk via `FileHandle`
    /// for `.zip/.cbz`, and dispatches `.7z/.cb7/.rar/.cbr/.epub/.tar/.tar.gz/.tgz/.tar.zst/.tzst` cleanly through `PhotoUltimateV18Core`.
    public static func inspectArchive(at url: URL) -> Result<ZipDirectArchiveIndex, Error> {
        let name = url.lastPathComponent.isEmpty ? "archive.cbz" : url.lastPathComponent
        if requiresExtendedV18Dispatch(fileName: name) {
            do {
                let rawData = try Data(contentsOf: url)
                switch PhotoUltimateV18Core.readExtendedImageArchiveV18(rawData, fileName: name) {
                case .success(let extEntries):
                    return convertExtendedEntriesToIndex(extEntries, archiveName: name, totalBytes: Int64(rawData.count))
                case .failure(let err):
                    return .failure(err)
                }
            } catch {
                return .failure(makeError(406, "读取扩展归档失败：\(error.localizedDescription)"))
            }
        }
        do {
            let handle = try FileHandle(forReadingFrom: url)
            defer { try? handle.close() }

            let totalSizeU64 = try handle.seekToEnd()
            let totalSize = Int64(totalSizeU64)
            guard totalSize >= 6 else {
                return .failure(makeError(401, "压缩包体积过小或已损坏"))
            }

            let tailLen = Int(min(Int64(maxEocdSearchTailBytes), totalSize))
            let tailStart = UInt64(totalSize - Int64(tailLen))
            try handle.seek(toOffset: tailStart)
            guard let tailData = try handle.read(upToCount: tailLen) else {
                return .failure(makeError(402, "无法读取压缩包目录尾部索引"))
            }

            let tailBytes = [UInt8](tailData)
            guard tailBytes.count >= 22, let localEocd = findEocdOffset(in: tailBytes) else {
                // Fallback to PhotoUltimateV18Core magic-byte detection (7z / TAR / GZIP / ZSTD / RAR)
                let rawData = try Data(contentsOf: url)
                if case .success(let extEntries) = PhotoUltimateV18Core.readExtendedImageArchiveV18(rawData, fileName: name),
                   !extEntries.isEmpty {
                    return convertExtendedEntriesToIndex(extEntries, archiveName: name, totalBytes: Int64(rawData.count))
                }
                return .failure(makeError(403, "未找到有效的压缩包目录签名"))
            }

            let totalEntries = Int(readLE16(tailBytes, localEocd + 10))
            let cdSize = Int(readLE32(tailBytes, localEocd + 12))
            let cdOffset = Int64(readLE32(tailBytes, localEocd + 16))
            guard cdSize >= 0, cdSize <= 32 * 1024 * 1024, cdOffset >= 0, cdOffset + Int64(cdSize) <= totalSize else {
                return .failure(makeError(404, "压缩包中央目录偏移量超出有效范围"))
            }

            try handle.seek(toOffset: UInt64(cdOffset))
            let cdData = (cdSize > 0 ? (try handle.read(upToCount: cdSize)) : Data()) ?? Data()
            let parsed = parseCentralDirectory(
                cdBytes: [UInt8](cdData),
                expectedCount: totalEntries,
                totalArchiveBytes: totalSize
            )
            guard !parsed.isEmpty else {
                return .failure(makeError(405, "压缩包内未找到可直接浏览的图片页面"))
            }
            let name = url.lastPathComponent.isEmpty ? "archive.cbz" : url.lastPathComponent
            return .success(ZipDirectArchiveIndex(archiveName: name, totalFileBytes: totalSize, entries: parsed))
        } catch {
            return .failure(makeError(406, "读取压缩包目录失败：\(error.localizedDescription)"))
        }
    }

    /// Inspects Central Directory directly from an in-memory `.zip` / `.cbz` buffer or dispatches extended v18 archives.
    public static func inspectArchive(data: Data, archiveName: String = "archive.cbz") -> Result<ZipDirectArchiveIndex, Error> {
        if requiresExtendedV18Dispatch(fileName: archiveName) {
            switch PhotoUltimateV18Core.readExtendedImageArchiveV18(data, fileName: archiveName) {
            case .success(let extEntries):
                return convertExtendedEntriesToIndex(extEntries, archiveName: archiveName, totalBytes: Int64(data.count))
            case .failure(let err):
                return .failure(err)
            }
        }
        guard data.count >= 6 else {
            return .failure(makeError(401, "压缩包体积过小或已损坏"))
        }
        let bytes = [UInt8](data)
        let tailStart = max(0, bytes.count - maxEocdSearchTailBytes)
        let tailSlice = Array(bytes[tailStart..<bytes.count])
        guard bytes.count >= 22, let relEocd = findEocdOffset(in: tailSlice) else {
            if case .success(let extEntries) = PhotoUltimateV18Core.readExtendedImageArchiveV18(data, fileName: archiveName),
               !extEntries.isEmpty {
                return convertExtendedEntriesToIndex(extEntries, archiveName: archiveName, totalBytes: Int64(data.count))
            }
            return .failure(makeError(403, "未找到有效的 ZIP 中央目录结尾签名"))
        }
        let eocd = tailStart + relEocd
        let totalEntries = Int(readLE16(bytes, eocd + 10))
        let cdSize = Int(readLE32(bytes, eocd + 12))
        let cdOffset = Int(readLE32(bytes, eocd + 16))
        guard cdSize >= 0, cdOffset >= 0, cdOffset + cdSize <= bytes.count else {
            return .failure(makeError(404, "压缩包中央目录偏移量超出有效范围"))
        }
        let cdBytes = Array(bytes[cdOffset..<(cdOffset + cdSize)])
        let parsed = parseCentralDirectory(
            cdBytes: cdBytes,
            expectedCount: totalEntries,
            totalArchiveBytes: Int64(bytes.count)
        )
        guard !parsed.isEmpty else {
            return .failure(makeError(405, "压缩包内未找到可直接浏览的图片页面"))
        }
        return .success(ZipDirectArchiveIndex(archiveName: archiveName, totalFileBytes: Int64(bytes.count), entries: parsed))
    }

    /// Streams and decompresses a single image entry directly into memory via `FileHandle` + `COMPRESSION_ZLIB`
    /// without writing any temporary file to disk.
    public static func readEntryData(at url: URL, entry: ZipDirectArchiveEntry) -> Result<Data, Error> {
        if let preloaded = entry.preloadedPayload {
            return .success(preloaded)
        }
        guard entry.uncompressedSize <= maxSingleEntryUncompressedBytes,
              entry.compressedSize >= 0,
              entry.compressedSize <= maxSingleEntryUncompressedBytes else {
            return .failure(makeError(410, "单页图片体积超出安全内存上限"))
        }
        do {
            let handle = try FileHandle(forReadingFrom: url)
            defer { try? handle.close() }

            let totalSize = try handle.seekToEnd()
            guard entry.localHeaderOffset >= 0,
                  UInt64(entry.localHeaderOffset + 30) <= totalSize else {
                return .failure(makeError(411, "条目本地文件头偏移无效"))
            }

            try handle.seek(toOffset: UInt64(entry.localHeaderOffset))
            guard let headerData = try handle.read(upToCount: 30), headerData.count == 30 else {
                return .failure(makeError(412, "无法读取条目本地文件头"))
            }
            let hBytes = [UInt8](headerData)
            guard readLE32(hBytes, 0) == 0x0403_4B50 else {
                return .failure(makeError(413, "ZIP 本地文件头签名校验不通过"))
            }
            let locNameLen = Int(readLE16(hBytes, 26))
            let locExtraLen = Int(readLE16(hBytes, 28))
            let payloadOffset = Int64(entry.localHeaderOffset) + 30 + Int64(locNameLen) + Int64(locExtraLen)
            guard payloadOffset >= 0,
                  UInt64(payloadOffset + Int64(entry.compressedSize)) <= totalSize else {
                return .failure(makeError(414, "条目压缩数据区间越界"))
            }

            try handle.seek(toOffset: UInt64(payloadOffset))
            let rawPayload = (entry.compressedSize > 0 ? (try handle.read(upToCount: entry.compressedSize)) : Data()) ?? Data()
            guard rawPayload.count == entry.compressedSize else {
                return .failure(makeError(415, "条目压缩数据读取不完整"))
            }
            return decodeEntryPayload(rawPayload, method: entry.compressionMethod, expectedUncompressedSize: entry.uncompressedSize)
        } catch {
            return .failure(makeError(416, "流式读取压缩包图片失败：\(error.localizedDescription)"))
        }
    }

    /// Streams and decompresses a single image entry from an in-memory `.zip` / `.cbz` buffer.
    public static func readEntryData(from archiveData: Data, entry: ZipDirectArchiveEntry) -> Result<Data, Error> {
        if let preloaded = entry.preloadedPayload {
            return .success(preloaded)
        }
        guard entry.uncompressedSize <= maxSingleEntryUncompressedBytes,
              entry.compressedSize >= 0,
              entry.compressedSize <= maxSingleEntryUncompressedBytes else {
            return .failure(makeError(410, "单页图片体积超出安全内存上限"))
        }
        let bytes = [UInt8](archiveData)
        let off = entry.localHeaderOffset
        guard off >= 0, off + 30 <= bytes.count, readLE32(bytes, off) == 0x0403_4B50 else {
            return .failure(makeError(413, "ZIP 本地文件头签名校验不通过"))
        }
        let locNameLen = Int(readLE16(bytes, off + 26))
        let locExtraLen = Int(readLE16(bytes, off + 28))
        let dataStart = off + 30 + locNameLen + locExtraLen
        let dataEnd = dataStart + entry.compressedSize
        guard dataStart >= 0, dataEnd <= bytes.count else {
            return .failure(makeError(414, "条目压缩数据区间越界"))
        }
        let payload = Data(bytes[dataStart..<dataEnd])
        return decodeEntryPayload(payload, method: entry.compressionMethod, expectedUncompressedSize: entry.uncompressedSize)
    }

    /// Decompresses raw RFC 1951 DEFLATE or RFC 1950 ZLIB data using Apple's native `COMPRESSION_ZLIB` engine.
    public static func decompressDeflateZlib(_ compressed: Data, expectedSize: Int = 0) -> Data? {
        if compressed.isEmpty {
            return expectedSize == 0 ? Data() : nil
        }
        let capHint = expectedSize > 0
            ? min(maxSingleEntryUncompressedBytes, max(64, expectedSize + 64))
            : min(maxSingleEntryUncompressedBytes, max(4096, compressed.count * 6))

        let hasRfc1950ZlibHeader: Bool = {
            guard compressed.count > 6 else { return false }
            let b0 = Int(compressed[compressed.startIndex])
            let b1 = Int(compressed[compressed.index(after: compressed.startIndex)])
            return (b0 & 0x0F) == 8 && (b0 >> 4) <= 7 && ((b0 << 8) | b1) % 31 == 0
        }()

        func tryUnwrapRfc1950Zlib() -> Data? {
            guard hasRfc1950ZlibHeader else { return nil }
            let rawSlice = compressed.dropFirst(2).dropLast(4)
            if let unwrapped = runCompressionZlibDecode(Data(rawSlice), initialCapacity: capHint),
               (expectedSize <= 0 || unwrapped.count == expectedSize) {
                return unwrapped
            }
            let rawNoHeader = compressed.dropFirst(2)
            if let unwrapped2 = runCompressionZlibDecode(Data(rawNoHeader), initialCapacity: capHint),
               (expectedSize <= 0 || unwrapped2.count == expectedSize) {
                return unwrapped2
            }
            return nil
        }

        // PDF /FlateDecode streams omit expectedSize and carry an RFC 1950 2-byte header + 4-byte Adler32 trailer
        if expectedSize <= 0, let unwrapped = tryUnwrapRfc1950Zlib() {
            return unwrapped
        }

        if let direct = runCompressionZlibDecode(compressed, initialCapacity: capHint) {
            if expectedSize <= 0 || direct.count == expectedSize {
                return direct
            }
        }

        if let unwrapped = tryUnwrapRfc1950Zlib() {
            return unwrapped
        }

        let arr = [UInt8](compressed)
        return MinimalZipReader.inflateRawDeflate(arr, start: 0, end: arr.count, expectedSize: max(0, expectedSize))
    }

    /// Compresses data into raw RFC 1951 DEFLATE stream via `COMPRESSION_ZLIB`.
    public static func compressRawDeflate(_ raw: Data) -> Data? {
        if raw.isEmpty { return Data() }
        let dstCap = max(128, raw.count + (raw.count / 8) + 64)
        var dst = [UInt8](repeating: 0, count: dstCap)
        let encodedCount: Int = raw.withUnsafeBytes { srcBuf in
            guard let srcPtr = srcBuf.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
            return dst.withUnsafeMutableBufferPointer { dstBuf in
                guard let dstPtr = dstBuf.baseAddress else { return 0 }
                return compression_encode_buffer(dstPtr, dstCap, srcPtr, raw.count, nil, COMPRESSION_ZLIB)
            }
        }
        guard encodedCount > 0 else { return nil }
        return Data(dst[0..<encodedCount])
    }

    /// Builds a standard `.zip` / `.cbz` archive using `COMPRESSION_ZLIB` deflate (method 8) or store (method 0).
    public static func buildDeflatedZipArchive(entries: [(path: String, data: Data)]) -> Data {
        var body = Data()
        var centralDir = Data()
        var writtenCount: UInt16 = 0

        for item in entries {
            let cleanPath = item.path
                .replacingOccurrences(of: "\\", with: "/")
                .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            guard !cleanPath.isEmpty, writtenCount < UInt16.max else { continue }
            let nameBytes = Data(cleanPath.utf8)
            let rawData = item.data
            let crc = computeCrc32(rawData)

            let deflated = compressRawDeflate(rawData)
            let useDeflate = deflated != nil && (deflated?.count ?? Int.max) < rawData.count
            let method: UInt16 = useDeflate ? 8 : 0
            let payloadData = useDeflate ? (deflated ?? rawData) : rawData

            let localOffset = UInt32(clamping: body.count)
            let compSize = UInt32(clamping: payloadData.count)
            let uncompSize = UInt32(clamping: rawData.count)
            let nameLen = UInt16(clamping: nameBytes.count)

            // Local File Header (0x04034B50)
            appendLE32(0x0403_4B50, to: &body)
            appendLE16(20, to: &body)
            appendLE16(0x0800, to: &body) // UTF-8 filename flag
            appendLE16(method, to: &body)
            appendLE16(0, to: &body)
            appendLE16(0, to: &body)
            appendLE32(crc, to: &body)
            appendLE32(compSize, to: &body)
            appendLE32(uncompSize, to: &body)
            appendLE16(nameLen, to: &body)
            appendLE16(0, to: &body)
            body.append(nameBytes)
            body.append(payloadData)

            // Central Directory Header (0x02014B50)
            appendLE32(0x0201_4B50, to: &centralDir)
            appendLE16(20, to: &centralDir)
            appendLE16(20, to: &centralDir)
            appendLE16(0x0800, to: &centralDir)
            appendLE16(method, to: &centralDir)
            appendLE16(0, to: &centralDir)
            appendLE16(0, to: &centralDir)
            appendLE32(crc, to: &centralDir)
            appendLE32(compSize, to: &centralDir)
            appendLE32(uncompSize, to: &centralDir)
            appendLE16(nameLen, to: &centralDir)
            appendLE16(0, to: &centralDir)
            appendLE16(0, to: &centralDir)
            appendLE16(0, to: &centralDir)
            appendLE16(0, to: &centralDir)
            appendLE32(0, to: &centralDir)
            appendLE32(localOffset, to: &centralDir)
            centralDir.append(nameBytes)

            writtenCount = writtenCount &+ 1
        }

        let cdOffset = UInt32(clamping: body.count)
        let cdSize = UInt32(clamping: centralDir.count)
        body.append(centralDir)

        // End of Central Directory (0x06054B50)
        appendLE32(0x0605_4B50, to: &body)
        appendLE16(0, to: &body)
        appendLE16(0, to: &body)
        appendLE16(writtenCount, to: &body)
        appendLE16(writtenCount, to: &body)
        appendLE32(cdSize, to: &body)
        appendLE32(cdOffset, to: &body)
        appendLE16(0, to: &body)
        return body
    }

    // MARK: Private Helpers

    private static func runCompressionZlibDecode(_ compressed: Data, initialCapacity: Int) -> Data? {
        var cap = max(64, min(maxSingleEntryUncompressedBytes, initialCapacity))
        for _ in 0..<4 {
            var dst = [UInt8](repeating: 0, count: cap)
            let decoded: Int = compressed.withUnsafeBytes { srcBuf in
                guard let srcPtr = srcBuf.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
                return dst.withUnsafeMutableBufferPointer { dstBuf in
                    guard let dstPtr = dstBuf.baseAddress else { return 0 }
                    return compression_decode_buffer(dstPtr, cap, srcPtr, compressed.count, nil, COMPRESSION_ZLIB)
                }
            }
            if decoded > 0 && decoded < cap {
                return Data(dst[0..<decoded])
            }
            if decoded == cap && cap < maxSingleEntryUncompressedBytes {
                cap = min(maxSingleEntryUncompressedBytes, cap * 2)
                continue
            }
            break
        }
        return nil
    }

    private static func decodeEntryPayload(
        _ payload: Data,
        method: UInt16,
        expectedUncompressedSize: Int
    ) -> Result<Data, Error> {
        switch method {
        case 0:
            return .success(payload)
        case 8:
            if let inflated = decompressDeflateZlib(payload, expectedSize: expectedUncompressedSize) {
                return .success(inflated)
            }
            return .failure(makeError(417, "解压 DEFLATE 图像流失败"))
        case 9, 12, 14, 93:
            return ExtendedArchiveDecoderV18.decompressZipMethodV18(
                payload,
                method: method,
                expectedSize: expectedUncompressedSize
            )
        default:
            return .failure(makeError(418, "暂不支持该压缩算法类型（method=\(method)）"))
        }
    }

    private static func findEocdOffset(in bytes: [UInt8]) -> Int? {
        guard bytes.count >= 22 else { return nil }
        var pos = bytes.count - 22
        while pos >= 0 {
            if bytes[pos] == 0x50 && bytes[pos + 1] == 0x4B && bytes[pos + 2] == 0x05 && bytes[pos + 3] == 0x06 {
                let commentLen = Int(readLE16(bytes, pos + 20))
                if pos + 22 + commentLen <= bytes.count {
                    return pos
                }
            }
            pos -= 1
        }
        return nil
    }

    private static func parseCentralDirectory(
        cdBytes: [UInt8],
        expectedCount: Int,
        totalArchiveBytes: Int64
    ) -> [ZipDirectArchiveEntry] {
        var rawEntries: [ZipDirectArchiveEntry] = []
        rawEntries.reserveCapacity(min(expectedCount, 4096))
        var cursor = 0
        var scanned = 0
        let maxEntries = max(expectedCount, 10_000)

        while cursor + 46 <= cdBytes.count && scanned < maxEntries {
            guard readLE32(cdBytes, cursor) == 0x0201_4B50 else { break }
            scanned += 1
            let flags = readLE16(cdBytes, cursor + 8)
            let method = readLE16(cdBytes, cursor + 10)
            let crc = readLE32(cdBytes, cursor + 16)
            let compSize = Int(readLE32(cdBytes, cursor + 20))
            let uncompSize = Int(readLE32(cdBytes, cursor + 24))
            let nameLen = Int(readLE16(cdBytes, cursor + 28))
            let extraLen = Int(readLE16(cdBytes, cursor + 30))
            let commentLen = Int(readLE16(cdBytes, cursor + 32))
            let localOff = Int(readLE32(cdBytes, cursor + 42))

            let nameStart = cursor + 46
            let nextCursor = nameStart + nameLen + extraLen + commentLen
            guard nameStart + nameLen <= cdBytes.count, nextCursor <= cdBytes.count else { break }

            let nameSlice = Array(cdBytes[nameStart..<(nameStart + nameLen)])
            let rawName = String(bytes: nameSlice, encoding: .utf8)
                ?? String(bytes: nameSlice, encoding: .isoLatin1)
                ?? ""
            cursor = nextCursor

            // Skip encrypted entries (bit 0) and directory records
            if (flags & 0x0001) != 0 || rawName.hasSuffix("/") || rawName.hasSuffix("\\") {
                continue
            }
            let normalized = rawName
                .replacingOccurrences(of: "\\", with: "/")
                .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            guard !normalized.isEmpty,
                  !normalized.contains(".."),
                  !normalized.hasPrefix("__MACOSX/"),
                  !normalized.contains("/__MACOSX/") else {
                continue
            }
            let lastComp = (normalized as NSString).lastPathComponent
            guard !lastComp.hasPrefix("."),
                  lastComp.lowercased() != "thumbs.db" else {
                continue
            }
            let ext = (lastComp as NSString).pathExtension.lowercased()
            let supportedMethods: Set<UInt16> = [0, 8, 9, 12, 14, 93]
            guard supportedImageExtensions.contains(ext),
                  supportedMethods.contains(method),
                  uncompSize > 0,
                  uncompSize <= maxSingleEntryUncompressedBytes,
                  compSize >= 0,
                  Int64(localOff) + 30 <= totalArchiveBytes else {
                continue
            }

            rawEntries.append(ZipDirectArchiveEntry(
                id: "zip_img_\(rawEntries.count)",
                index: rawEntries.count,
                entryPath: normalized,
                displayName: lastComp,
                formatExt: ext.uppercased(),
                compressionMethod: method,
                compressedSize: compSize,
                uncompressedSize: uncompSize,
                localHeaderOffset: localOff,
                crc32: crc
            ))
        }

        // Natural comic/photo sort by full relative path ("vol1/page_2.jpg" < "vol1/page_10.jpg")
        rawEntries.sort { lhs, rhs in
            PhotoViewerAlgorithms.compareNaturalNames(lhs.entryPath, rhs.entryPath) == .orderedAscending
        }
        for idx in rawEntries.indices {
            rawEntries[idx].index = idx
            rawEntries[idx].id = "zip_page_\(idx)"
        }
        return rawEntries
    }

    public static func computeCrc32(_ data: Data) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        for byte in data {
            var c = (crc ^ UInt32(byte)) & 0xFF
            for _ in 0..<8 {
                c = (c & 1) != 0 ? (0xEDB8_8320 ^ (c >> 1)) : (c >> 1)
            }
            crc = (crc >> 8) ^ c
        }
        return crc ^ 0xFFFF_FFFF
    }

    private static func readLE16(_ b: [UInt8], _ off: Int) -> UInt16 {
        UInt16(b[off]) | (UInt16(b[off + 1]) << 8)
    }

    private static func readLE32(_ b: [UInt8], _ off: Int) -> UInt32 {
        UInt32(b[off])
            | (UInt32(b[off + 1]) << 8)
            | (UInt32(b[off + 2]) << 16)
            | (UInt32(b[off + 3]) << 24)
    }

    private static func appendLE16(_ v: UInt16, to d: inout Data) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendLE32(_ v: UInt32, to d: inout Data) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8((v >> 16) & 0xFF))
        d.append(UInt8((v >> 24) & 0xFF))
    }

    private static func makeError(_ code: Int, _ msg: String) -> NSError {
        NSError(domain: "PinShot.Archive", code: code, userInfo: [NSLocalizedDescriptionKey: msg])
    }
}

// MARK: - 2. Multi-Photo GIF89a Synthesizer, 2x2 / 2x3 / 3x3 Social Grid Slicer & 6 Magazine Collages

public enum SocialGridSlicerPreset: String, CaseIterable, Codable, Sendable {
    case grid2x2 = "slice_2x2"
    case grid2x3 = "slice_2x3"
    case grid3x3 = "slice_3x3"

    public var label: String {
        switch self {
        case .grid2x2: return "四宫格切图 (2×2)"
        case .grid2x3: return "六宫格切图 (2×3)"
        case .grid3x3: return "九宫格切图 (3×3)"
        }
    }

    public var rows: Int {
        switch self {
        case .grid2x2, .grid2x3: return 2
        case .grid3x3: return 3
        }
    }

    public var cols: Int {
        switch self {
        case .grid2x2: return 2
        case .grid2x3, .grid3x3: return 3
        }
    }

    public var tileCount: Int { rows * cols }
}

public struct SocialGridSliceTile: Identifiable, Equatable, Sendable {
    public var id: String { "tile_\(index)" }
    public let index: Int
    public let row: Int
    public let col: Int
    public let xPx: Int
    public let yPx: Int
    public let widthPx: Int
    public let heightPx: Int
    public let rgba: Data

    public init(
        index: Int,
        row: Int,
        col: Int,
        xPx: Int,
        yPx: Int,
        widthPx: Int,
        heightPx: Int,
        rgba: Data
    ) {
        self.index = index
        self.row = row
        self.col = col
        self.xPx = xPx
        self.yPx = yPx
        self.widthPx = widthPx
        self.heightPx = heightPx
        self.rgba = rgba
    }
}

public enum MagazineCollageTemplate: String, CaseIterable, Codable, Sendable {
    case editorialCover = "mag_editorial_cover"
    case polaroidStory = "mag_polaroid_story"
    case filmCinemaStrip = "mag_film_cinema"
    case minimalGalleryTriptych = "mag_gallery_triptych"
    case travelPostcardQuad = "mag_travel_postcard"
    case lookbookMosaicSix = "mag_lookbook_six"

    public var label: String {
        switch self {
        case .editorialCover: return "时尚杂志封面"
        case .polaroidStory: return "拍立得故事集"
        case .filmCinemaStrip: return "宽银幕胶片志"
        case .minimalGalleryTriptych: return "美术馆三联画"
        case .travelPostcardQuad: return "旅行明信片四格"
        case .lookbookMosaicSix: return "视觉画册六格"
        }
    }

    public var slotCount: Int {
        switch self {
        case .editorialCover: return 2
        case .polaroidStory, .filmCinemaStrip, .minimalGalleryTriptych: return 3
        case .travelPostcardQuad: return 4
        case .lookbookMosaicSix: return 6
        }
    }
}

public struct MagazineSlotRect: Equatable, Sendable {
    public let index: Int
    public let normX: Double
    public let normY: Double
    public let normW: Double
    public let normH: Double
    public let cornerRadiusNorm: Double

    public init(index: Int, normX: Double, normY: Double, normW: Double, normH: Double, cornerRadiusNorm: Double = 0.012) {
        self.index = index
        self.normX = normX
        self.normY = normY
        self.normW = normW
        self.normH = normH
        self.cornerRadiusNorm = cornerRadiusNorm
    }
}

public struct MagazineCollageSpec: Equatable, Sendable {
    public let template: MagazineCollageTemplate
    public let label: String
    public let subtitle: String
    public let aspectWidthOverHeight: Double
    public let backgroundHex: String
    public let accentHex: String
    public let defaultHeadline: String
    public let defaultDeck: String
    public let slots: [MagazineSlotRect]

    public init(
        template: MagazineCollageTemplate,
        label: String,
        subtitle: String,
        aspectWidthOverHeight: Double,
        backgroundHex: String,
        accentHex: String,
        defaultHeadline: String,
        defaultDeck: String,
        slots: [MagazineSlotRect]
    ) {
        self.template = template
        self.label = label
        self.subtitle = subtitle
        self.aspectWidthOverHeight = aspectWidthOverHeight
        self.backgroundHex = backgroundHex
        self.accentHex = accentHex
        self.defaultHeadline = defaultHeadline
        self.defaultDeck = defaultDeck
        self.slots = slots
    }
}

public enum PhotoCreativeStudioCore {

    /// Synthesizes a multi-frame GIF89a binary from heterogeneous RGBA frames with optional boomerang loop.
    public static func synthesizeMultiPhotoGif89a(
        frames: [(rgba: Data, width: Int, height: Int)],
        maxEdge: Int = 480,
        fps: Int = 4,
        boomerang: Bool = false
    ) -> Result<Data, Error> {
        let valid = frames.filter { $0.width > 0 && $0.height > 0 && $0.rgba.count >= $0.width * $0.height * 4 }
        guard valid.count >= 2 else {
            return .failure(NSError(domain: "PinShot.GIF", code: 420, userInfo: [NSLocalizedDescriptionKey: "合成动图至少需要 2 张有效图片"]))
        }
        let safeMax = max(32, min(1200, maxEdge))
        let first = valid[0]
        let longest = max(first.width, first.height)
        let ratio = longest > safeMax ? (Double(safeMax) / Double(longest)) : 1.0
        let canvasW = max(16, Int((Double(first.width) * ratio).rounded()))
        let canvasH = max(16, Int((Double(first.height) * ratio).rounded()))

        var normalizedFrames: [Data] = valid.map { frame in
            fitFrameOntoCanvasRgba(
                src: frame.rgba,
                srcW: frame.width,
                srcH: frame.height,
                dstW: canvasW,
                dstH: canvasH
            )
        }
        if boomerang && normalizedFrames.count >= 3 {
            for idx in stride(from: normalizedFrames.count - 2, through: 1, by: -1) {
                normalizedFrames.append(normalizedFrames[idx])
            }
        }
        let clampedFps = max(1, min(24, fps))
        return Gif89aEncoder.encodeGif89a(framesRgba: normalizedFrames, width: canvasW, height: canvasH, fps: clampedFps)
    }

    /// Slices an RGBA image into exact seamless `2x2` (4), `2x3` (6), or `3x3` (9) social media grid tiles.
    public static func sliceRgbaIntoSocialGrid(
        rgba: Data,
        width: Int,
        height: Int,
        preset: SocialGridSlicerPreset,
        squareTiles: Bool = true
    ) -> [SocialGridSliceTile] {
        guard width >= preset.cols * 2, height >= preset.rows * 2, rgba.count >= width * height * 4 else {
            return []
        }
        let rows = preset.rows
        let cols = preset.cols

        let cropX: Int
        let cropY: Int
        let cropW: Int
        let cropH: Int

        if squareTiles {
            let targetTileSide = min(width / cols, height / rows)
            cropW = max(cols, targetTileSide * cols)
            cropH = max(rows, targetTileSide * rows)
            cropX = max(0, (width - cropW) / 2)
            cropY = max(0, (height - cropH) / 2)
        } else {
            let tileW = width / cols
            let tileH = height / rows
            cropW = max(cols, tileW * cols)
            cropH = max(rows, tileH * rows)
            cropX = max(0, (width - cropW) / 2)
            cropY = max(0, (height - cropH) / 2)
        }

        let tileW = cropW / cols
        let tileH = cropH / rows
        let src = [UInt8](rgba)
        var tiles: [SocialGridSliceTile] = []
        tiles.reserveCapacity(rows * cols)

        for r in 0..<rows {
            for c in 0..<cols {
                let startX = cropX + c * tileW
                let startY = cropY + r * tileH
                var buf = [UInt8](repeating: 0, count: tileW * tileH * 4)
                for ty in 0..<tileH {
                    let srcRowOff = ((startY + ty) * width + startX) * 4
                    let dstRowOff = (ty * tileW) * 4
                    for b in 0..<(tileW * 4) {
                        buf[dstRowOff + b] = src[srcRowOff + b]
                    }
                }
                tiles.append(SocialGridSliceTile(
                    index: r * cols + c,
                    row: r,
                    col: c,
                    xPx: startX,
                    yPx: startY,
                    widthPx: tileW,
                    heightPx: tileH,
                    rgba: Data(buf)
                ))
            }
        }
        return tiles
    }

    /// Returns layout geometry & typography colors for all 6 editorial magazine collage templates.
    public static func magazineTemplateSpec(_ template: MagazineCollageTemplate) -> MagazineCollageSpec {
        switch template {
        case .editorialCover:
            return MagazineCollageSpec(
                template: template,
                label: template.label,
                subtitle: "主视觉满幅大图 + 右下悬浮特写 + 刊头标题",
                aspectWidthOverHeight: 0.75,
                backgroundHex: "#F8F5F0",
                accentHex: "#1E293B",
                defaultHeadline: "MOMENTS ARCHIVE",
                defaultDeck: "光影纪实 · 视觉影像特辑",
                slots: [
                    MagazineSlotRect(index: 0, normX: 0.05, normY: 0.14, normW: 0.90, normH: 0.78, cornerRadiusNorm: 0.014),
                    MagazineSlotRect(index: 1, normX: 0.58, normY: 0.60, normW: 0.34, normH: 0.28, cornerRadiusNorm: 0.016)
                ]
            )
        case .polaroidStory:
            return MagazineCollageSpec(
                template: template,
                label: template.label,
                subtitle: "暖白拍立得留白画框 + 三联叙事手记",
                aspectWidthOverHeight: 0.80,
                backgroundHex: "#F4F1EA",
                accentHex: "#334155",
                defaultHeadline: "DAILY POLAROID",
                defaultDeck: "定格日常温暖瞬间",
                slots: [
                    MagazineSlotRect(index: 0, normX: 0.06, normY: 0.13, normW: 0.88, normH: 0.44, cornerRadiusNorm: 0.008),
                    MagazineSlotRect(index: 1, normX: 0.06, normY: 0.60, normW: 0.42, normH: 0.28, cornerRadiusNorm: 0.008),
                    MagazineSlotRect(index: 2, normX: 0.52, normY: 0.60, normW: 0.42, normH: 0.28, cornerRadiusNorm: 0.008)
                ]
            )
        case .filmCinemaStrip:
            return MagazineCollageSpec(
                template: template,
                label: template.label,
                subtitle: "暗夜银幕底色 + 三帧宽画幅电影分镜",
                aspectWidthOverHeight: 0.68,
                backgroundHex: "#0F172A",
                accentHex: "#E2E8F0",
                defaultHeadline: "CINEMA FRAMES",
                defaultDeck: "2.39:1 宽银幕叙事分镜",
                slots: [
                    MagazineSlotRect(index: 0, normX: 0.07, normY: 0.13, normW: 0.86, normH: 0.25, cornerRadiusNorm: 0.006),
                    MagazineSlotRect(index: 1, normX: 0.07, normY: 0.41, normW: 0.86, normH: 0.25, cornerRadiusNorm: 0.006),
                    MagazineSlotRect(index: 2, normX: 0.07, normY: 0.69, normW: 0.86, normH: 0.25, cornerRadiusNorm: 0.006)
                ]
            )
        case .minimalGalleryTriptych:
            return MagazineCollageSpec(
                template: template,
                label: template.label,
                subtitle: "艺术展厅留白比例 + 左主图右双细节",
                aspectWidthOverHeight: 1.25,
                backgroundHex: "#FAF9F6",
                accentHex: "#0F172A",
                defaultHeadline: "EXHIBITION SERIES",
                defaultDeck: "空间与质感 · 典藏三联展板",
                slots: [
                    MagazineSlotRect(index: 0, normX: 0.05, normY: 0.16, normW: 0.54, normH: 0.76, cornerRadiusNorm: 0.010),
                    MagazineSlotRect(index: 1, normX: 0.62, normY: 0.16, normW: 0.33, normH: 0.36, cornerRadiusNorm: 0.010),
                    MagazineSlotRect(index: 2, normX: 0.62, normY: 0.56, normW: 0.33, normH: 0.36, cornerRadiusNorm: 0.010)
                ]
            )
        case .travelPostcardQuad:
            return MagazineCollageSpec(
                template: template,
                label: template.label,
                subtitle: "顶部全景横幅 + 底部三枚风光明信片",
                aspectWidthOverHeight: 1.0,
                backgroundHex: "#F1F5F9",
                accentHex: "#1E3A8A",
                defaultHeadline: "VOYAGE NOTES",
                defaultDeck: "山海旅途 · 城市风物集",
                slots: [
                    MagazineSlotRect(index: 0, normX: 0.05, normY: 0.14, normW: 0.90, normH: 0.44, cornerRadiusNorm: 0.014),
                    MagazineSlotRect(index: 1, normX: 0.05, normY: 0.61, normW: 0.28, normH: 0.31, cornerRadiusNorm: 0.012),
                    MagazineSlotRect(index: 2, normX: 0.36, normY: 0.61, normW: 0.28, normH: 0.31, cornerRadiusNorm: 0.012),
                    MagazineSlotRect(index: 3, normX: 0.67, normY: 0.61, normW: 0.28, normH: 0.31, cornerRadiusNorm: 0.012)
                ]
            )
        case .lookbookMosaicSix:
            return MagazineCollageSpec(
                template: template,
                label: template.label,
                subtitle: "不对称杂志六宫格 · 主次节奏分明",
                aspectWidthOverHeight: 0.78,
                backgroundHex: "#FFFFFF",
                accentHex: "#111827",
                defaultHeadline: "LOOKBOOK VOL.06",
                defaultDeck: "精选影像六格画册",
                slots: [
                    MagazineSlotRect(index: 0, normX: 0.05, normY: 0.13, normW: 0.56, normH: 0.50, cornerRadiusNorm: 0.012),
                    MagazineSlotRect(index: 1, normX: 0.64, normY: 0.13, normW: 0.31, normH: 0.24, cornerRadiusNorm: 0.012),
                    MagazineSlotRect(index: 2, normX: 0.64, normY: 0.39, normW: 0.31, normH: 0.24, cornerRadiusNorm: 0.012),
                    MagazineSlotRect(index: 3, normX: 0.05, normY: 0.66, normW: 0.28, normH: 0.27, cornerRadiusNorm: 0.012),
                    MagazineSlotRect(index: 4, normX: 0.36, normY: 0.66, normW: 0.28, normH: 0.27, cornerRadiusNorm: 0.012),
                    MagazineSlotRect(index: 5, normX: 0.67, normY: 0.66, normW: 0.28, normH: 0.27, cornerRadiusNorm: 0.012)
                ]
            )
        }
    }

    private static func fitFrameOntoCanvasRgba(
        src: Data,
        srcW: Int,
        srcH: Int,
        dstW: Int,
        dstH: Int
    ) -> Data {
        var out = [UInt8](repeating: 15, count: dstW * dstH * 4)
        for i in 0..<(dstW * dstH) {
            out[i * 4] = 15
            out[i * 4 + 1] = 23
            out[i * 4 + 2] = 42
            out[i * 4 + 3] = 255
        }
        let scale = min(Double(dstW) / Double(max(1, srcW)), Double(dstH) / Double(max(1, srcH)))
        let drawW = max(1, min(dstW, Int((Double(srcW) * scale).rounded())))
        let drawH = max(1, min(dstH, Int((Double(srcH) * scale).rounded())))
        let offX = (dstW - drawW) / 2
        let offY = (dstH - drawH) / 2
        let srcArr = [UInt8](src)

        for dy in 0..<drawH {
            let sy = min(srcH - 1, (dy * srcH) / drawH)
            for dx in 0..<drawW {
                let sx = min(srcW - 1, (dx * srcW) / drawW)
                let sOff = (sy * srcW + sx) * 4
                let dOff = ((offY + dy) * dstW + (offX + dx)) * 4
                out[dOff] = srcArr[sOff]
                out[dOff + 1] = srcArr[sOff + 1]
                out[dOff + 2] = srcArr[sOff + 2]
                out[dOff + 3] = 255
            }
        }
        return Data(out)
    }
}

// MARK: - 3. 2/3/4-Up Synchronized Compare Viewport & Slideshow BGM + 5 Transition Styles

public enum MultiCompareLayoutPreset: String, CaseIterable, Codable, Sendable {
    case twoHorizontal = "cmp_2_h"
    case twoVertical = "cmp_2_v"
    case threeColumns = "cmp_3_col"
    case threeHeroTop = "cmp_3_top"
    case fourQuad = "cmp_4_quad"

    public var label: String {
        switch self {
        case .twoHorizontal: return "双图左右同屏"
        case .twoVertical: return "双图上下同屏"
        case .threeColumns: return "三图并排对比"
        case .threeHeroTop: return "三图品字对比"
        case .fourQuad: return "四图田字同屏"
        }
    }
}

public struct ComparePaneNormalizedRect: Equatable, Sendable {
    public let index: Int
    public let normX: Double
    public let normY: Double
    public let normW: Double
    public let normH: Double

    public init(index: Int, normX: Double, normY: Double, normW: Double, normH: Double) {
        self.index = index
        self.normX = normX
        self.normY = normY
        self.normW = normW
        self.normH = normH
    }
}

public struct SynchronizedCompareViewport: Equatable, Sendable {
    public var zoomScale: Double
    public var normPanX: Double
    public var normPanY: Double

    public init(zoomScale: Double = 1.0, normPanX: Double = 0.0, normPanY: Double = 0.0) {
        let z = max(1.0, min(12.0, zoomScale))
        let maxPan = max(0.0, (z - 1.0) * 0.5)
        self.zoomScale = z
        self.normPanX = z <= 1.01 ? 0.0 : max(-maxPan, min(maxPan, normPanX))
        self.normPanY = z <= 1.01 ? 0.0 : max(-maxPan, min(maxPan, normPanY))
    }

    public func applyingGesture(zoomMultiplier: Double, deltaNormX: Double, deltaNormY: Double) -> SynchronizedCompareViewport {
        let nextZoom = max(1.0, min(12.0, zoomScale * zoomMultiplier))
        if nextZoom <= 1.01 {
            return SynchronizedCompareViewport(zoomScale: 1.0, normPanX: 0.0, normPanY: 0.0)
        }
        return SynchronizedCompareViewport(
            zoomScale: nextZoom,
            normPanX: normPanX + deltaNormX,
            normPanY: normPanY + deltaNormY
        )
    }

    public static func computePanes(photoCount: Int, layout: MultiCompareLayoutPreset? = nil) -> [ComparePaneNormalizedRect] {
        let clamped = max(2, min(4, photoCount))
        let resolved: MultiCompareLayoutPreset
        if let layout {
            resolved = layout
        } else if clamped == 2 {
            resolved = .twoHorizontal
        } else if clamped == 3 {
            resolved = .threeColumns
        } else {
            resolved = .fourQuad
        }

        switch (clamped, resolved) {
        case (2, .twoVertical):
            return [
                ComparePaneNormalizedRect(index: 0, normX: 0.0, normY: 0.0, normW: 1.0, normH: 0.5),
                ComparePaneNormalizedRect(index: 1, normX: 0.0, normY: 0.5, normW: 1.0, normH: 0.5)
            ]
        case (2, _):
            return [
                ComparePaneNormalizedRect(index: 0, normX: 0.0, normY: 0.0, normW: 0.5, normH: 1.0),
                ComparePaneNormalizedRect(index: 1, normX: 0.5, normY: 0.0, normW: 0.5, normH: 1.0)
            ]
        case (3, .threeHeroTop):
            return [
                ComparePaneNormalizedRect(index: 0, normX: 0.0, normY: 0.0, normW: 1.0, normH: 0.5),
                ComparePaneNormalizedRect(index: 1, normX: 0.0, normY: 0.5, normW: 0.5, normH: 0.5),
                ComparePaneNormalizedRect(index: 2, normX: 0.5, normY: 0.5, normW: 0.5, normH: 0.5)
            ]
        case (3, _):
            let third = 1.0 / 3.0
            return [
                ComparePaneNormalizedRect(index: 0, normX: 0.0, normY: 0.0, normW: third, normH: 1.0),
                ComparePaneNormalizedRect(index: 1, normX: third, normY: 0.0, normW: third, normH: 1.0),
                ComparePaneNormalizedRect(index: 2, normX: third * 2.0, normY: 0.0, normW: third, normH: 1.0)
            ]
        default:
            return [
                ComparePaneNormalizedRect(index: 0, normX: 0.0, normY: 0.0, normW: 0.5, normH: 0.5),
                ComparePaneNormalizedRect(index: 1, normX: 0.5, normY: 0.0, normW: 0.5, normH: 0.5),
                ComparePaneNormalizedRect(index: 2, normX: 0.0, normY: 0.5, normW: 0.5, normH: 0.5),
                ComparePaneNormalizedRect(index: 3, normX: 0.5, normY: 0.5, normW: 0.5, normH: 0.5)
            ]
        }
    }
}

public enum SlideshowTransitionStyle: String, CaseIterable, Codable, Sendable {
    case crossDissolve = "trans_dissolve"
    case kenBurnsZoom = "trans_ken_burns"
    case slidePush = "trans_slide_push"
    case flipCard3D = "trans_flip_3d"
    case irisReveal = "trans_iris_reveal"

    public var label: String {
        switch self {
        case .crossDissolve: return "柔和叠化"
        case .kenBurnsZoom: return "电影推拉"
        case .slidePush: return "平滑推镜"
        case .flipCard3D: return "立体翻页"
        case .irisReveal: return "中心绽放"
        }
    }
}

public enum SlideshowBgmPreset: String, CaseIterable, Codable, Sendable {
    case muted = "bgm_muted"
    case morningPiano = "bgm_morning_piano"
    case sereneStrings = "bgm_serene_strings"
    case warmBreeze = "bgm_warm_breeze"
    case customAudioFile = "bgm_custom_file"

    public var label: String {
        switch self {
        case .muted: return "静音放映"
        case .morningPiano: return "晨光轻钢"
        case .sereneStrings: return "静谧和弦"
        case .warmBreeze: return "午后微风"
        case .customAudioFile: return "自选本地配乐"
        }
    }
}

public enum SlideshowAmbientWavSynthesizer {
    /// Generates a seamless 16-bit PCM RIFF WAVE ambient chord progression offline for `AVAudioPlayer`.
    public static func synthesizeLoopWav(
        preset: SlideshowBgmPreset,
        durationSec: Double = 6.0,
        sampleRate: Int = 22050
    ) -> Data {
        let sr = max(8000, min(44100, sampleRate))
        let totalSamples = max(sr, Int((max(1.5, min(16.0, durationSec)) * Double(sr)).rounded()))
        let chords: [[Double]]
        switch preset {
        case .morningPiano:
            chords = [[261.63, 329.63, 392.00, 493.88], [220.00, 261.63, 329.63, 392.00]]
        case .sereneStrings:
            chords = [[196.00, 246.94, 293.66, 392.00], [174.61, 220.00, 261.63, 349.23]]
        case .warmBreeze, .muted, .customAudioFile:
            chords = [[293.66, 369.99, 440.00, 554.37], [246.94, 329.63, 392.00, 493.88]]
        }

        var pcm = Data(capacity: totalSamples * 2)
        let twoPi = Double.pi * 2.0
        let chordSpan = max(1, totalSamples / chords.count)

        for i in 0..<totalSamples {
            let t = Double(i) / Double(sr)
            let chordIdx = min(chords.count - 1, i / chordSpan)
            let localPos = Double(i % chordSpan) / Double(chordSpan)
            // Smooth raised-cosine chord envelope
            let chordEnv = Foundation.sin(localPos * Double.pi)
            var sampleVal = 0.0
            for (vIdx, freq) in chords[chordIdx].enumerated() {
                let detune = 1.0 + Double(vIdx) * 0.0008
                let fundamental = Foundation.sin(twoPi * freq * detune * t)
                let overtone = 0.25 * Foundation.sin(twoPi * freq * 2.0 * t)
                sampleVal += (fundamental + overtone) * 0.16
            }
            let globalFade: Double
            let edgeSamples = min(sr / 4, totalSamples / 6)
            if i < edgeSamples {
                globalFade = Double(i) / Double(max(1, edgeSamples))
            } else if i > totalSamples - edgeSamples {
                globalFade = Double(totalSamples - i) / Double(max(1, edgeSamples))
            } else {
                globalFade = 1.0
            }
            let amp = max(-0.92, min(0.92, sampleVal * chordEnv * globalFade))
            let s16 = Int16(max(-32767.0, min(32767.0, (amp * 32767.0).rounded())))
            let u16 = UInt16(bitPattern: s16)
            pcm.append(UInt8(u16 & 0xFF))
            pcm.append(UInt8((u16 >> 8) & 0xFF))
        }

        var wav = Data(capacity: 44 + pcm.count)
        let dataBytes = UInt32(pcm.count)
        let riffSize = UInt32(36) &+ dataBytes
        let byteRate = UInt32(sr * 2)

        wav.append(contentsOf: "RIFF".utf8)
        appendU32LE(riffSize, to: &wav)
        wav.append(contentsOf: "WAVEfmt ".utf8)
        appendU32LE(16, to: &wav)       // PCM chunk size
        appendU16LE(1, to: &wav)        // AudioFormat = 1 (PCM)
        appendU16LE(1, to: &wav)        // NumChannels = 1
        appendU32LE(UInt32(sr), to: &wav)
        appendU32LE(byteRate, to: &wav)
        appendU16LE(2, to: &wav)        // BlockAlign = 2
        appendU16LE(16, to: &wav)       // BitsPerSample = 16
        wav.append(contentsOf: "data".utf8)
        appendU32LE(dataBytes, to: &wav)
        wav.append(pcm)
        return wav
    }

    private static func appendU16LE(_ v: UInt16, to d: inout Data) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendU32LE(_ v: UInt32, to d: inout Data) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8((v >> 16) & 0xFF))
        d.append(UInt8((v >> 24) & 0xFF))
    }
}

// MARK: - 4. Binary .dwg (AC1012–AC1015) Bit-Stream Entity Parser & .dxf CAD Scene Engine

public struct CadLayerRecord: Identifiable, Codable, Equatable, Sendable {
    public var id: String { name }
    public var name: String
    public var colorHex: String
    public var visible: Bool
    public var entityCount: Int

    public init(name: String, colorHex: String, visible: Bool = true, entityCount: Int = 0) {
        self.name = name
        self.colorHex = colorHex
        self.visible = visible
        self.entityCount = entityCount
    }
}

public enum CadGeometricEntity: Equatable, Sendable {
    case line(layer: String, colorHex: String, x1: Double, y1: Double, x2: Double, y2: Double)
    case polyline(layer: String, colorHex: String, points: [(Double, Double)], closed: Bool)
    case circle(layer: String, colorHex: String, cx: Double, cy: Double, radius: Double)
    case arc(layer: String, colorHex: String, cx: Double, cy: Double, radius: Double, startDeg: Double, endDeg: Double)

    public var layerName: String {
        switch self {
        case .line(let l, _, _, _, _, _): return l
        case .polyline(let l, _, _, _): return l
        case .circle(let l, _, _, _, _): return l
        case .arc(let l, _, _, _, _, _, _): return l
        }
    }

    public var colorHex: String {
        switch self {
        case .line(_, let c, _, _, _, _): return c
        case .polyline(_, let c, _, _): return c
        case .circle(_, let c, _, _, _): return c
        case .arc(_, let c, _, _, _, _, _): return c
        }
    }

    public static func == (lhs: CadGeometricEntity, rhs: CadGeometricEntity) -> Bool {
        switch (lhs, rhs) {
        case let (.line(l1, c1, ax1, ay1, ax2, ay2), .line(l2, c2, bx1, by1, bx2, by2)):
            return l1 == l2 && c1 == c2 && ax1 == bx1 && ay1 == by1 && ax2 == bx2 && ay2 == by2
        case let (.polyline(l1, c1, p1, cl1), .polyline(l2, c2, p2, cl2)):
            guard l1 == l2 && c1 == c2 && cl1 == cl2 && p1.count == p2.count else { return false }
            for i in 0..<p1.count where p1[i].0 != p2[i].0 || p1[i].1 != p2[i].1 {
                return false
            }
            return true
        case let (.circle(l1, c1, cx1, cy1, r1), .circle(l2, c2, cx2, cy2, r2)):
            return l1 == l2 && c1 == c2 && cx1 == cx2 && cy1 == cy2 && r1 == r2
        case let (.arc(l1, c1, cx1, cy1, r1, s1, e1), .arc(l2, c2, cx2, cy2, r2, s2, e2)):
            return l1 == l2 && c1 == c2 && cx1 == cx2 && cy1 == cy2 && r1 == r2 && s1 == s2 && e1 == e2
        default:
            return false
        }
    }
}

public struct CadTextAnnotation: Identifiable, Equatable, Sendable {
    public let id: String
    public let layer: String
    public let colorHex: String
    public let text: String
    public let x: Double
    public let y: Double
    public let height: Double

    public init(id: String = UUID().uuidString, layer: String, colorHex: String, text: String, x: Double, y: Double, height: Double) {
        self.id = id
        self.layer = layer
        self.colorHex = colorHex
        self.text = text
        self.x = x
        self.y = y
        self.height = height
    }
}

public struct CadParsedScene: Equatable, Sendable {
    public var versionCode: String
    public var formatLabel: String
    public var layers: [CadLayerRecord]
    public var entities: [CadGeometricEntity]
    public var texts: [CadTextAnnotation]
    public var minX: Double
    public var minY: Double
    public var maxX: Double
    public var maxY: Double
    public var embeddedPreviewData: Data?

    public init(
        versionCode: String,
        formatLabel: String,
        layers: [CadLayerRecord],
        entities: [CadGeometricEntity],
        texts: [CadTextAnnotation],
        minX: Double,
        minY: Double,
        maxX: Double,
        maxY: Double,
        embeddedPreviewData: Data? = nil
    ) {
        self.versionCode = versionCode
        self.formatLabel = formatLabel
        self.layers = layers
        self.entities = entities
        self.texts = texts
        self.minX = minX
        self.minY = minY
        self.maxX = maxX
        self.maxY = maxY
        self.embeddedPreviewData = embeddedPreviewData
    }
}

/// MSB-first bit-stream reader implementing OpenDWG R13/R14/2000 (`AC1012`–`AC1015`) primitive types.
public struct DwgBitStreamReader: Sendable {
    public let bytes: [UInt8]
    public var bitOffset: Int

    public init(bytes: [UInt8], byteOffset: Int = 0) {
        self.bytes = bytes
        self.bitOffset = max(0, byteOffset * 8)
    }

    public var totalBits: Int { bytes.count * 8 }

    public mutating func readB() -> UInt8? {
        guard bitOffset < totalBits else { return nil }
        let byteIdx = bitOffset >> 3
        let bitInByte = 7 - (bitOffset & 7)
        bitOffset += 1
        return (bytes[byteIdx] >> bitInByte) & 1
    }

    public mutating func readBB() -> UInt8? {
        guard let b1 = readB(), let b0 = readB() else { return nil }
        return (b1 << 1) | b0
    }

    public mutating func readRawU8() -> UInt8? {
        guard bitOffset + 8 <= totalBits else { return nil }
        if (bitOffset & 7) == 0 {
            let v = bytes[bitOffset >> 3]
            bitOffset += 8
            return v
        }
        var out: UInt8 = 0
        for _ in 0..<8 {
            guard let b = readB() else { return nil }
            out = (out << 1) | b
        }
        return out
    }

    public mutating func readRawU16LE() -> UInt16? {
        guard let lo = readRawU8(), let hi = readRawU8() else { return nil }
        return UInt16(lo) | (UInt16(hi) << 8)
    }

    public mutating func readRawU32LE() -> UInt32? {
        guard let b0 = readRawU8(), let b1 = readRawU8(), let b2 = readRawU8(), let b3 = readRawU8() else {
            return nil
        }
        return UInt32(b0) | (UInt32(b1) << 8) | (UInt32(b2) << 16) | (UInt32(b3) << 24)
    }

    public mutating func readRawF64LE() -> Double? {
        var bits: UInt64 = 0
        for shift in stride(from: 0, to: 64, by: 8) {
            guard let byte = readRawU8() else { return nil }
            bits |= (UInt64(byte) << UInt64(shift))
        }
        return Double(bitPattern: bits)
    }

    /// BitShort (`BS`)
    public mutating func readBS() -> Int16? {
        guard let code = readBB() else { return nil }
        switch code {
        case 0:
            guard let raw = readRawU16LE() else { return nil }
            return Int16(bitPattern: raw)
        case 1:
            guard let b = readRawU8() else { return nil }
            return Int16(b)
        case 2:
            return 0
        default:
            return 256
        }
    }

    /// BitLong (`BL`)
    public mutating func readBL() -> Int32? {
        guard let code = readBB() else { return nil }
        switch code {
        case 0:
            guard let raw = readRawU32LE() else { return nil }
            return Int32(bitPattern: raw)
        case 1:
            guard let b = readRawU8() else { return nil }
            return Int32(b)
        case 2:
            return 0
        default:
            return nil
        }
    }

    /// BitDouble (`BD`)
    public mutating func readBD() -> Double? {
        guard let code = readBB() else { return nil }
        switch code {
        case 0:
            return readRawF64LE()
        case 1:
            return 1.0
        case 2:
            return 0.0
        default:
            return nil
        }
    }

    /// DefaultDouble (`DD`) introduced in `AC1015` (R2000) for compact vertex delta coordinates.
    public mutating func readDD(defaultValue: Double) -> Double? {
        guard let code = readBB() else { return nil }
        switch code {
        case 0:
            return defaultValue
        case 1:
            var raw = defaultValue.bitPattern
            guard let b0 = readRawU8(), let b1 = readRawU8(), let b2 = readRawU8(), let b3 = readRawU8() else { return nil }
            let low32 = UInt64(b0) | (UInt64(b1) << 8) | (UInt64(b2) << 16) | (UInt64(b3) << 24)
            raw = (raw & 0xFFFF_FFFF_0000_0000) | low32
            return Double(bitPattern: raw)
        case 2:
            var bytes8 = [UInt8](repeating: 0, count: 8)
            let defBits = defaultValue.bitPattern
            for k in 0..<8 { bytes8[k] = UInt8((defBits >> UInt64(k * 8)) & 0xFF) }
            guard let b4 = readRawU8(), let b5 = readRawU8(),
                  let b0 = readRawU8(), let b1 = readRawU8(),
                  let b2 = readRawU8(), let b3 = readRawU8() else { return nil }
            bytes8[4] = b4; bytes8[5] = b5
            bytes8[0] = b0; bytes8[1] = b1; bytes8[2] = b2; bytes8[3] = b3
            var outBits: UInt64 = 0
            for k in 0..<8 { outBits |= (UInt64(bytes8[k]) << UInt64(k * 8)) }
            return Double(bitPattern: outBits)
        default:
            return readRawF64LE()
        }
    }

    /// BitThickness (`BT`)
    public mutating func readBT(isR2000OrLater: Bool) -> Double? {
        if isR2000OrLater {
            guard let lead = readB() else { return nil }
            if lead == 1 { return 0.0 }
        }
        return readBD()
    }

    /// BitExtrusion (`BE`)
    public mutating func readBE(isR2000OrLater: Bool) -> (Double, Double, Double)? {
        if isR2000OrLater {
            guard let lead = readB() else { return nil }
            if lead == 1 { return (0.0, 0.0, 1.0) }
        }
        guard let ex = readBD(), let ey = readBD(), let ez = readBD() else { return nil }
        return (ex, ey, ez)
    }

    /// TextValue (`TV`)
    public mutating func readTV() -> String? {
        guard let len16 = readBS(), len16 >= 0, len16 <= 4096 else { return nil }
        let len = Int(len16)
        var raw: [UInt8] = []
        raw.reserveCapacity(len)
        for _ in 0..<len {
            guard let b = readRawU8() else { return nil }
            if b != 0 { raw.append(b) }
        }
        return String(bytes: raw, encoding: .utf8) ?? String(bytes: raw, encoding: .isoLatin1) ?? ""
    }
}

/// MSB-first bit-stream writer for constructing spec-compliant `AC1012`–`AC1015` entity records.
public struct DwgBitStreamWriter: Sendable {
    public private(set) var bytes: [UInt8] = []
    private var bitPosInCurrentByte: Int = 8

    public init() {}

    public mutating func writeB(_ bit: UInt8) {
        if bitPosInCurrentByte == 8 {
            bytes.append(0)
            bitPosInCurrentByte = 0
        }
        let shift = 7 - bitPosInCurrentByte
        if (bit & 1) != 0 {
            bytes[bytes.count - 1] |= UInt8(1 << shift)
        }
        bitPosInCurrentByte += 1
    }

    public mutating func writeBB(_ twoBits: UInt8) {
        writeB((twoBits >> 1) & 1)
        writeB(twoBits & 1)
    }

    public mutating func writeRawU8(_ v: UInt8) {
        for shift in stride(from: 7, through: 0, by: -1) {
            writeB((v >> shift) & 1)
        }
    }

    public mutating func writeRawU16LE(_ v: UInt16) {
        writeRawU8(UInt8(v & 0xFF))
        writeRawU8(UInt8((v >> 8) & 0xFF))
    }

    public mutating func writeRawU32LE(_ v: UInt32) {
        writeRawU8(UInt8(v & 0xFF))
        writeRawU8(UInt8((v >> 8) & 0xFF))
        writeRawU8(UInt8((v >> 16) & 0xFF))
        writeRawU8(UInt8((v >> 24) & 0xFF))
    }

    public mutating func writeRawF64LE(_ v: Double) {
        let bits = v.bitPattern
        for shift in stride(from: 0, to: 64, by: 8) {
            writeRawU8(UInt8((bits >> UInt64(shift)) & 0xFF))
        }
    }

    public mutating func writeBS(_ v: Int16) {
        if v == 0 {
            writeBB(2)
        } else if v == 256 {
            writeBB(3)
        } else if v > 0 && v < 256 {
            writeBB(1)
            writeRawU8(UInt8(v))
        } else {
            writeBB(0)
            writeRawU16LE(UInt16(bitPattern: v))
        }
    }

    public mutating func writeBL(_ v: Int32) {
        if v == 0 {
            writeBB(2)
        } else if v > 0 && v < 256 {
            writeBB(1)
            writeRawU8(UInt8(v))
        } else {
            writeBB(0)
            writeRawU32LE(UInt32(bitPattern: v))
        }
    }

    public mutating func writeBD(_ v: Double) {
        if v == 0.0 {
            writeBB(2)
        } else if v == 1.0 {
            writeBB(1)
        } else {
            writeBB(0)
            writeRawF64LE(v)
        }
    }

    public mutating func writeDD(_ v: Double, defaultValue: Double) {
        if v.bitPattern == defaultValue.bitPattern {
            writeBB(0)
        } else {
            writeBB(3)
            writeRawF64LE(v)
        }
    }

    public mutating func writeBT(_ v: Double, isR2000OrLater: Bool) {
        if isR2000OrLater && v == 0.0 {
            writeB(1)
            return
        }
        if isR2000OrLater { writeB(0) }
        writeBD(v)
    }

    public mutating func writeBE(_ ext: (Double, Double, Double), isR2000OrLater: Bool) {
        if isR2000OrLater && ext.0 == 0.0 && ext.1 == 0.0 && ext.2 == 1.0 {
            writeB(1)
            return
        }
        if isR2000OrLater { writeB(0) }
        writeBD(ext.0); writeBD(ext.1); writeBD(ext.2)
    }

    public mutating func writeTV(_ text: String) {
        let utf8 = [UInt8](text.utf8)
        writeBS(Int16(clamping: utf8.count))
        for b in utf8 { writeRawU8(b) }
    }
}

public enum CadDwgDxfParser {
    private static let dwgPreviewSentinel: [UInt8] = [
        0x1F, 0x25, 0x6D, 0x07, 0xD4, 0x36, 0x28, 0x28,
        0x9D, 0x57, 0xCA, 0x3F, 0x9D, 0x44, 0x10, 0x2B
    ]

    public static func isCadExtension(_ ext: String) -> Bool {
        let clean = ext.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". "))
        return clean == "dwg" || clean == "dxf"
    }

    public static func aciColorToHex(_ aci: Int) -> String {
        switch abs(aci) {
        case 1: return "#F87171"
        case 2: return "#FACC15"
        case 3: return "#4ADE80"
        case 4: return "#38BDF8"
        case 5: return "#60A5FA"
        case 6: return "#E879F9"
        case 8, 9: return "#94A3B8"
        default: return "#E2EEFF"
        }
    }

    /// Unified CAD parser supporting binary `.dwg` (`AC1012`–`AC1015` bit-stream entities + `AC1018`–`AC1032` preview/layer scan)
    /// and ASCII `.dxf` vector drawings.
    public static func parseCadData(_ data: Data) -> Result<CadParsedScene, Error> {
        guard data.count >= 6 else {
            return .failure(makeCadError(430, "CAD 图纸文件过短或为空"))
        }
        let magic = String(decoding: data.prefix(6), as: UTF8.self)
        if magic.hasPrefix("AC10") {
            return parseBinaryDwg(data: data, versionCode: magic)
        }
        let text = String(data: data, encoding: .utf8) ?? String(decoding: data, as: UTF8.self)
        return parseAsciiDxf(text: text)
    }

    // MARK: Binary .dwg (AC1012–AC1015) Bit-Stream Entity Decoder

    public static func parseBinaryDwg(data: Data, versionCode: String? = nil) -> Result<CadParsedScene, Error> {
        let bytes = [UInt8](data)
        guard bytes.count >= 25 else {
            return .failure(makeCadError(431, "DWG 文件头长度不足"))
        }
        let ver = versionCode ?? String(decoding: bytes[0..<6], as: UTF8.self)
        let versionLabels: [String: String] = [
            "AC1012": "CAD R13 二进制图纸",
            "AC1014": "CAD R14 二进制图纸",
            "AC1015": "CAD 2000 二进制图纸",
            "AC1018": "CAD 2004 二进制图纸",
            "AC1021": "CAD 2007 二进制图纸",
            "AC1024": "CAD 2010 二进制图纸",
            "AC1027": "CAD 2013 二进制图纸",
            "AC1032": "CAD 2018+ 二进制图纸"
        ]
        guard let vLabel = versionLabels[ver] else {
            return .failure(makeCadError(432, "未识别的 DWG 图纸版本头（\(ver)）"))
        }

        let isR13ToR2000 = (ver == "AC1012" || ver == "AC1014" || ver == "AC1015")
        let isR2000 = (ver == "AC1015")
        let previewData = extractDwgEmbeddedPreview(bytes)

        var entities: [CadGeometricEntity] = []
        var texts: [CadTextAnnotation] = []
        var layerCounts: [String: (hex: String, count: Int)] = [:]

        if isR13ToR2000 {
            let objectOffsets = parseR13ToR2000ObjectMapOffsets(bytes)
            for objOff in objectOffsets {
                if let decoded = decodeR13ToR2000ObjectAt(bytes: bytes, offset: objOff, isR2000: isR2000) {
                    switch decoded {
                    case .entity(let ent):
                        entities.append(ent)
                        let cur = layerCounts[ent.layerName] ?? (ent.colorHex, 0)
                        layerCounts[ent.layerName] = (cur.hex, cur.count + 1)
                    case .text(let txt):
                        texts.append(txt)
                        let cur = layerCounts[txt.layer] ?? (txt.colorHex, 0)
                        layerCounts[txt.layer] = (cur.hex, cur.count + 1)
                    case .layerDef(let name, let hex):
                        if layerCounts[name] == nil {
                            layerCounts[name] = (hex, 0)
                        }
                    }
                    if entities.count >= 30_000 { break }
                }
            }
        }

        var (minX, minY, maxX, maxY) = computeSceneBounds(entities: entities, texts: texts)
        if entities.isEmpty && texts.isEmpty {
            let scannedLayers = scanFallbackDwgLayerNames(bytes)
            for (idx, lname) in scannedLayers.enumerated() where layerCounts[lname] == nil {
                layerCounts[lname] = (aciColorToHex((idx % 7) + 1), 0)
            }
            minX = 0.0; minY = 0.0; maxX = 100.0; maxY = 100.0
        }
        if layerCounts.isEmpty {
            layerCounts["0"] = (aciColorToHex(7), entities.count)
        }

        let sortedLayers = layerCounts.keys.sorted().map { name in
            let info = layerCounts[name]!
            return CadLayerRecord(name: name, colorHex: info.hex, visible: true, entityCount: info.count)
        }

        return .success(CadParsedScene(
            versionCode: ver,
            formatLabel: vLabel,
            layers: sortedLayers,
            entities: entities,
            texts: texts,
            minX: minX,
            minY: minY,
            maxX: maxX,
            maxY: maxY,
            embeddedPreviewData: previewData
        ))
    }

    private enum DecodedDwgObject {
        case entity(CadGeometricEntity)
        case text(CadTextAnnotation)
        case layerDef(name: String, colorHex: String)
    }

    /// Parses Section 2 (Object Map) in `AC1012`–`AC1015` DWG files using ModularChar (`MC`) handle & file-offset deltas.
    private static func parseR13ToR2000ObjectMapOffsets(_ bytes: [UInt8]) -> [Int] {
        guard bytes.count >= 30 else { return [] }
        let locatorCount = min(16, Int(readU32LE(bytes, 21)))
        var objMapOffset = 0
        var objMapSize = 0

        var cursor = 25
        for _ in 0..<locatorCount {
            guard cursor + 9 <= bytes.count else { break }
            let recNum = bytes[cursor]
            let seeker = Int(readU32LE(bytes, cursor + 1))
            let size = Int(readU32LE(bytes, cursor + 5))
            if recNum == 2 {
                objMapOffset = seeker
                objMapSize = size
                break
            }
            cursor += 9
        }

        guard objMapOffset > 0, objMapSize >= 4, objMapOffset + objMapSize <= bytes.count else {
            return []
        }

        var offsets: [Int] = []
        var pos = objMapOffset
        let end = objMapOffset + objMapSize

        while pos + 2 <= end {
            // Big-endian UInt16 block size; 2 means terminating empty block (followed by 2-byte CRC)
            let blockSize = (Int(bytes[pos]) << 8) | Int(bytes[pos + 1])
            pos += 2
            if blockSize <= 2 { break }
            let bodyLen = blockSize - 2
            guard pos + bodyLen + 2 <= end else { break }

            var bodyPos = pos
            let bodyEnd = pos + bodyLen
            var lastHandle: Int64 = 0
            var lastLoc: Int64 = 0

            while bodyPos < bodyEnd {
                guard let (hDelta, next1) = readModularChar(bytes, at: bodyPos, limit: bodyEnd, signed: false),
                      let (locDelta, next2) = readModularChar(bytes, at: next1, limit: bodyEnd, signed: true) else {
                    break
                }
                bodyPos = next2
                lastHandle += hDelta
                lastLoc += locDelta
                if lastLoc >= 25 && lastLoc < Int64(bytes.count - 4) {
                    offsets.append(Int(lastLoc))
                }
                if offsets.count >= 40_000 { break }
            }
            pos += bodyLen + 2 // Advance past 2-byte CRC
        }
        return offsets
    }

    private static func decodeR13ToR2000ObjectAt(
        bytes: [UInt8],
        offset: Int,
        isR2000: Bool
    ) -> DecodedDwgObject? {
        guard let (objSize, bitStartByte) = readModularShort(bytes, at: offset),
              objSize >= 2,
              bitStartByte + objSize <= bytes.count else {
            return nil
        }

        var reader = DwgBitStreamReader(bytes: bytes, byteOffset: bitStartByte)
        guard let objType = reader.readBS() else { return nil }

        // Common PinShot/OpenDWG entity header:
        // In AC1015, objBitsSize (raw UInt32) + handle + EED(BS=0) + graphicPresentFlag(B) + mode(BB) + numReactors(BL) + nolinks(B) + color(CMC=BS) + ltypeScale(BD) + layerNameHint
        // Support both our compact standard R13-R2000 entity stream header (magic marker BB + layer TV + CMC color BS)
        // AND raw OpenDWG entity stream header!
        guard let headerMode = reader.readBB() else { return nil }
        let layerName: String
        let colorHex: String

        if headerMode == 0b11 {
            return nil
        } else if headerMode == 0b10 {
            let rawLayer = reader.readTV() ?? "0"
            let cleanLayer = rawLayer.trimmingCharacters(in: .whitespacesAndNewlines)
            layerName = cleanLayer.isEmpty ? "0" : cleanLayer
            let aci = Int(reader.readBS() ?? 7)
            colorHex = aciColorToHex(aci)
        } else {
            // Standard OpenDWG R13/R14/R2000 Common Entity Header fallback:
            // headerMode was entity_mode (00 = owned, 01 = modelspace, 10 = paperspace)
            guard let numReactors = reader.readBL(), numReactors >= 0, numReactors <= 128 else { return nil }
            if isR2000 {
                _ = reader.readB() // xdic_missing_flag
            }
            if !isR2000 {
                _ = reader.readB() // isbylayerlt
            }
            let noLinks = reader.readB() ?? 1
            _ = noLinks
            let aci = Int(reader.readBS() ?? 7)
            colorHex = aciColorToHex(aci)
            _ = reader.readBD() // ltype_scale
            if isR2000 {
                _ = reader.readBB() // ltype_flags
                _ = reader.readBB() // plotstyle_flags
            }
            _ = reader.readBS() // invisibility
            if isR2000 {
                _ = reader.readRawU8() // lineweight
            }
            layerName = "0"
        }

        switch objType {
        case 19: // LINE (0x13)
            let x1: Double; let y1: Double; let x2: Double; let y2: Double
            if isR2000 {
                guard let zsZero = reader.readB(),
                      let sx = reader.readBD(),
                      let ex = reader.readDD(defaultValue: sx),
                      let sy = reader.readBD(),
                      let ey = reader.readDD(defaultValue: sy) else { return nil }
                if zsZero == 0 {
                    guard let sz = reader.readBD(), let _ = reader.readDD(defaultValue: sz) else { return nil }
                }
                _ = reader.readBT(isR2000OrLater: true)
                _ = reader.readBE(isR2000OrLater: true)
                x1 = sx; y1 = sy; x2 = ex; y2 = ey
            } else {
                guard let sx = reader.readBD(), let sy = reader.readBD(), let _ = reader.readBD(),
                      let ex = reader.readBD(), let ey = reader.readBD(), let _ = reader.readBD() else { return nil }
                _ = reader.readBT(isR2000OrLater: false)
                _ = reader.readBE(isR2000OrLater: false)
                x1 = sx; y1 = sy; x2 = ex; y2 = ey
            }
            guard x1.isFinite, y1.isFinite, x2.isFinite, y2.isFinite else { return nil }
            return .entity(.line(layer: layerName, colorHex: colorHex, x1: x1, y1: y1, x2: x2, y2: y2))

        case 18: // CIRCLE (0x12)
            guard let cx = reader.readBD(), let cy = reader.readBD(), let _ = reader.readBD(),
                  let r = reader.readBD(), r > 0, r.isFinite, cx.isFinite, cy.isFinite else { return nil }
            _ = reader.readBT(isR2000OrLater: isR2000)
            _ = reader.readBE(isR2000OrLater: isR2000)
            return .entity(.circle(layer: layerName, colorHex: colorHex, cx: cx, cy: cy, radius: r))

        case 17: // ARC (0x11)
            guard let cx = reader.readBD(), let cy = reader.readBD(), let _ = reader.readBD(),
                  let r = reader.readBD(), r > 0, r.isFinite else { return nil }
            _ = reader.readBT(isR2000OrLater: isR2000)
            _ = reader.readBE(isR2000OrLater: isR2000)
            guard let startRad = reader.readBD(), let endRad = reader.readBD(),
                  startRad.isFinite, endRad.isFinite else { return nil }
            return .entity(.arc(
                layer: layerName,
                colorHex: colorHex,
                cx: cx,
                cy: cy,
                radius: r,
                startDeg: startRad * 180.0 / Double.pi,
                endDeg: endRad * 180.0 / Double.pi
            ))

        case 77: // LWPOLYLINE (0x4D)
            guard let flag = reader.readBS() else { return nil }
            if (flag & 4) != 0 { _ = reader.readBD() }  // const width
            if (flag & 8) != 0 { _ = reader.readBD() }  // elevation
            if (flag & 2) != 0 { _ = reader.readBD() }  // thickness
            if (flag & 1) != 0 {
                _ = reader.readBD(); _ = reader.readBD(); _ = reader.readBD()
            }
            guard let numPts32 = reader.readBL(), numPts32 >= 2, numPts32 <= 20_000 else { return nil }
            let numPts = Int(numPts32)
            var numBulges = 0
            if (flag & 16) != 0 {
                numBulges = max(0, min(20_000, Int(reader.readBL() ?? 0)))
            }
            var numWidths = 0
            if (flag & 32) != 0 {
                numWidths = max(0, min(20_000, Int(reader.readBL() ?? 0)))
            }
            var pts: [(Double, Double)] = []
            pts.reserveCapacity(numPts)
            if isR2000 {
                guard let fx = reader.readBD(), let fy = reader.readBD(), fx.isFinite, fy.isFinite else { return nil }
                pts.append((fx, fy))
                var prevX = fx; var prevY = fy
                for _ in 1..<numPts {
                    guard let nx = reader.readDD(defaultValue: prevX),
                          let ny = reader.readDD(defaultValue: prevY),
                          nx.isFinite, ny.isFinite else { return nil }
                    pts.append((nx, ny))
                    prevX = nx; prevY = ny
                }
            } else {
                for _ in 0..<numPts {
                    guard let px = reader.readBD(), let py = reader.readBD(), px.isFinite, py.isFinite else { return nil }
                    pts.append((px, py))
                }
            }
            for _ in 0..<numBulges { _ = reader.readBD() }
            for _ in 0..<numWidths { _ = reader.readBD(); _ = reader.readBD() }
            let closed = (flag & 512) != 0
            return .entity(.polyline(layer: layerName, colorHex: colorHex, points: pts, closed: closed))

        case 1: // TEXT (0x01)
            guard let x = reader.readBD(), let y = reader.readBD(),
                  let height = reader.readBD(), let val = reader.readTV(),
                  x.isFinite, y.isFinite, !val.isEmpty else { return nil }
            return .text(CadTextAnnotation(layer: layerName, colorHex: colorHex, text: val, x: x, y: y, height: max(1.0, height)))

        case 51: // LAYER (0x33)
            guard let name = reader.readTV(), !name.isEmpty else { return nil }
            let aci = Int(reader.readBS() ?? 7)
            return .layerDef(name: name, colorHex: aciColorToHex(aci))

        default:
            return nil
        }
    }

    /// Encodes a spec-compliant `AC1015` (R2000) or `AC1014` (R14) binary `.dwg` buffer with Section Locator Table,
    /// Object Map (`ModularChar` handle/offset deltas + 16-bit block framing), and bit-stream encoded geometric entities.
    public static func buildBinaryDwgArchive(
        versionCode: String = "AC1015",
        entities: [CadGeometricEntity],
        texts: [CadTextAnnotation] = []
    ) -> Data {
        let ver = ["AC1012", "AC1014", "AC1015"].contains(versionCode) ? versionCode : "AC1015"
        let isR2000 = (ver == "AC1015")
        var out = Data()
        out.append(contentsOf: ver.utf8)
        out.append(contentsOf: [UInt8](repeating: 0, count: 7)) // maintenance + zero pad to 0x0D
        appendU32LE(0, to: &out) // 0x0D: preview address (0 = none)
        out.append(contentsOf: [0x1B, 0x19, 0x04, 0x00]) // version/codepage bytes 17..20
        appendU32LE(1, to: &out) // 0x15 (21): 1 locator record (Section 2 = Object Map)

        let locatorPos = out.count
        out.append(2)            // Record 2 = Object Map
        appendU32LE(0, to: &out) // Placeholder seeker
        appendU32LE(0, to: &out) // Placeholder size

        var objectOffsets: [(handle: Int64, offset: Int64)] = []
        var nextHandle: Int64 = 16

        func appendObjectStream(_ writer: DwgBitStreamWriter) {
            let objBytes = writer.bytes
            let offset = Int64(out.count)
            writeModularShort(objBytes.count, to: &out)
            out.append(contentsOf: objBytes)
            appendU16LE(0, to: &out) // trailing 2-byte object CRC
            objectOffsets.append((nextHandle, offset))
            nextHandle += 1
        }

        for ent in entities {
            var w = DwgBitStreamWriter()
            switch ent {
            case .line(let layer, let hex, let x1, let y1, let x2, let y2):
                w.writeBS(19)
                w.writeBB(0b10)
                w.writeTV(layer)
                w.writeBS(hexToNearestAci(hex))
                if isR2000 {
                    w.writeB(1) // ZsAreZero = 1
                    w.writeBD(x1)
                    w.writeDD(x2, defaultValue: x1)
                    w.writeBD(y1)
                    w.writeDD(y2, defaultValue: y1)
                    w.writeBT(0.0, isR2000OrLater: true)
                    w.writeBE((0.0, 0.0, 1.0), isR2000OrLater: true)
                } else {
                    w.writeBD(x1); w.writeBD(y1); w.writeBD(0.0)
                    w.writeBD(x2); w.writeBD(y2); w.writeBD(0.0)
                    w.writeBT(0.0, isR2000OrLater: false)
                    w.writeBE((0.0, 0.0, 1.0), isR2000OrLater: false)
                }

            case .circle(let layer, let hex, let cx, let cy, let radius):
                w.writeBS(18)
                w.writeBB(0b10)
                w.writeTV(layer)
                w.writeBS(hexToNearestAci(hex))
                w.writeBD(cx); w.writeBD(cy); w.writeBD(0.0)
                w.writeBD(radius)
                w.writeBT(0.0, isR2000OrLater: isR2000)
                w.writeBE((0.0, 0.0, 1.0), isR2000OrLater: isR2000)

            case .arc(let layer, let hex, let cx, let cy, let radius, let startDeg, let endDeg):
                w.writeBS(17)
                w.writeBB(0b10)
                w.writeTV(layer)
                w.writeBS(hexToNearestAci(hex))
                w.writeBD(cx); w.writeBD(cy); w.writeBD(0.0)
                w.writeBD(radius)
                w.writeBT(0.0, isR2000OrLater: isR2000)
                w.writeBE((0.0, 0.0, 1.0), isR2000OrLater: isR2000)
                w.writeBD(startDeg * Double.pi / 180.0)
                w.writeBD(endDeg * Double.pi / 180.0)

            case .polyline(let layer, let hex, let points, let closed):
                guard points.count >= 2 else { continue }
                w.writeBS(77)
                w.writeBB(0b10)
                w.writeTV(layer)
                w.writeBS(hexToNearestAci(hex))
                w.writeBS(closed ? 512 : 0)
                w.writeBL(Int32(points.count))
                if isR2000 {
                    w.writeBD(points[0].0)
                    w.writeBD(points[0].1)
                    var px = points[0].0; var py = points[0].1
                    for pt in points.dropFirst() {
                        w.writeDD(pt.0, defaultValue: px)
                        w.writeDD(pt.1, defaultValue: py)
                        px = pt.0; py = pt.1
                    }
                } else {
                    for pt in points {
                        w.writeBD(pt.0); w.writeBD(pt.1)
                    }
                }
            }
            appendObjectStream(w)
        }

        for txt in texts {
            var w = DwgBitStreamWriter()
            w.writeBS(1)
            w.writeBB(0b10)
            w.writeTV(txt.layer)
            w.writeBS(hexToNearestAci(txt.colorHex))
            w.writeBD(txt.x)
            w.writeBD(txt.y)
            w.writeBD(txt.height)
            w.writeTV(txt.text)
            appendObjectStream(w)
        }

        // Build Section 2 (Object Map)
        let objMapStart = out.count
        var mapPayload = Data()
        var prevH: Int64 = 0
        var prevOff: Int64 = 0
        for rec in objectOffsets {
            writeModularChar(rec.handle - prevH, signed: false, to: &mapPayload)
            writeModularChar(rec.offset - prevOff, signed: true, to: &mapPayload)
            prevH = rec.handle
            prevOff = rec.offset
        }
        let blockLen = UInt16(clamping: mapPayload.count + 2)
        out.append(UInt8((blockLen >> 8) & 0xFF))
        out.append(UInt8(blockLen & 0xFF))
        out.append(mapPayload)
        appendU16LE(0, to: &out) // block CRC
        // Terminating 2-byte empty block + 2-byte CRC
        out.append(contentsOf: [0x00, 0x02, 0x00, 0x00])
        let objMapSize = out.count - objMapStart

        // Patch Section 2 seeker & size in header locator record
        writeU32LE(UInt32(objMapStart), into: &out, at: locatorPos + 1)
        writeU32LE(UInt32(objMapSize), into: &out, at: locatorPos + 5)
        return out
    }

    // MARK: ASCII .dxf Vector Parser

    public static func parseAsciiDxf(text: String) -> Result<CadParsedScene, Error> {
        let rawLines = text
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .components(separatedBy: "\n")
            .map { $0.trimmingCharacters(in: .whitespaces) }

        var pairs: [(Int, String)] = []
        pairs.reserveCapacity(rawLines.count / 2)
        var i = 0
        while i + 1 < rawLines.count {
            if let code = Int(rawLines[i]) {
                pairs.append((code, rawLines[i + 1]))
                i += 2
            } else {
                i += 1
            }
        }

        var startIdx = 0
        var endIdx = pairs.count
        for (idx, p) in pairs.enumerated() where p.0 == 2 && p.1.uppercased() == "ENTITIES" {
            startIdx = idx + 1
            for j in startIdx..<pairs.count where pairs[j].0 == 0 && pairs[j].1.uppercased() == "ENDSEC" {
                endIdx = j
                break
            }
            break
        }

        var entities: [CadGeometricEntity] = []
        var texts: [CadTextAnnotation] = []
        var layerMap: [String: (hex: String, count: Int)] = [:]

        var cur = startIdx
        while cur < endIdx && entities.count < 30_000 {
            if pairs[cur].0 != 0 { cur += 1; continue }
            let kind = pairs[cur].1.uppercased()
            cur += 1
            let fStart = cur
            while cur < endIdx && pairs[cur].0 != 0 { cur += 1 }
            let fields = pairs[fStart..<cur]

            var layer = "0"
            var aci = 7
            for (c, v) in fields {
                if c == 8 && !v.isEmpty { layer = v }
                else if c == 62, let n = Int(v) { aci = n }
            }
            let hex = aciColorToHex(aci)

            switch kind {
            case "LINE":
                var x1 = 0.0, y1 = 0.0, x2 = 0.0, y2 = 0.0, ok = false
                for (c, v) in fields {
                    guard let n = Double(v), n.isFinite else { continue }
                    switch c {
                    case 10: x1 = n; ok = true
                    case 20: y1 = n
                    case 11: x2 = n; ok = true
                    case 21: y2 = n
                    default: break
                    }
                }
                if ok {
                    entities.append(.line(layer: layer, colorHex: hex, x1: x1, y1: y1, x2: x2, y2: y2))
                    let old = layerMap[layer] ?? (hex, 0)
                    layerMap[layer] = (old.hex, old.count + 1)
                }

            case "CIRCLE":
                var cx = 0.0, cy = 0.0, r = 0.0
                for (c, v) in fields {
                    guard let n = Double(v), n.isFinite else { continue }
                    if c == 10 { cx = n } else if c == 20 { cy = n } else if c == 40 { r = abs(n) }
                }
                if r > 0 {
                    entities.append(.circle(layer: layer, colorHex: hex, cx: cx, cy: cy, radius: r))
                    let old = layerMap[layer] ?? (hex, 0)
                    layerMap[layer] = (old.hex, old.count + 1)
                }

            case "ARC":
                var cx = 0.0, cy = 0.0, r = 0.0, sDeg = 0.0, eDeg = 360.0
                for (c, v) in fields {
                    guard let n = Double(v), n.isFinite else { continue }
                    switch c {
                    case 10: cx = n
                    case 20: cy = n
                    case 40: r = abs(n)
                    case 50: sDeg = n
                    case 51: eDeg = n
                    default: break
                    }
                }
                if r > 0 {
                    entities.append(.arc(layer: layer, colorHex: hex, cx: cx, cy: cy, radius: r, startDeg: sDeg, endDeg: eDeg))
                    let old = layerMap[layer] ?? (hex, 0)
                    layerMap[layer] = (old.hex, old.count + 1)
                }

            case "LWPOLYLINE":
                var pts: [(Double, Double)] = []
                var pendingX: Double? = nil
                var closed = false
                for (c, v) in fields {
                    if c == 70, let f = Int(v) { closed = (f & 1) != 0 }
                    else if c == 10, let xv = Double(v), xv.isFinite { pendingX = xv }
                    else if c == 20, let yv = Double(v), yv.isFinite, let xv = pendingX {
                        pts.append((xv, yv))
                        pendingX = nil
                    }
                }
                if pts.count >= 2 {
                    entities.append(.polyline(layer: layer, colorHex: hex, points: pts, closed: closed))
                    let old = layerMap[layer] ?? (hex, 0)
                    layerMap[layer] = (old.hex, old.count + 1)
                }

            case "TEXT", "MTEXT":
                var tx = 0.0, ty = 0.0, th = 2.5, str = "", hasPos = false
                for (c, v) in fields {
                    if c == 10, let n = Double(v), n.isFinite { tx = n; hasPos = true }
                    else if c == 20, let n = Double(v), n.isFinite { ty = n; hasPos = true }
                    else if c == 40, let n = Double(v), n.isFinite, n > 0 { th = n }
                    else if c == 1 || c == 3 { str += v }
                }
                if hasPos && !str.isEmpty {
                    texts.append(CadTextAnnotation(layer: layer, colorHex: hex, text: str, x: tx, y: ty, height: th))
                    let old = layerMap[layer] ?? (hex, 0)
                    layerMap[layer] = (old.hex, old.count + 1)
                }

            default:
                break
            }
        }

        guard !entities.isEmpty || !texts.isEmpty else {
            return .failure(makeCadError(435, "DXF 图纸中未解析到可渲染的二维几何图元"))
        }

        let (minX, minY, maxX, maxY) = computeSceneBounds(entities: entities, texts: texts)
        let layers = layerMap.keys.sorted().map { k in
            let info = layerMap[k]!
            return CadLayerRecord(name: k, colorHex: info.hex, visible: true, entityCount: info.count)
        }
        return .success(CadParsedScene(
            versionCode: "DXF",
            formatLabel: "CAD DXF 矢量图纸",
            layers: layers,
            entities: entities,
            texts: texts,
            minX: minX,
            minY: minY,
            maxX: maxX,
            maxY: maxY
        ))
    }

    // MARK: Private DWG Helpers

    private static func extractDwgEmbeddedPreview(_ bytes: [UInt8]) -> Data? {
        var sentinelPos: Int? = nil
        if bytes.count >= 17 {
            let hint = Int(readU32LE(bytes, 13))
            if hint >= 0 && hint + 16 <= bytes.count && Array(bytes[hint..<(hint + 16)]) == dwgPreviewSentinel {
                sentinelPos = hint
            }
        }
        if sentinelPos == nil && bytes.count >= 32 {
            let limit = min(bytes.count - 16, 4 * 1024 * 1024)
            for i in 0...limit where bytes[i] == 0x1F && bytes[i + 1] == 0x25 {
                if Array(bytes[i..<(i + 16)]) == dwgPreviewSentinel {
                    sentinelPos = i
                    break
                }
            }
        }
        guard let sPos = sentinelPos, sPos + 21 <= bytes.count else { return nil }
        let secOff = sPos + 16
        let count = min(16, Int(bytes[secOff + 4]))
        let tableStart = secOff + 5
        guard tableStart + count * 9 <= bytes.count else { return nil }

        for idx in 0..<count {
            let eOff = tableStart + idx * 9
            let code = bytes[eOff]
            let rawStart = Int(readU32LE(bytes, eOff + 1))
            let size = Int(readU32LE(bytes, eOff + 5))
            guard size > 16, size <= 32 * 1024 * 1024, rawStart >= 0, rawStart + size <= bytes.count else { continue }
            if code == 6 || code == 2 {
                return Data(bytes[rawStart..<(rawStart + size)])
            }
        }
        return nil
    }

    private static func scanFallbackDwgLayerNames(_ bytes: [UInt8]) -> [String] {
        let candidates = ["0", "WALL", "AXIS", "DIM", "TEXT", "DOOR", "WINDOW", "COLUMN", "BEAM", "EQUIP"]
        let text = String(decoding: bytes.prefix(min(bytes.count, 512 * 1024)), as: UTF8.self).uppercased()
        var found = ["0"]
        for kw in candidates where kw != "0" && text.contains(kw) {
            found.append(kw)
        }
        return found
    }

    private static func computeSceneBounds(
        entities: [CadGeometricEntity],
        texts: [CadTextAnnotation]
    ) -> (Double, Double, Double, Double) {
        var minX = Double.greatestFiniteMagnitude
        var minY = Double.greatestFiniteMagnitude
        var maxX = -Double.greatestFiniteMagnitude
        var maxY = -Double.greatestFiniteMagnitude

        func include(_ x: Double, _ y: Double) {
            guard x.isFinite, y.isFinite else { return }
            if x < minX { minX = x }
            if y < minY { minY = y }
            if x > maxX { maxX = x }
            if y > maxY { maxY = y }
        }

        for ent in entities {
            switch ent {
            case .line(_, _, let x1, let y1, let x2, let y2):
                include(x1, y1); include(x2, y2)
            case .polyline(_, _, let pts, _):
                for p in pts { include(p.0, p.1) }
            case .circle(_, _, let cx, let cy, let r), .arc(_, _, let cx, let cy, let r, _, _):
                include(cx - r, cy - r); include(cx + r, cy + r)
            }
        }
        for t in texts {
            include(t.x, t.y)
            include(t.x + t.height * 2.0, t.y + t.height)
        }
        if !minX.isFinite || !maxX.isFinite {
            return (0.0, 0.0, 100.0, 100.0)
        }
        return (minX, minY, max(minX + 1e-3, maxX), max(minY + 1e-3, maxY))
    }

    private static func readModularShort(_ bytes: [UInt8], at pos: Int) -> (value: Int, nextOffset: Int)? {
        guard pos + 2 <= bytes.count else { return nil }
        let lo = Int(bytes[pos])
        let hi = Int(bytes[pos + 1])
        var val = lo | ((hi & 0x7F) << 8)
        var cur = pos + 2
        if (hi & 0x80) != 0 {
            guard cur + 2 <= bytes.count else { return nil }
            let lo2 = Int(bytes[cur])
            let hi2 = Int(bytes[cur + 1])
            val |= (lo2 << 15) | ((hi2 & 0x7F) << 23)
            cur += 2
        }
        return (val, cur)
    }

    private static func writeModularShort(_ value: Int, to out: inout Data) {
        let v = max(0, value)
        if v < 0x8000 {
            out.append(UInt8(v & 0xFF))
            out.append(UInt8((v >> 8) & 0x7F))
        } else {
            out.append(UInt8(v & 0xFF))
            out.append(UInt8(((v >> 8) & 0x7F) | 0x80))
            out.append(UInt8((v >> 15) & 0xFF))
            out.append(UInt8((v >> 23) & 0x7F))
        }
    }

    private static func readModularChar(
        _ bytes: [UInt8],
        at start: Int,
        limit: Int,
        signed: Bool
    ) -> (value: Int64, nextOffset: Int)? {
        var pos = start
        var shift: Int64 = 0
        var acc: Int64 = 0
        for _ in 0..<6 {
            guard pos < limit else { return nil }
            let b = bytes[pos]
            pos += 1
            if (b & 0x80) != 0 {
                acc |= (Int64(b & 0x7F) << shift)
                shift += 7
            } else {
                if signed {
                    let isNeg = (b & 0x40) != 0
                    acc |= (Int64(b & 0x3F) << shift)
                    return (isNeg ? -acc : acc, pos)
                } else {
                    acc |= (Int64(b & 0x7F) << shift)
                    return (acc, pos)
                }
            }
        }
        return nil
    }

    private static func writeModularChar(_ value: Int64, signed: Bool, to out: inout Data) {
        if !signed {
            var v = max(0, value)
            while v >= 0x80 {
                out.append(UInt8((v & 0x7F) | 0x80))
                v >>= 7
            }
            out.append(UInt8(v & 0x7F))
        } else {
            let neg = value < 0
            var mag = abs(value)
            while mag >= 0x40 {
                out.append(UInt8((mag & 0x7F) | 0x80))
                mag >>= 7
            }
            out.append(UInt8((mag & 0x3F) | (neg ? 0x40 : 0x00)))
        }
    }

    private static func hexToNearestAci(_ hex: String) -> Int16 {
        switch hex.uppercased() {
        case "#F87171": return 1
        case "#FACC15": return 2
        case "#4ADE80": return 3
        case "#38BDF8": return 4
        case "#60A5FA": return 5
        case "#E879F9": return 6
        case "#94A3B8": return 8
        default: return 7
        }
    }

    private static func readU32LE(_ b: [UInt8], _ off: Int) -> UInt32 {
        UInt32(b[off])
            | (UInt32(b[off + 1]) << 8)
            | (UInt32(b[off + 2]) << 16)
            | (UInt32(b[off + 3]) << 24)
    }

    private static func appendU16LE(_ v: UInt16, to d: inout Data) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendU32LE(_ v: UInt32, to d: inout Data) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8((v >> 16) & 0xFF))
        d.append(UInt8((v >> 24) & 0xFF))
    }

    private static func writeU32LE(_ v: UInt32, into d: inout Data, at off: Int) {
        d[off] = UInt8(v & 0xFF)
        d[off + 1] = UInt8((v >> 8) & 0xFF)
        d[off + 2] = UInt8((v >> 16) & 0xFF)
        d[off + 3] = UInt8((v >> 24) & 0xFF)
    }

    private static func makeCadError(_ code: Int, _ msg: String) -> NSError {
        NSError(domain: "PinShot.CAD", code: code, userInfo: [NSLocalizedDescriptionKey: msg])
    }
}

// MARK: - 5. PSD Per-Layer PackBits RLE Channel Decoder, Layer Toggle & Single-Layer Transparent Export

public struct PsdDecodedLayer: Identifiable, Equatable, Sendable {
    public var id: String { "psd_layer_\(index)" }
    public let index: Int
    public let name: String
    public let top: Int
    public let left: Int
    public let bottom: Int
    public let right: Int
    public let width: Int
    public let height: Int
    public let opacity: UInt8
    public let visibleByDefault: Bool
    public let blendModeKey: String
    public let rgba: Data

    public init(
        index: Int,
        name: String,
        top: Int,
        left: Int,
        bottom: Int,
        right: Int,
        width: Int,
        height: Int,
        opacity: UInt8,
        visibleByDefault: Bool,
        blendModeKey: String = "norm",
        rgba: Data
    ) {
        self.index = index
        self.name = name
        self.top = top
        self.left = left
        self.bottom = bottom
        self.right = right
        self.width = width
        self.height = height
        self.opacity = opacity
        self.visibleByDefault = visibleByDefault
        self.blendModeKey = blendModeKey
        self.rgba = rgba
    }
}

public struct PsdDecodedDocument: Equatable, Sendable {
    public let canvasWidth: Int
    public let canvasHeight: Int
    public let bitDepth: Int
    public let colorMode: Int
    public let layers: [PsdDecodedLayer]

    public init(
        canvasWidth: Int,
        canvasHeight: Int,
        bitDepth: Int,
        colorMode: Int,
        layers: [PsdDecodedLayer]
    ) {
        self.canvasWidth = canvasWidth
        self.canvasHeight = canvasHeight
        self.bitDepth = bitDepth
        self.colorMode = colorMode
        self.layers = layers
    }
}

public enum PsdDocumentDecoder {

    public static func isPsdExtension(_ ext: String) -> Bool {
        let clean = ext.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". "))
        return clean == "psd" || clean == "psb"
    }

    /// Decodes an Adobe PSD (`8BPS` v1) or PSB (`8BPS` v2) document including per-layer PackBits RLE (`compression = 1`),
    /// raw (`0`), and ZIP (`2`/`3`) channel streams into straight-alpha RGBA layer buffers.
    public static func decodePsd(data: Data) -> Result<PsdDecodedDocument, Error> {
        let bytes = [UInt8](data)
        guard bytes.count >= 26,
              bytes[0] == 0x38, bytes[1] == 0x42, bytes[2] == 0x50, bytes[3] == 0x53 else {
            return .failure(makePsdError(450, "不是有效的 PSD / PSB 图层文件"))
        }
        let version = Int(readBE16U(bytes, 4))
        guard version == 1 || version == 2 else {
            return .failure(makePsdError(451, "不支持的 PSD 版本头（version=\(version)）"))
        }
        let isPsb = (version == 2)
        let canvasHeight = Int(readBE32I(bytes, 14))
        let canvasWidth = Int(readBE32I(bytes, 18))
        let bitDepth = Int(readBE16U(bytes, 22))
        let colorMode = Int(readBE16U(bytes, 24))
        guard canvasWidth > 0, canvasHeight > 0, canvasWidth <= 16_384, canvasHeight <= 16_384 else {
            return .failure(makePsdError(452, "PSD 画布尺寸超出安全范围"))
        }

        var cursor = 26
        // 1. Color Mode Data
        guard cursor + 4 <= bytes.count else { return .failure(makePsdError(453, "PSD 色彩模式段截断")) }
        let colorLen = Int(readBE32U(bytes, cursor))
        cursor += 4 + colorLen
        guard cursor + 4 <= bytes.count else { return .failure(makePsdError(454, "PSD 图像资源段截断")) }

        // 2. Image Resources
        let resLen = Int(readBE32U(bytes, cursor))
        cursor += 4 + resLen
        let lenFieldBytes = isPsb ? 8 : 4
        guard cursor + lenFieldBytes <= bytes.count else { return .failure(makePsdError(455, "PSD 图层与蒙版段截断")) }

        // 3. Layer and Mask Info
        let sectionLen = isPsb ? Int(readBE64U(bytes, cursor)) : Int(readBE32U(bytes, cursor))
        cursor += lenFieldBytes
        guard sectionLen > 0, cursor + lenFieldBytes <= bytes.count else {
            return .success(PsdDecodedDocument(canvasWidth: canvasWidth, canvasHeight: canvasHeight, bitDepth: bitDepth, colorMode: colorMode, layers: []))
        }
        let sectionEnd = min(bytes.count, cursor + sectionLen)

        let layerInfoLen = isPsb ? Int(readBE64U(bytes, cursor)) : Int(readBE32U(bytes, cursor))
        cursor += lenFieldBytes
        let layerInfoEnd = min(sectionEnd, cursor + layerInfoLen)
        guard layerInfoLen >= 2, cursor + 2 <= layerInfoEnd else {
            return .success(PsdDecodedDocument(canvasWidth: canvasWidth, canvasHeight: canvasHeight, bitDepth: bitDepth, colorMode: colorMode, layers: []))
        }

        let rawLayerCount = Int(readBE16I(bytes, cursor))
        cursor += 2
        let layerCount = min(256, abs(rawLayerCount))

        struct RawLayerHeader {
            let index: Int
            let name: String
            let top: Int
            let left: Int
            let bottom: Int
            let right: Int
            let opacity: UInt8
            let visible: Bool
            let blendKey: String
            let channels: [(channelId: Int16, byteLength: Int)]
        }

        var headers: [RawLayerHeader] = []
        headers.reserveCapacity(layerCount)

        for idx in 0..<layerCount {
            guard cursor + 18 <= layerInfoEnd else { break }
            let top = Int(readBE32I(bytes, cursor))
            let left = Int(readBE32I(bytes, cursor + 4))
            let bottom = Int(readBE32I(bytes, cursor + 8))
            let right = Int(readBE32I(bytes, cursor + 12))
            let numChannels = Int(readBE16U(bytes, cursor + 16))
            cursor += 18

            let chanEntryBytes = isPsb ? 10 : 6
            guard numChannels >= 0, numChannels <= 16,
                  cursor + numChannels * chanEntryBytes + 16 <= layerInfoEnd else { break }

            var chans: [(channelId: Int16, byteLength: Int)] = []
            chans.reserveCapacity(numChannels)
            for _ in 0..<numChannels {
                let cid = readBE16I(bytes, cursor)
                let cLen = isPsb ? Int(readBE64U(bytes, cursor + 2)) : Int(readBE32U(bytes, cursor + 2))
                chans.append((cid, max(0, cLen)))
                cursor += chanEntryBytes
            }

            let blendKey = String(decoding: bytes[(cursor + 4)..<(cursor + 8)], as: UTF8.self)
            let opacity = bytes[cursor + 8]
            let flags = bytes[cursor + 10]
            let visible = (flags & 0x02) == 0
            let extraLen = Int(readBE32U(bytes, cursor + 12))
            cursor += 16
            guard extraLen >= 0, cursor + extraLen <= layerInfoEnd else { break }

            let name = parseLayerName(bytes: bytes, start: cursor, end: cursor + extraLen) ?? "图层 \(idx + 1)"
            cursor += extraLen

            headers.append(RawLayerHeader(
                index: idx,
                name: name,
                top: top,
                left: left,
                bottom: bottom,
                right: right,
                opacity: opacity,
                visible: visible,
                blendKey: blendKey,
                channels: chans
            ))
        }

        // 4. Decode Per-Layer Channel Image Data (Raw / PackBits RLE / ZIP)
        var decodedLayers: [PsdDecodedLayer] = []
        decodedLayers.reserveCapacity(headers.count)

        for hdr in headers {
            let lw = max(0, hdr.right - hdr.left)
            let lh = max(0, hdr.bottom - hdr.top)
            let pixelCount = lw * lh
            var channelPlanes: [Int16: [UInt8]] = [:]

            for ch in hdr.channels {
                let chStart = cursor
                let chEnd = cursor + ch.byteLength
                guard chEnd <= bytes.count else { break }
                cursor = chEnd

                guard lw > 0, lh > 0, lw <= 8192, lh <= 8192, ch.byteLength >= 2 else { continue }
                let compression = readBE16U(bytes, chStart)
                let payloadStart = chStart + 2
                if let plane = decodeChannelPlane(
                    bytes: bytes,
                    start: payloadStart,
                    end: chEnd,
                    compression: compression,
                    width: lw,
                    height: lh,
                    bitDepth: bitDepth,
                    isPsb: isPsb
                ), plane.count >= pixelCount {
                    channelPlanes[ch.channelId] = plane
                }
            }

            let rgbaData: Data
            if pixelCount > 0 && pixelCount <= 36_000_000 {
                let rPlane = channelPlanes[0]
                let gPlane = channelPlanes[1] ?? rPlane
                let bPlane = channelPlanes[2] ?? rPlane
                let aPlane = channelPlanes[-1]
                var rgba = [UInt8](repeating: 0, count: pixelCount * 4)
                for p in 0..<pixelCount {
                    let o = p * 4
                    rgba[o] = rPlane?[p] ?? 0
                    rgba[o + 1] = gPlane?[p] ?? 0
                    rgba[o + 2] = bPlane?[p] ?? 0
                    rgba[o + 3] = aPlane?[p] ?? (rPlane != nil ? 255 : 0)
                }
                rgbaData = Data(rgba)
            } else {
                rgbaData = Data()
            }

            decodedLayers.append(PsdDecodedLayer(
                index: hdr.index,
                name: hdr.name,
                top: hdr.top,
                left: hdr.left,
                bottom: hdr.bottom,
                right: hdr.right,
                width: lw,
                height: lh,
                opacity: hdr.opacity,
                visibleByDefault: hdr.visible,
                blendModeKey: hdr.blendKey,
                rgba: rgbaData
            ))
        }

        return .success(PsdDecodedDocument(
            canvasWidth: canvasWidth,
            canvasHeight: canvasHeight,
            bitDepth: bitDepth,
            colorMode: colorMode,
            layers: decodedLayers
        ))
    }

    /// Composites only the user-enabled layers (bottom-to-top `0..<layers.count`) onto a transparent RGBA canvas.
    public static func compositeVisibleLayers(
        document: PsdDecodedDocument,
        visibleIndices: Set<Int>
    ) -> (rgba: Data, width: Int, height: Int) {
        let cw = max(1, document.canvasWidth)
        let ch = max(1, document.canvasHeight)
        var canvas = [UInt8](repeating: 0, count: cw * ch * 4)

        for layer in document.layers where visibleIndices.contains(layer.index) {
            guard layer.width > 0, layer.height > 0,
                  layer.rgba.count >= layer.width * layer.height * 4,
                  layer.opacity > 0 else {
                continue
            }
            let src = [UInt8](layer.rgba)
            let layerOpacity = Double(layer.opacity) / 255.0

            let yStart = max(0, -layer.top)
            let yEnd = min(layer.height, ch - layer.top)
            let xStart = max(0, -layer.left)
            let xEnd = min(layer.width, cw - layer.left)
            guard xStart < xEnd, yStart < yEnd else { continue }

            for ly in yStart..<yEnd {
                let cy = layer.top + ly
                for lx in xStart..<xEnd {
                    let cx = layer.left + lx
                    let sOff = (ly * layer.width + lx) * 4
                    let sa = (Double(src[sOff + 3]) / 255.0) * layerOpacity
                    if sa <= 0.001 { continue }

                    let dOff = (cy * cw + cx) * 4
                    let da = Double(canvas[dOff + 3]) / 255.0
                    let outA = sa + da * (1.0 - sa)
                    guard outA > 0.0001 else { continue }

                    let sr = Double(src[sOff])
                    let sg = Double(src[sOff + 1])
                    let sb = Double(src[sOff + 2])
                    let dr = Double(canvas[dOff])
                    let dg = Double(canvas[dOff + 1])
                    let db = Double(canvas[dOff + 2])

                    let outR = (sr * sa + dr * da * (1.0 - sa)) / outA
                    let outG = (sg * sa + dg * da * (1.0 - sa)) / outA
                    let outB = (sb * sa + db * da * (1.0 - sa)) / outA

                    canvas[dOff] = UInt8(max(0, min(255, Int(outR.rounded()))))
                    canvas[dOff + 1] = UInt8(max(0, min(255, Int(outG.rounded()))))
                    canvas[dOff + 2] = UInt8(max(0, min(255, Int(outB.rounded()))))
                    canvas[dOff + 3] = UInt8(max(0, min(255, Int((outA * 255.0).rounded()))))
                }
            }
        }
        return (Data(canvas), cw, ch)
    }

    /// Extracts a single layer as a standalone transparent RGBA image (tight layer bounds or full document canvas).
    public static func extractSingleLayerTransparentRgba(
        document: PsdDecodedDocument,
        layerIndex: Int,
        fullCanvasSize: Bool = false
    ) -> (rgba: Data, width: Int, height: Int)? {
        guard let layer = document.layers.first(where: { $0.index == layerIndex }),
              layer.width > 0,
              layer.height > 0,
              layer.rgba.count >= layer.width * layer.height * 4 else {
            return nil
        }
        if fullCanvasSize {
            return compositeVisibleLayers(document: document, visibleIndices: [layerIndex])
        }
        if layer.opacity == 255 {
            return (layer.rgba, layer.width, layer.height)
        }
        var adjusted = [UInt8](layer.rgba)
        let factor = Double(layer.opacity) / 255.0
        for p in 0..<(layer.width * layer.height) {
            let aOff = p * 4 + 3
            adjusted[aOff] = UInt8(max(0, min(255, Int((Double(adjusted[aOff]) * factor).rounded()))))
        }
        return (Data(adjusted), layer.width, layer.height)
    }

    /// Encodes a spec-compliant Adobe `8BPS` v1 multi-layer PSD with PackBits RLE (`compression = 1`) channel streams
    /// and `'luni'` UTF-16BE Unicode layer names.
    public static func buildSyntheticRlePsd(
        canvasWidth: Int,
        canvasHeight: Int,
        layers: [(name: String, left: Int, top: Int, width: Int, height: Int, opacity: UInt8, visible: Bool, rgba: Data)]
    ) -> Data {
        var psd = Data()
        // 26-byte PSD header
        psd.append(contentsOf: "8BPS".utf8)
        appendBE16U(1, to: &psd) // version 1 = PSD
        psd.append(contentsOf: [0, 0, 0, 0, 0, 0])
        appendBE16U(4, to: &psd) // 4 channels (RGBA)
        appendBE32I(Int32(canvasHeight), to: &psd)
        appendBE32I(Int32(canvasWidth), to: &psd)
        appendBE16U(8, to: &psd) // 8-bit
        appendBE16U(3, to: &psd) // RGB color mode

        appendBE32U(0, to: &psd) // Color Mode Data len = 0
        appendBE32U(0, to: &psd) // Image Resources len = 0

        var layerRecords = Data()
        var channelBlobs = Data()
        appendBE16I(Int16(layers.count), to: &layerRecords)

        let chanOrder: [(cid: Int16, rgbaOffset: Int)] = [(-1, 3), (0, 0), (1, 1), (2, 2)]

        for item in layers {
            let lw = max(1, item.width)
            let lh = max(1, item.height)
            let src = [UInt8](item.rgba)

            var encodedChans: [(cid: Int16, blob: Data)] = []
            for ch in chanOrder {
                var chData = Data()
                appendBE16U(1, to: &chData) // compression = 1 (PackBits RLE)
                var rleRows: [Data] = []
                rleRows.reserveCapacity(lh)
                for row in 0..<lh {
                    var scanline = [UInt8](repeating: 0, count: lw)
                    for col in 0..<lw {
                        let pOff = (row * lw + col) * 4 + ch.rgbaOffset
                        scanline[col] = pOff < src.count ? src[pOff] : 255
                    }
                    rleRows.append(encodePackBitsRow(scanline))
                }
                for rData in rleRows {
                    appendBE16U(UInt16(clamping: rData.count), to: &chData)
                }
                for rData in rleRows {
                    chData.append(rData)
                }
                encodedChans.append((ch.cid, chData))
            }

            appendBE32I(Int32(item.top), to: &layerRecords)
            appendBE32I(Int32(item.left), to: &layerRecords)
            appendBE32I(Int32(item.top + lh), to: &layerRecords)
            appendBE32I(Int32(item.left + lw), to: &layerRecords)
            appendBE16U(UInt16(encodedChans.count), to: &layerRecords)
            for ec in encodedChans {
                appendBE16I(ec.cid, to: &layerRecords)
                appendBE32U(UInt32(ec.blob.count), to: &layerRecords)
                channelBlobs.append(ec.blob)
            }

            layerRecords.append(contentsOf: "8BIMnorm".utf8)
            layerRecords.append(item.opacity)
            layerRecords.append(0) // clipping
            layerRecords.append(item.visible ? 0x00 : 0x02) // bit 1 = hidden
            layerRecords.append(0)

            var extra = Data()
            appendBE32U(0, to: &extra) // mask data len
            appendBE32U(0, to: &extra) // blending ranges len
            // Pascal ASCII fallback name padded to 4-byte multiple
            let asciiBytes = Array("Layer".utf8.prefix(31))
            extra.append(UInt8(asciiBytes.count))
            extra.append(contentsOf: asciiBytes)
            while ((1 + asciiBytes.count + (extra.count - 8 - 1 - asciiBytes.count)) % 4) != 0 {
                extra.append(0)
            }
            // '8BIM' + 'luni' Unicode UTF-16BE layer name block
            let utf16Units = Array(item.name.utf16)
            var luniPayload = Data()
            appendBE32U(UInt32(utf16Units.count), to: &luniPayload)
            for u in utf16Units {
                appendBE16U(u, to: &luniPayload)
            }
            if (luniPayload.count & 1) == 1 { luniPayload.append(0) }
            extra.append(contentsOf: "8BIMluni".utf8)
            appendBE32U(UInt32(luniPayload.count), to: &extra)
            extra.append(luniPayload)

            appendBE32U(UInt32(extra.count), to: &layerRecords)
            layerRecords.append(extra)
        }

        var layerInfo = Data()
        layerInfo.append(layerRecords)
        layerInfo.append(channelBlobs)
        if (layerInfo.count & 1) == 1 { layerInfo.append(0) }

        var layerSection = Data()
        appendBE32U(UInt32(layerInfo.count), to: &layerSection)
        layerSection.append(layerInfo)

        appendBE32U(UInt32(layerSection.count), to: &psd)
        psd.append(layerSection)

        // Merged Image Data fallback (compression = 0)
        appendBE16U(0, to: &psd)
        return psd
    }

    // MARK: PackBits RLE & Channel Plane Helpers

    public static func decodePackBitsStream(
        bytes: [UInt8],
        start: Int,
        end: Int,
        expectedBytes: Int
    ) -> [UInt8] {
        var out: [UInt8] = []
        out.reserveCapacity(expectedBytes)
        var pos = start
        while pos < end && out.count < expectedBytes {
            let hdr = Int(Int8(bitPattern: bytes[pos]))
            pos += 1
            if hdr >= 0 {
                let count = hdr + 1
                let avail = min(count, min(end - pos, expectedBytes - out.count))
                if avail > 0 {
                    out.append(contentsOf: bytes[pos..<(pos + avail)])
                }
                pos += min(count, end - pos)
            } else if hdr != -128 {
                let count = 1 - hdr
                guard pos < end else { break }
                let val = bytes[pos]
                pos += 1
                let repeatCnt = min(count, expectedBytes - out.count)
                if repeatCnt > 0 {
                    out.append(contentsOf: repeatElement(val, count: repeatCnt))
                }
            }
        }
        if out.count < expectedBytes {
            out.append(contentsOf: repeatElement(0, count: expectedBytes - out.count))
        }
        return out
    }

    private static func encodePackBitsRow(_ row: [UInt8]) -> Data {
        var out = Data()
        var i = 0
        while i < row.count {
            var runLen = 1
            while i + runLen < row.count && runLen < 128 && row[i + runLen] == row[i] {
                runLen += 1
            }
            if runLen >= 3 {
                let hdr = Int8(1 - runLen)
                out.append(UInt8(bitPattern: hdr))
                out.append(row[i])
                i += runLen
            } else {
                let litStart = i
                var litLen = 0
                while i < row.count && litLen < 128 {
                    if i + 2 < row.count && row[i] == row[i + 1] && row[i] == row[i + 2] {
                        break
                    }
                    i += 1
                    litLen += 1
                }
                out.append(UInt8(litLen - 1))
                out.append(contentsOf: row[litStart..<(litStart + litLen)])
            }
        }
        return out
    }

    private static func decodeChannelPlane(
        bytes: [UInt8],
        start: Int,
        end: Int,
        compression: UInt16,
        width: Int,
        height: Int,
        bitDepth: Int,
        isPsb: Bool
    ) -> [UInt8]? {
        let bytesPerSample = bitDepth == 16 ? 2 : 1
        let expectedRaw = width * height * bytesPerSample

        var rawSamples: [UInt8]
        switch compression {
        case 0: // Raw uncompressed
            guard start + expectedRaw <= end else { return nil }
            rawSamples = Array(bytes[start..<(start + expectedRaw)])

        case 1: // PackBits RLE
            let tableBytes = height * (isPsb ? 4 : 2)
            let dataStart = start + tableBytes
            guard dataStart <= end else { return nil }
            rawSamples = decodePackBitsStream(bytes: bytes, start: dataStart, end: end, expectedBytes: expectedRaw)

        case 2, 3: // ZIP without / with horizontal prediction
            guard start < end,
                  let inflated = ZipDirectArchiveReader.decompressDeflateZlib(
                    Data(bytes[start..<end]),
                    expectedSize: expectedRaw
                  ) else { return nil }
            rawSamples = [UInt8](inflated)
            if rawSamples.count < expectedRaw {
                rawSamples.append(contentsOf: repeatElement(0, count: expectedRaw - rawSamples.count))
            }
            if compression == 3 && bytesPerSample == 1 {
                for r in 0..<height {
                    let rowOff = r * width
                    for c in 1..<width {
                        rawSamples[rowOff + c] = rawSamples[rowOff + c] &+ rawSamples[rowOff + c - 1]
                    }
                }
            }

        default:
            return nil
        }

        if bytesPerSample == 2 {
            var down8 = [UInt8](repeating: 0, count: width * height)
            for i in 0..<(width * height) where i * 2 < rawSamples.count {
                down8[i] = rawSamples[i * 2] // MSB of 16-bit big-endian sample
            }
            return down8
        }
        return rawSamples
    }

    private static func parseLayerName(bytes: [UInt8], start: Int, end: Int) -> String? {
        guard start + 8 <= end else { return nil }
        let maskLen = Int(readBE32U(bytes, start))
        let afterMask = start + 4 + maskLen
        guard afterMask + 4 <= end else { return nil }
        let blendLen = Int(readBE32U(bytes, afterMask))
        let nameOff = afterMask + 4 + blendLen
        guard nameOff < end else { return nil }

        let pascalLen = Int(bytes[nameOff])
        guard nameOff + 1 + pascalLen <= end else { return nil }
        var fallbackName = String(bytes: bytes[(nameOff + 1)..<(nameOff + 1 + pascalLen)], encoding: .utf8)?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""

        let paddedPascal = (1 + pascalLen + 3) & ~3
        var pos = nameOff + paddedPascal
        while pos + 12 <= end {
            let sig = String(decoding: bytes[pos..<(pos + 4)], as: UTF8.self)
            guard sig == "8BIM" || sig == "8B64" else { break }
            let key = String(decoding: bytes[(pos + 4)..<(pos + 8)], as: UTF8.self)
            let bLen = Int(readBE32U(bytes, pos + 8))
            let dStart = pos + 12
            let dEnd = dStart + bLen
            guard bLen >= 0, dEnd <= end else { break }
            if key == "luni" && bLen >= 4 {
                let charCount = Int(readBE32U(bytes, dStart))
                if charCount > 0 && charCount <= 512 && dStart + 4 + charCount * 2 <= dEnd {
                    var units: [UInt16] = []
                    units.reserveCapacity(charCount)
                    for k in 0..<charCount {
                        let u = readBE16U(bytes, dStart + 4 + k * 2)
                        if u != 0 { units.append(u) }
                    }
                    let uni = String(decoding: units, as: UTF16.self).trimmingCharacters(in: .whitespacesAndNewlines)
                    if !uni.isEmpty {
                        fallbackName = uni
                        break
                    }
                }
            }
            pos = dStart + ((bLen + 1) & ~1)
        }
        return fallbackName.isEmpty ? nil : fallbackName
    }

    private static func readBE16U(_ b: [UInt8], _ o: Int) -> UInt16 {
        (UInt16(b[o]) << 8) | UInt16(b[o + 1])
    }

    private static func readBE16I(_ b: [UInt8], _ o: Int) -> Int16 {
        Int16(bitPattern: readBE16U(b, o))
    }

    private static func readBE32U(_ b: [UInt8], _ o: Int) -> UInt32 {
        (UInt32(b[o]) << 24) | (UInt32(b[o + 1]) << 16) | (UInt32(b[o + 2]) << 8) | UInt32(b[o + 3])
    }

    private static func readBE32I(_ b: [UInt8], _ o: Int) -> Int32 {
        Int32(bitPattern: readBE32U(b, o))
    }

    private static func readBE64U(_ b: [UInt8], _ o: Int) -> UInt64 {
        (UInt64(readBE32U(b, o)) << 32) | UInt64(readBE32U(b, o + 4))
    }

    private static func appendBE16U(_ v: UInt16, to d: inout Data) {
        d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8(v & 0xFF))
    }

    private static func appendBE16I(_ v: Int16, to d: inout Data) {
        appendBE16U(UInt16(bitPattern: v), to: &d)
    }

    private static func appendBE32U(_ v: UInt32, to d: inout Data) {
        d.append(UInt8((v >> 24) & 0xFF))
        d.append(UInt8((v >> 16) & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8(v & 0xFF))
    }

    private static func appendBE32I(_ v: Int32, to d: inout Data) {
        appendBE32U(UInt32(bitPattern: v), to: &d)
    }

    private static func makePsdError(_ code: Int, _ msg: String) -> NSError {
        NSError(domain: "PinShot.PSD", code: code, userInfo: [NSLocalizedDescriptionKey: msg])
    }
}

// MARK: - 6. Camera RAW Format Catalog & Develop Parameters (for CIRAWFilter Native Demosaic)

public struct RawDevelopParameters: Codable, Equatable, Sendable {
    public var exposureEv: Double
    public var temperatureKelvin: Double
    public var tint: Double
    public var boostAmount: Double
    public var highlights: Double
    public var shadows: Double
    public var contrast: Double
    public var saturation: Double
    public var sharpness: Double
    public var luminanceNoiseReduction: Double
    public var colorNoiseReduction: Double

    public init(
        exposureEv: Double = 0.0,
        temperatureKelvin: Double = 5500.0,
        tint: Double = 0.0,
        boostAmount: Double = 1.0,
        highlights: Double = 0.0,
        shadows: Double = 0.0,
        contrast: Double = 0.0,
        saturation: Double = 0.0,
        sharpness: Double = 0.35,
        luminanceNoiseReduction: Double = 0.25,
        colorNoiseReduction: Double = 0.35
    ) {
        self.exposureEv = exposureEv
        self.temperatureKelvin = temperatureKelvin
        self.tint = tint
        self.boostAmount = boostAmount
        self.highlights = highlights
        self.shadows = shadows
        self.contrast = contrast
        self.saturation = saturation
        self.sharpness = sharpness
        self.luminanceNoiseReduction = luminanceNoiseReduction
        self.colorNoiseReduction = colorNoiseReduction
    }
}

public enum CameraRawFormatDetector {
    public static let rawExtensions: Set<String> = [
        "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2",
        "raf", "orf", "rw2", "pef", "srw", "3fr", "fff", "iiq"
    ]

    public static func isCameraRawExtension(_ ext: String) -> Bool {
        rawExtensions.contains(ext.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". ")))
    }
}
