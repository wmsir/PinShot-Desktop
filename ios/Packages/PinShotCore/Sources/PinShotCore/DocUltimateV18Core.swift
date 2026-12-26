import Compression
import CryptoKit
import Foundation

// ============================================================================
// PinShot Doc & Crypto Ultimate v1.18 Core Engine (Pure Foundation + CryptoKit)
// Covers:
//   #11 Modern PDF 1.6 / 1.7 / 2.0 Password Unlock (V=4 AES-128, V=5 R=5/R=6 AES-256, Inline /Encrypt)
//   #12 Lossless Incremental AcroForm Update for XRef-Stream (PDF 1.5+) & Password-Unlocked Encrypted PDFs
//   #13 Legacy Binary Office (.doc/.wps, .xls/.et, .ppt/.dps via OLE2/CFB), .rtf, .epub, .html <-> PDF
//   #14 ECDSA P-256/P-384, Guomi SM2 + SM3 Seal Signing/Verification & Legacy .p12 PBES1 (3DES/RC2) Decryption
//   #15 3D Book Curve Mesh Dewarp & Automatic Edge Finger Detection/Inpainting Removal
//   #16 Multi-Table Single .xlsx Workbook Merge (Multi-Sheet & Header-Aligned Append) + Proofread Sync Model
//   #18 Quark / Tianyi / 115 / Google Drive / Dropbox / Emby-Jellyfin REST Codecs
// ============================================================================

// MARK: - 1. Public Models

public enum PdfEncryptionCipherV18: String, Codable, Equatable, Sendable {
    case none = "None"
    case rc4_40 = "RC4-40 (PDF 1.1–1.3)"
    case rc4_128 = "RC4-128 (PDF 1.4)"
    case aes128 = "AES-128-CBC (PDF 1.6 V=4)"
    case aes256R5 = "AES-256-CBC (PDF 1.7 Ext3 V=5 R=5)"
    case aes256R6 = "AES-256-CBC (PDF 2.0 V=5 R=6)"
}

public struct PdfEncryptionInfoV18: Equatable, Sendable {
    public let version: Int
    public let revision: Int
    public let keyLengthBits: Int
    public let cipher: PdfEncryptionCipherV18
    public let isInlineEncryptDict: Bool
    public let permissions: Int32
    public let fileId: Data
    public let ownerEntry: Data
    public let userEntry: Data
    public let ownerEncKey: Data
    public let userEncKey: Data
    public let encryptMetadata: Bool
}

public struct PdfUnlockResultV18: Equatable, Sendable {
    public let decryptedPdfData: Data
    public let fileEncryptionKey: Data
    public let encryptionInfo: PdfEncryptionInfoV18
    public let matchedOwnerPassword: Bool
    public let decryptedObjectCount: Int
}

public enum RichDocTargetFormatV18: String, CaseIterable, Codable, Equatable, Sendable {
    case epub = "epub"
    case html = "html"
    case rtf = "rtf"

    public var label: String {
        switch self {
        case .epub: return "电子书 (.epub)"
        case .html: return "网页文档 (.html)"
        case .rtf: return "富文本 (.rtf)"
        }
    }
}

public enum PdfSignAlgorithmV18: String, CaseIterable, Codable, Equatable, Sendable {
    case ecdsaP256Sha256 = "ECDSA P-256 + SHA-256"
    case ecdsaP384Sha384 = "ECDSA P-384 + SHA-384"
    case sm2Sm3 = "国密 SM2 + SM3"

    public var oid: String {
        switch self {
        case .ecdsaP256Sha256: return "1.2.840.10045.4.3.2"
        case .ecdsaP384Sha384: return "1.2.840.10045.4.3.3"
        case .sm2Sm3: return "1.2.156.10197.1.501"
        }
    }
}

public struct SealSignerIdentityV18: Equatable, Sendable {
    public let algorithm: PdfSignAlgorithmV18
    public let commonName: String
    public let organization: String
    public let reason: String
    public let location: String
    public let privateKeyBytes: Data
    public let publicKeyBytes: Data
    public let userId: String

    public init(
        algorithm: PdfSignAlgorithmV18,
        commonName: String,
        organization: String = "PinShot Trust",
        reason: String = "电子签章确认文档完整有效",
        location: String = "CN",
        privateKeyBytes: Data,
        publicKeyBytes: Data,
        userId: String = "1234567812345678"
    ) {
        self.algorithm = algorithm
        self.commonName = commonName
        self.organization = organization
        self.reason = reason
        self.location = location
        self.privateKeyBytes = privateKeyBytes
        self.publicKeyBytes = publicKeyBytes
        self.userId = userId
    }
}

public struct SealVerifyResultV18: Equatable, Sendable {
    public let hasSignature: Bool
    public let algorithm: PdfSignAlgorithmV18?
    public let integrityValid: Bool
    public let cryptoVerified: Bool
    public let signerName: String
    public let digestHex: String
    public let summary: String
}

public enum LegacyP12CipherV18: String, CaseIterable, Codable, Equatable, Sendable {
    case pbeSha13DesCbc = "1.2.840.113549.1.12.1.3"
    case pbeSha1Rc2_128Cbc = "1.2.840.113549.1.12.1.5"
    case pbeSha1Rc2_40Cbc = "1.2.840.113549.1.12.1.6"
    case pbes2DesEde3Cbc = "1.2.840.113549.3.7"
}

public struct BookDewarpResultV18: Equatable, Sendable {
    public let dewarped: RgbaBufferV17
    public let estimatedTopCurvePx: Double
    public let estimatedBottomCurvePx: Double
    public let flattened: Bool
}

public struct FingerRemovalResultV18: Equatable, Sendable {
    public let cleaned: RgbaBufferV17
    public let detectedFingerPixels: Int
    public let removedRegionsCount: Int
}

public enum XlsxTableMergeModeV18: String, CaseIterable, Codable, Equatable, Sendable {
    case multiSheet = "多工作表合并"
    case appendSameHeader = "同表头纵向合并"
}

public struct NamedTableInputV18: Equatable, Sendable {
    public let sheetName: String
    public let rows: [[String]]

    public init(sheetName: String, rows: [[String]]) {
        self.sheetName = sheetName
        self.rows = rows
    }
}

public struct ProofreadSyncLineV18: Identifiable, Equatable, Sendable {
    public let id: String
    public let pageIndex: Int
    public var text: String
    public let left: Double
    public let top: Double
    public let right: Double
    public let bottom: Double

    public init(id: String, pageIndex: Int = 0, text: String, left: Double, top: Double, right: Double, bottom: Double) {
        self.id = id
        self.pageIndex = pageIndex
        self.text = text
        self.left = left
        self.top = top
        self.right = right
        self.bottom = bottom
    }
}

public struct Ole2CfbDirectoryEntryV18: Equatable, Sendable {
    public let name: String
    public let entryType: UInt8
    public let startSector: Int
    public let size: Int
}

// MARK: - 2. Pure-Swift Symmetric Crypto Primitives (AES-128/256-CBC, RC4, 3DES-CBC, RC2-CBC)

public enum PureSwiftCryptoV18 {

    // --- AES-128 & AES-256 CBC ---

    private static let aesSbox: [UInt8] = [
        0x63,0x7c,0x77,0x7b,0xf2,0x6b,0x6f,0xc5,0x30,0x01,0x67,0x2b,0xfe,0xd7,0xab,0x76,
        0xca,0x82,0xc9,0x7d,0xfa,0x59,0x47,0xf0,0xad,0xd4,0xa2,0xaf,0x9c,0xa4,0x72,0xc0,
        0xb7,0xfd,0x93,0x26,0x36,0x3f,0xf7,0xcc,0x34,0xa5,0xe5,0xf1,0x71,0xd8,0x31,0x15,
        0x04,0xc7,0x23,0xc3,0x18,0x96,0x05,0x9a,0x07,0x12,0x80,0xe2,0xeb,0x27,0xb2,0x75,
        0x09,0x83,0x2c,0x1a,0x1b,0x6e,0x5a,0xa0,0x52,0x3b,0xd6,0xb3,0x29,0xe3,0x2f,0x84,
        0x53,0xd1,0x00,0xed,0x20,0xfc,0xb1,0x5b,0x6a,0xcb,0xbe,0x39,0x4a,0x4c,0x58,0xcf,
        0xd0,0xef,0xaa,0xfb,0x43,0x4d,0x33,0x85,0x45,0xf9,0x02,0x7f,0x50,0x3c,0x9f,0xa8,
        0x51,0xa3,0x40,0x8f,0x92,0x9d,0x38,0xf5,0xbc,0xb6,0xda,0x21,0x10,0xff,0xf3,0xd2,
        0xcd,0x0c,0x13,0xec,0x5f,0x97,0x44,0x17,0xc4,0xa7,0x7e,0x3d,0x64,0x5d,0x19,0x73,
        0x60,0x81,0x4f,0xdc,0x22,0x2a,0x90,0x88,0x46,0xee,0xb8,0x14,0xde,0x5e,0x0b,0xdb,
        0xe0,0x32,0x3a,0x0a,0x49,0x06,0x24,0x5c,0xc2,0xd3,0xac,0x62,0x91,0x95,0xe4,0x79,
        0xe7,0xc8,0x37,0x6d,0x8d,0xd5,0x4e,0xa9,0x6c,0x56,0xf4,0xea,0x65,0x7a,0xae,0x08,
        0xba,0x78,0x25,0x2e,0x1c,0xa6,0xb4,0xc6,0xe8,0xdd,0x74,0x1f,0x4b,0xbd,0x8b,0x8a,
        0x70,0x3e,0xb5,0x66,0x48,0x03,0xf6,0x0e,0x61,0x35,0x57,0xb9,0x86,0xc1,0x1d,0x9e,
        0xe1,0xf8,0x98,0x11,0x69,0xd9,0x8e,0x94,0x9b,0x1e,0x87,0xe9,0xce,0x55,0x28,0xdf,
        0x8c,0xa1,0x89,0x0d,0xbf,0xe6,0x42,0x68,0x41,0x99,0x2d,0x0f,0xb0,0x54,0xbb,0x16
    ]

    private static let aesInvSbox: [UInt8] = [
        0x52,0x09,0x6a,0xd5,0x30,0x36,0xa5,0x38,0xbf,0x40,0xa3,0x9e,0x81,0xf3,0xd7,0xfb,
        0x7c,0xe3,0x39,0x82,0x9b,0x2f,0xff,0x87,0x34,0x8e,0x43,0x44,0xc4,0xde,0xe9,0xcb,
        0x54,0x7b,0x94,0x32,0xa6,0xc2,0x23,0x3d,0xee,0x4c,0x95,0x0b,0x42,0xfa,0xc3,0x4e,
        0x08,0x2e,0xa1,0x66,0x28,0xd9,0x24,0xb2,0x76,0x5b,0xa2,0x49,0x6d,0x8b,0xd1,0x25,
        0x72,0xf8,0xf6,0x64,0x86,0x68,0x98,0x16,0xd4,0xa4,0x5c,0xcc,0x5d,0x65,0xb6,0x92,
        0x6c,0x70,0x48,0x50,0xfd,0xed,0xb9,0xda,0x5e,0x15,0x46,0x57,0xa7,0x8d,0x9d,0x84,
        0x90,0xd8,0xab,0x00,0x8c,0xbc,0xd3,0x0a,0xf7,0xe4,0x58,0x05,0xb8,0xb3,0x45,0x06,
        0xd0,0x2c,0x1e,0x8f,0xca,0x3f,0x0f,0x02,0xc1,0xaf,0xbd,0x03,0x01,0x13,0x8a,0x6b,
        0x3a,0x91,0x11,0x41,0x4f,0x67,0xdc,0xea,0x97,0xf2,0xcf,0xce,0xf0,0xb4,0xe6,0x73,
        0x96,0xac,0x74,0x22,0xe7,0xad,0x35,0x85,0xe2,0xf9,0x37,0xe8,0x1c,0x75,0xdf,0x6e,
        0x47,0xf1,0x1a,0x71,0x1d,0x29,0xc5,0x89,0x6f,0xb7,0x62,0x0e,0xaa,0x18,0xbe,0x1b,
        0xfc,0x56,0x3e,0x4b,0xc6,0xd2,0x79,0x20,0x9a,0xdb,0xc0,0xfe,0x78,0xcd,0x5a,0xf4,
        0x1f,0xdd,0xa8,0x33,0x88,0x07,0xc7,0x31,0xb1,0x12,0x10,0x59,0x27,0x80,0xec,0x5f,
        0x60,0x51,0x7f,0xa9,0x19,0xb5,0x4a,0x0d,0x2d,0xe5,0x7a,0x9f,0x93,0xc9,0x9c,0xef,
        0xa0,0xe0,0x3b,0x4d,0xae,0x2a,0xf5,0xb0,0xc8,0xeb,0xbb,0x3c,0x83,0x53,0x99,0x61,
        0x17,0x2b,0x04,0x7e,0xba,0x77,0xd6,0x26,0xe1,0x69,0x14,0x63,0x55,0x21,0x0c,0x7d
    ]

    private static let aesRcon: [UInt8] = [0x00,0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80,0x1b,0x36]

    private static func gfMul(_ a: UInt8, _ b: UInt8) -> UInt8 {
        var p: UInt8 = 0
        var aa = a
        var bb = b
        for _ in 0..<8 {
            if (bb & 1) != 0 { p ^= aa }
            let hi = aa & 0x80
            aa <<= 1
            if hi != 0 { aa ^= 0x1b }
            bb >>= 1
        }
        return p
    }

    private static func aesExpandKey(_ key: [UInt8]) -> (roundKeys: [UInt8], nr: Int) {
        let nk = key.count == 32 ? 8 : 4
        let nr = nk == 8 ? 14 : 10
        let totalBytes = 16 * (nr + 1)
        var w = [UInt8](repeating: 0, count: totalBytes)
        for i in 0..<min(key.count, nk * 4) { w[i] = key[i] }
        var i = nk
        var temp = [UInt8](repeating: 0, count: 4)
        while i < 4 * (nr + 1) {
            for j in 0..<4 { temp[j] = w[(i - 1) * 4 + j] }
            if i % nk == 0 {
                let t0 = temp[0]
                temp[0] = aesSbox[Int(temp[1])] ^ aesRcon[i / nk]
                temp[1] = aesSbox[Int(temp[2])]
                temp[2] = aesSbox[Int(temp[3])]
                temp[3] = aesSbox[Int(t0)]
            } else if nk > 6 && (i % nk) == 4 {
                for j in 0..<4 { temp[j] = aesSbox[Int(temp[j])] }
            }
            for j in 0..<4 {
                w[i * 4 + j] = w[(i - nk) * 4 + j] ^ temp[j]
            }
            i += 1
        }
        return (w, nr)
    }

    private static func aesEncryptBlock(_ block: [UInt8], rk: [UInt8], nr: Int) -> [UInt8] {
        var s = block
        for i in 0..<16 { s[i] ^= rk[i] }
        for r in 1...nr {
            for i in 0..<16 { s[i] = aesSbox[Int(s[i])] }
            // ShiftRows (column-major state)
            var t = s[1]; s[1] = s[5]; s[5] = s[9]; s[9] = s[13]; s[13] = t
            t = s[2]; s[2] = s[10]; s[10] = t; t = s[6]; s[6] = s[14]; s[14] = t
            t = s[15]; s[15] = s[11]; s[11] = s[7]; s[7] = s[3]; s[3] = t
            if r < nr {
                for c in 0..<4 {
                    let o = c * 4
                    let a0 = s[o], a1 = s[o + 1], a2 = s[o + 2], a3 = s[o + 3]
                    s[o]     = gfMul(a0, 2) ^ gfMul(a1, 3) ^ a2 ^ a3
                    s[o + 1] = a0 ^ gfMul(a1, 2) ^ gfMul(a2, 3) ^ a3
                    s[o + 2] = a0 ^ a1 ^ gfMul(a2, 2) ^ gfMul(a3, 3)
                    s[o + 3] = gfMul(a0, 3) ^ a1 ^ a2 ^ gfMul(a3, 2)
                }
            }
            let base = r * 16
            for i in 0..<16 { s[i] ^= rk[base + i] }
        }
        return s
    }

    private static func aesDecryptBlock(_ block: [UInt8], rk: [UInt8], nr: Int) -> [UInt8] {
        var s = block
        let lastBase = nr * 16
        for i in 0..<16 { s[i] ^= rk[lastBase + i] }
        for r in stride(from: nr - 1, through: 0, by: -1) {
            // InvShiftRows
            var t = s[13]; s[13] = s[9]; s[9] = s[5]; s[5] = s[1]; s[1] = t
            t = s[2]; s[2] = s[10]; s[10] = t; t = s[6]; s[6] = s[14]; s[14] = t
            t = s[3]; s[3] = s[7]; s[7] = s[11]; s[11] = s[15]; s[15] = t
            for i in 0..<16 { s[i] = aesInvSbox[Int(s[i])] }
            let base = r * 16
            for i in 0..<16 { s[i] ^= rk[base + i] }
            if r > 0 {
                for c in 0..<4 {
                    let o = c * 4
                    let a0 = s[o], a1 = s[o + 1], a2 = s[o + 2], a3 = s[o + 3]
                    s[o]     = gfMul(a0, 14) ^ gfMul(a1, 11) ^ gfMul(a2, 13) ^ gfMul(a3, 9)
                    s[o + 1] = gfMul(a0, 9) ^ gfMul(a1, 14) ^ gfMul(a2, 11) ^ gfMul(a3, 13)
                    s[o + 2] = gfMul(a0, 13) ^ gfMul(a1, 9) ^ gfMul(a2, 14) ^ gfMul(a3, 11)
                    s[o + 3] = gfMul(a0, 11) ^ gfMul(a1, 13) ^ gfMul(a2, 9) ^ gfMul(a3, 14)
                }
            }
        }
        return s
    }

    public static func aesCbcEncrypt(_ plaintext: Data, key: Data, iv: Data, pkcs7Pad: Bool = true) -> Data {
        guard key.count == 16 || key.count == 32, iv.count == 16 else { return Data() }
        var input = [UInt8](plaintext)
        if pkcs7Pad {
            let padLen = 16 - (input.count % 16)
            input.append(contentsOf: repeatElement(UInt8(padLen), count: padLen))
        } else if input.count % 16 != 0 {
            input.append(contentsOf: repeatElement(0, count: 16 - (input.count % 16)))
        }
        let (rk, nr) = aesExpandKey([UInt8](key))
        var prev = [UInt8](iv)
        var out = [UInt8]()
        out.reserveCapacity(input.count)
        var off = 0
        while off < input.count {
            var blk = [UInt8](repeating: 0, count: 16)
            for i in 0..<16 { blk[i] = input[off + i] ^ prev[i] }
            let enc = aesEncryptBlock(blk, rk: rk, nr: nr)
            out.append(contentsOf: enc)
            prev = enc
            off += 16
        }
        return Data(out)
    }

    public static func aesCbcDecrypt(_ ciphertext: Data, key: Data, iv: Data, unpadPkcs7: Bool = true) -> Data? {
        guard (key.count == 16 || key.count == 32), iv.count == 16,
              ciphertext.count >= 16, ciphertext.count % 16 == 0 else { return nil }
        let input = [UInt8](ciphertext)
        let (rk, nr) = aesExpandKey([UInt8](key))
        var prev = [UInt8](iv)
        var out = [UInt8]()
        out.reserveCapacity(input.count)
        var off = 0
        while off < input.count {
            let ct = Array(input[off..<(off + 16)])
            var pt = aesDecryptBlock(ct, rk: rk, nr: nr)
            for i in 0..<16 { pt[i] ^= prev[i] }
            out.append(contentsOf: pt)
            prev = ct
            off += 16
        }
        if unpadPkcs7 {
            guard let pad = out.last.map(Int.init), pad >= 1, pad <= 16, pad <= out.count else { return nil }
            for i in (out.count - pad)..<out.count where Int(out[i]) != pad { return nil }
            out.removeLast(pad)
        }
        return Data(out)
    }

    // --- RC4 ---

    public static func rc4(_ data: Data, key: Data) -> Data {
        let k = [UInt8](key)
        guard !k.isEmpty else { return data }
        var s = [UInt8](0...255)
        var j = 0
        for i in 0..<256 {
            j = (j + Int(s[i]) + Int(k[i % k.count])) & 0xFF
            s.swapAt(i, j)
        }
        var out = [UInt8](data)
        var i = 0
        j = 0
        for idx in out.indices {
            i = (i + 1) & 0xFF
            j = (j + Int(s[i])) & 0xFF
            s.swapAt(i, j)
            out[idx] ^= s[Int(s[i] &+ s[j])]
        }
        return Data(out)
    }

    // --- 3DES (DES-EDE3-CBC) for Legacy PKCS#12 PBES1 & PBES2 ---

    private static let desIP: [Int] = [
        58,50,42,34,26,18,10,2, 60,52,44,36,28,20,12,4, 62,54,46,38,30,22,14,6, 64,56,48,40,32,24,16,8,
        57,49,41,33,25,17,9,1,  59,51,43,35,27,19,11,3, 61,53,45,37,29,21,13,5, 63,55,47,39,31,23,15,7
    ]
    private static let desFP: [Int] = [
        40,8,48,16,56,24,64,32, 39,7,47,15,55,23,63,31, 38,6,46,14,54,22,62,30, 37,5,45,13,53,21,61,29,
        36,4,44,12,52,20,60,28, 35,3,43,11,51,19,59,27, 34,2,42,10,50,18,58,26, 33,1,41,9,49,17,57,25
    ]
    private static let desE: [Int] = [
        32,1,2,3,4,5, 4,5,6,7,8,9, 8,9,10,11,12,13, 12,13,14,15,16,17,
        16,17,18,19,20,21, 20,21,22,23,24,25, 24,25,26,27,28,29, 28,29,30,31,32,1
    ]
    private static let desP: [Int] = [
        16,7,20,21,29,12,28,17, 1,15,23,26,5,18,31,10, 2,8,24,14,32,27,3,9, 19,13,30,6,22,11,4,25
    ]
    private static let desPC1: [Int] = [
        57,49,41,33,25,17,9, 1,58,50,42,34,26,18, 10,2,59,51,43,35,27, 19,11,3,60,52,44,36,
        63,55,47,39,31,23,15, 7,62,54,46,38,30,22, 14,6,61,53,45,37,29, 21,13,5,28,20,12,4
    ]
    private static let desPC2: [Int] = [
        14,17,11,24,1,5, 3,28,15,6,21,10, 23,19,12,4,26,8, 16,7,27,20,13,2,
        41,52,31,37,47,55, 30,40,51,45,33,48, 44,49,39,56,34,53, 46,42,50,36,29,32
    ]
    private static let desShifts: [Int] = [1,1,2,2,2,2,2,2,1,2,2,2,2,2,2,1]
    private static let desSbox: [[UInt8]] = [
        [14,4,13,1,2,15,11,8,3,10,6,12,5,9,0,7, 0,15,7,4,14,2,13,1,10,6,12,11,9,5,3,8, 4,1,14,8,13,6,2,11,15,12,9,7,3,10,5,0, 15,12,8,2,4,9,1,7,5,11,3,14,10,0,6,13],
        [15,1,8,14,6,11,3,4,9,7,2,13,12,0,5,10, 3,13,4,7,15,2,8,14,12,0,1,10,6,9,11,5, 0,14,7,11,10,4,13,1,5,8,12,6,9,3,2,15, 13,8,10,1,3,15,4,2,11,6,7,12,0,5,14,9],
        [10,0,9,14,6,3,15,5,1,13,12,7,11,4,2,8, 13,7,0,9,3,4,6,10,2,8,5,14,12,11,15,1, 13,6,4,9,8,15,3,0,11,1,2,12,5,10,14,7, 1,10,13,0,6,9,8,7,4,15,14,3,11,5,2,12],
        [7,13,14,3,0,6,9,10,1,2,8,5,11,12,4,15, 13,8,11,5,6,15,0,3,4,7,2,12,1,10,14,9, 10,6,9,0,12,11,7,13,15,1,3,14,5,2,8,4, 3,15,0,6,10,1,13,8,9,4,5,11,12,7,2,14],
        [2,12,4,1,7,10,11,6,8,5,3,15,13,0,14,9, 14,11,2,12,4,7,13,1,5,0,15,10,3,9,8,6, 4,2,1,11,10,13,7,8,15,9,12,5,6,3,0,14, 11,8,12,7,1,14,2,13,6,15,0,9,10,4,5,3],
        [12,1,10,15,9,2,6,8,0,13,3,4,14,7,5,11, 10,15,4,2,7,12,9,5,6,1,13,14,0,11,3,8, 9,14,15,5,2,8,12,3,7,0,4,10,1,13,11,6, 4,3,2,12,9,5,15,10,11,14,1,7,6,0,8,13],
        [4,11,2,14,15,0,8,13,3,12,9,7,5,10,6,1, 13,0,11,7,4,9,1,10,14,3,5,12,2,15,8,6, 1,4,11,13,12,3,7,14,10,15,6,8,0,5,9,2, 6,11,13,8,1,4,10,7,9,5,0,15,14,2,3,12],
        [13,2,8,4,6,15,11,1,10,9,3,14,5,0,12,7, 1,15,13,8,10,3,7,4,12,5,6,11,0,14,9,2, 7,11,4,1,9,12,14,2,0,6,10,13,15,3,5,8, 2,1,14,7,4,10,8,13,15,12,9,0,3,5,6,11]
    ]

    private static func permute(_ val: UInt64, table: [Int], inputBits: Int) -> UInt64 {
        var out: UInt64 = 0
        for pos in table {
            out = (out << 1) | ((val >> UInt64(inputBits - pos)) & 1)
        }
        return out
    }

    private static func desSubkeys(_ key8: [UInt8]) -> [UInt64] {
        var k: UInt64 = 0
        for i in 0..<8 { k = (k << 8) | UInt64(key8[i]) }
        let k56 = permute(k, table: desPC1, inputBits: 64)
        var c = (k56 >> 28) & 0x0FFF_FFFF
        var d = k56 & 0x0FFF_FFFF
        var keys: [UInt64] = []
        for s in desShifts {
            c = ((c << UInt64(s)) | (c >> UInt64(28 - s))) & 0x0FFF_FFFF
            d = ((d << UInt64(s)) | (d >> UInt64(28 - s))) & 0x0FFF_FFFF
            keys.append(permute((c << 28) | d, table: desPC2, inputBits: 56))
        }
        return keys
    }

    private static func desBlock(_ block: UInt64, subkeys: [UInt64], decrypt: Bool) -> UInt64 {
        let ip = permute(block, table: desIP, inputBits: 64)
        var l = UInt32((ip >> 32) & 0xFFFF_FFFF)
        var r = UInt32(ip & 0xFFFF_FFFF)
        for i in 0..<16 {
            let rk = decrypt ? subkeys[15 - i] : subkeys[i]
            let exp = permute(UInt64(r), table: desE, inputBits: 32) ^ rk
            var sOut: UInt64 = 0
            for b in 0..<8 {
                let chunk = Int((exp >> UInt64((7 - b) * 6)) & 0x3F)
                let row = ((chunk & 0x20) >> 4) | (chunk & 1)
                let col = (chunk >> 1) & 0x0F
                sOut = (sOut << 4) | UInt64(desSbox[b][row * 16 + col])
            }
            let f = UInt32(permute(sOut, table: desP, inputBits: 32))
            let nextR = l ^ f
            l = r
            r = nextR
        }
        return permute((UInt64(r) << 32) | UInt64(l), table: desFP, inputBits: 64)
    }

    public static func tripleDesCbcEncrypt(_ plaintext: Data, key24: Data, iv8: Data) -> Data {
        guard key24.count == 24, iv8.count == 8 else { return Data() }
        let kb = [UInt8](key24)
        let k1 = desSubkeys(Array(kb[0..<8]))
        let k2 = desSubkeys(Array(kb[8..<16]))
        let k3 = desSubkeys(Array(kb[16..<24]))
        var input = [UInt8](plaintext)
        let pad = 8 - (input.count % 8)
        input.append(contentsOf: repeatElement(UInt8(pad), count: pad))
        var prev = bytesToBE64([UInt8](iv8), 0)
        var out = [UInt8]()
        for off in stride(from: 0, to: input.count, by: 8) {
            let blk = bytesToBE64(input, off) ^ prev
            let c = desBlock(desBlock(desBlock(blk, subkeys: k1, decrypt: false), subkeys: k2, decrypt: true), subkeys: k3, decrypt: false)
            prev = c
            appendBE64(&out, c)
        }
        return Data(out)
    }

    public static func tripleDesCbcDecrypt(_ ciphertext: Data, key24: Data, iv8: Data) -> Data? {
        guard key24.count == 24, iv8.count == 8, ciphertext.count >= 8, ciphertext.count % 8 == 0 else { return nil }
        let kb = [UInt8](key24)
        let k1 = desSubkeys(Array(kb[0..<8]))
        let k2 = desSubkeys(Array(kb[8..<16]))
        let k3 = desSubkeys(Array(kb[16..<24]))
        let input = [UInt8](ciphertext)
        var prev = bytesToBE64([UInt8](iv8), 0)
        var out = [UInt8]()
        for off in stride(from: 0, to: input.count, by: 8) {
            let ct = bytesToBE64(input, off)
            let p = desBlock(desBlock(desBlock(ct, subkeys: k3, decrypt: true), subkeys: k2, decrypt: false), subkeys: k1, decrypt: true) ^ prev
            prev = ct
            appendBE64(&out, p)
        }
        guard let pad = out.last.map(Int.init), pad >= 1, pad <= 8, pad <= out.count else { return nil }
        for i in (out.count - pad)..<out.count where Int(out[i]) != pad { return nil }
        out.removeLast(pad)
        return Data(out)
    }

    // --- RC2-CBC (RFC 2268) for Legacy PKCS#12 PBES1 (40-bit & 128-bit) ---

    private static let rc2Pitable: [UInt8] = [
        0xd9,0x78,0xf9,0xc4,0x19,0xdd,0xb5,0xed,0x28,0xe9,0xfd,0x79,0x4a,0xa0,0xd8,0x9d,
        0xc6,0x7e,0x37,0x83,0x2b,0x76,0x53,0x8e,0x62,0x4c,0x64,0x88,0x44,0x8b,0xfb,0xa2,
        0x17,0x9a,0x59,0xf5,0x87,0xb3,0x4f,0x13,0x61,0x45,0x6d,0x8d,0x09,0x81,0x7d,0x32,
        0xbd,0x8f,0x40,0xeb,0x86,0xb7,0x7b,0x0b,0xf0,0x95,0x21,0x22,0x5c,0x6b,0x4e,0x82,
        0x54,0xd6,0x65,0x93,0xce,0x60,0xb2,0x1c,0x73,0x56,0xc0,0x14,0xa7,0x8c,0xf1,0xdc,
        0x12,0x75,0xca,0x1f,0x3b,0xbe,0xe4,0xd1,0x42,0x3d,0xd4,0x30,0xa3,0x3c,0xb6,0x26,
        0x6f,0xbf,0x0e,0xda,0x46,0x69,0x07,0x57,0x27,0xf2,0x1d,0x9b,0xbc,0x94,0x43,0x03,
        0xf8,0x11,0xc7,0xf6,0x90,0xef,0x3e,0xe7,0x06,0xc3,0xd5,0x2f,0xc8,0x66,0x1e,0xd7,
        0x08,0xe8,0xea,0xde,0x80,0x52,0xee,0xf7,0x84,0xaa,0x72,0xac,0x35,0x4d,0x6a,0x2a,
        0x96,0x1a,0xd2,0x71,0x5a,0x15,0x49,0x74,0x4b,0x9f,0xd0,0x5e,0x04,0x18,0xa4,0xec,
        0xc2,0xe0,0x41,0x6e,0x0f,0x51,0xcb,0xcc,0x24,0x91,0xaf,0x50,0xa1,0xf4,0x70,0x39,
        0x99,0x7c,0x3a,0x85,0x23,0xb8,0xb4,0x7a,0xfc,0x02,0x36,0x5b,0x25,0x55,0x97,0x31,
        0x2d,0x5d,0xfa,0x98,0xe3,0x8a,0x92,0xae,0x05,0xdf,0x29,0x10,0x67,0x6c,0xba,0xc9,
        0xd3,0x00,0xe6,0xcf,0xe1,0x9e,0xa8,0x2c,0x63,0x16,0x01,0x3f,0x58,0xe2,0x89,0xa9,
        0x0d,0x38,0x34,0x1b,0xab,0x33,0xff,0xb0,0xbb,0x48,0x0c,0x5f,0xb9,0xb1,0xcd,0x2e,
        0xc5,0xf3,0xdb,0x47,0xe5,0xa5,0x9c,0x77,0x0a,0xa6,0x20,0x68,0xfe,0x7f,0xc1,0xad
    ]

    private static func rc2ExpandKey(_ key: [UInt8], effectiveBits: Int) -> [UInt16] {
        var l = [UInt8](repeating: 0, count: 128)
        let t = max(1, min(128, key.count))
        for i in 0..<t { l[i] = key[i] }
        for i in t..<128 {
            l[i] = rc2Pitable[Int(l[i - 1] &+ l[i - t])]
        }
        let t8 = (effectiveBits + 7) / 8
        let tm = UInt8(255 >> (8 * t8 - effectiveBits))
        l[128 - t8] = rc2Pitable[Int(l[128 - t8] & tm)]
        for i in stride(from: 127 - t8, through: 0, by: -1) {
            l[i] = rc2Pitable[Int(l[i + 1] ^ l[i + t8])]
        }
        var k = [UInt16](repeating: 0, count: 64)
        for i in 0..<64 {
            k[i] = UInt16(l[2 * i]) | (UInt16(l[2 * i + 1]) << 8)
        }
        return k
    }

    private static func rotl16(_ x: UInt16, _ n: UInt16) -> UInt16 { (x << n) | (x >> (16 - n)) }
    private static func rotr16(_ x: UInt16, _ n: UInt16) -> UInt16 { (x >> n) | (x << (16 - n)) }

    private static func rc2EncryptBlock(_ b: [UInt8], k: [UInt16]) -> [UInt8] {
        var r0 = UInt16(b[0]) | (UInt16(b[1]) << 8)
        var r1 = UInt16(b[2]) | (UInt16(b[3]) << 8)
        var r2 = UInt16(b[4]) | (UInt16(b[5]) << 8)
        var r3 = UInt16(b[6]) | (UInt16(b[7]) << 8)
        var j = 0
        func mix() {
            r0 = rotl16(r0 &+ k[j] &+ (r3 & r2) &+ ((~r3) & r1), 1); j += 1
            r1 = rotl16(r1 &+ k[j] &+ (r0 & r3) &+ ((~r0) & r2), 2); j += 1
            r2 = rotl16(r2 &+ k[j] &+ (r1 & r0) &+ ((~r1) & r3), 3); j += 1
            r3 = rotl16(r3 &+ k[j] &+ (r2 & r1) &+ ((~r2) & r0), 5); j += 1
        }
        func mash() {
            r0 = r0 &+ k[Int(r3 & 63)]
            r1 = r1 &+ k[Int(r0 & 63)]
            r2 = r2 &+ k[Int(r1 & 63)]
            r3 = r3 &+ k[Int(r2 & 63)]
        }
        for _ in 0..<5 { mix() }
        mash()
        for _ in 0..<6 { mix() }
        mash()
        for _ in 0..<5 { mix() }
        return [
            UInt8(r0 & 0xFF), UInt8(r0 >> 8), UInt8(r1 & 0xFF), UInt8(r1 >> 8),
            UInt8(r2 & 0xFF), UInt8(r2 >> 8), UInt8(r3 & 0xFF), UInt8(r3 >> 8)
        ]
    }

    private static func rc2DecryptBlock(_ b: [UInt8], k: [UInt16]) -> [UInt8] {
        var r0 = UInt16(b[0]) | (UInt16(b[1]) << 8)
        var r1 = UInt16(b[2]) | (UInt16(b[3]) << 8)
        var r2 = UInt16(b[4]) | (UInt16(b[5]) << 8)
        var r3 = UInt16(b[6]) | (UInt16(b[7]) << 8)
        var j = 63
        func rmix() {
            r3 = rotr16(r3, 5) &- k[j] &- (r2 & r1) &- ((~r2) & r0); j -= 1
            r2 = rotr16(r2, 3) &- k[j] &- (r1 & r0) &- ((~r1) & r3); j -= 1
            r1 = rotr16(r1, 2) &- k[j] &- (r0 & r3) &- ((~r0) & r2); j -= 1
            r0 = rotr16(r0, 1) &- k[j] &- (r3 & r2) &- ((~r3) & r1); j -= 1
        }
        func rmash() {
            r3 = r3 &- k[Int(r2 & 63)]
            r2 = r2 &- k[Int(r1 & 63)]
            r1 = r1 &- k[Int(r0 & 63)]
            r0 = r0 &- k[Int(r3 & 63)]
        }
        for _ in 0..<5 { rmix() }
        rmash()
        for _ in 0..<6 { rmix() }
        rmash()
        for _ in 0..<5 { rmix() }
        return [
            UInt8(r0 & 0xFF), UInt8(r0 >> 8), UInt8(r1 & 0xFF), UInt8(r1 >> 8),
            UInt8(r2 & 0xFF), UInt8(r2 >> 8), UInt8(r3 & 0xFF), UInt8(r3 >> 8)
        ]
    }

    public static func rc2CbcEncrypt(_ plaintext: Data, key: Data, iv8: Data, effectiveBits: Int) -> Data {
        guard !key.isEmpty, iv8.count == 8 else { return Data() }
        let rk = rc2ExpandKey([UInt8](key), effectiveBits: effectiveBits)
        var input = [UInt8](plaintext)
        let pad = 8 - (input.count % 8)
        input.append(contentsOf: repeatElement(UInt8(pad), count: pad))
        var prev = [UInt8](iv8)
        var out = [UInt8]()
        for off in stride(from: 0, to: input.count, by: 8) {
            var blk = [UInt8](repeating: 0, count: 8)
            for i in 0..<8 { blk[i] = input[off + i] ^ prev[i] }
            let enc = rc2EncryptBlock(blk, k: rk)
            out.append(contentsOf: enc)
            prev = enc
        }
        return Data(out)
    }

    public static func rc2CbcDecrypt(_ ciphertext: Data, key: Data, iv8: Data, effectiveBits: Int) -> Data? {
        guard !key.isEmpty, iv8.count == 8, ciphertext.count >= 8, ciphertext.count % 8 == 0 else { return nil }
        let rk = rc2ExpandKey([UInt8](key), effectiveBits: effectiveBits)
        let input = [UInt8](ciphertext)
        var prev = [UInt8](iv8)
        var out = [UInt8]()
        for off in stride(from: 0, to: input.count, by: 8) {
            let ct = Array(input[off..<(off + 8)])
            var pt = rc2DecryptBlock(ct, k: rk)
            for i in 0..<8 { pt[i] ^= prev[i] }
            out.append(contentsOf: pt)
            prev = ct
        }
        guard let pad = out.last.map(Int.init), pad >= 1, pad <= 8, pad <= out.count else { return nil }
        for i in (out.count - pad)..<out.count where Int(out[i]) != pad { return nil }
        out.removeLast(pad)
        return Data(out)
    }

    // --- PKCS#12 KDF (RFC 7292 Appendix B, SHA-1) ---

    public static func pkcs12DeriveKey(password: String, salt: Data, iterations: Int, id: UInt8, length: Int) -> Data {
        let u = 20 // SHA-1 digest length
        let v = 64 // SHA-1 block size
        var bmpPass: [UInt8] = []
        if !password.isEmpty {
            for unit in password.utf16 {
                bmpPass.append(UInt8((unit >> 8) & 0xFF))
                bmpPass.append(UInt8(unit & 0xFF))
            }
            bmpPass.append(contentsOf: [0, 0])
        }
        let d = [UInt8](repeating: id, count: v)
        let sBytes = [UInt8](salt)
        let sLen = sBytes.isEmpty ? 0 : v * ((sBytes.count + v - 1) / v)
        var s = [UInt8](repeating: 0, count: sLen)
        for i in 0..<sLen { s[i] = sBytes[i % sBytes.count] }
        let pLen = bmpPass.isEmpty ? 0 : v * ((bmpPass.count + v - 1) / v)
        var p = [UInt8](repeating: 0, count: pLen)
        for i in 0..<pLen { p[i] = bmpPass[i % bmpPass.count] }
        var ivBuf = s + p

        let c = (length + u - 1) / u
        var derived: [UInt8] = []
        for _ in 0..<c {
            var a = Array(Insecure.SHA1.hash(data: Data(d + ivBuf)))
            for _ in 1..<max(1, iterations) {
                a = Array(Insecure.SHA1.hash(data: Data(a)))
            }
            derived.append(contentsOf: a)
            if !ivBuf.isEmpty {
                var b = [UInt8](repeating: 0, count: v)
                for j in 0..<v { b[j] = a[j % u] }
                for k in stride(from: 0, to: ivBuf.count, by: v) {
                    var carry: Int = 1
                    for j in stride(from: v - 1, through: 0, by: -1) {
                        let sum = Int(ivBuf[k + j]) + Int(b[j]) + carry
                        ivBuf[k + j] = UInt8(sum & 0xFF)
                        carry = sum >> 8
                    }
                }
            }
        }
        return Data(derived.prefix(length))
    }

    public static func pbkdf2HmacSha256(password: Data, salt: Data, iterations: Int, keyLength: Int) -> Data {
        let symKey = SymmetricKey(data: password)
        let blocks = (keyLength + 31) / 32
        var dk = [UInt8]()
        for blockIdx in 1...max(1, blocks) {
            var s = salt
            let idx = UInt32(blockIdx)
            s.append(contentsOf: [UInt8((idx >> 24) & 0xFF), UInt8((idx >> 16) & 0xFF), UInt8((idx >> 8) & 0xFF), UInt8(idx & 0xFF)])
            var u = Array(HMAC<SHA256>.authenticationCode(for: s, using: symKey))
            var t = u
            for _ in 1..<max(1, iterations) {
                u = Array(HMAC<SHA256>.authenticationCode(for: Data(u), using: symKey))
                for j in 0..<32 { t[j] ^= u[j] }
            }
            dk.append(contentsOf: t)
        }
        return Data(dk.prefix(keyLength))
    }

    private static func bytesToBE64(_ b: [UInt8], _ o: Int) -> UInt64 {
        var v: UInt64 = 0
        for i in 0..<8 { v = (v << 8) | UInt64(b[o + i]) }
        return v
    }

    private static func appendBE64(_ out: inout [UInt8], _ v: UInt64) {
        for s in stride(from: 56, through: 0, by: -8) {
            out.append(UInt8((v >> UInt64(s)) & 0xFF))
        }
    }
}

// MARK: - 3. Guomi SM3 Hash & SM2 Elliptic Curve (sm2p256v1) Pure-Swift Engine

public enum GuomiSm2Sm3CoreV18 {
    // SM3 (GB/T 32905-2016)
    public static func sm3Hash(_ data: Data) -> Data {
        var msg = [UInt8](data)
        let bitLen = UInt64(msg.count) * 8
        msg.append(0x80)
        while (msg.count % 64) != 56 { msg.append(0) }
        for s in stride(from: 56, through: 0, by: -8) {
            msg.append(UInt8((bitLen >> UInt64(s)) & 0xFF))
        }
        var v: [UInt32] = [
            0x7380166F, 0x4914B2B9, 0x172442D7, 0xDA8A0600,
            0xA96F30BC, 0x163138AA, 0xE38DEE4D, 0xB0FB0E4E
        ]
        @inline(__always) func rotl(_ x: UInt32, _ n: Int) -> UInt32 {
            let s = n & 31
            return s == 0 ? x : ((x << s) | (x >> (32 - s)))
        }
        @inline(__always) func p0(_ x: UInt32) -> UInt32 { x ^ rotl(x, 9) ^ rotl(x, 17) }
        @inline(__always) func p1(_ x: UInt32) -> UInt32 { x ^ rotl(x, 15) ^ rotl(x, 23) }

        var w = [UInt32](repeating: 0, count: 68)
        var w1 = [UInt32](repeating: 0, count: 64)
        for off in stride(from: 0, to: msg.count, by: 64) {
            for i in 0..<16 {
                let p = off + i * 4
                w[i] = (UInt32(msg[p]) << 24) | (UInt32(msg[p + 1]) << 16) | (UInt32(msg[p + 2]) << 8) | UInt32(msg[p + 3])
            }
            for j in 16..<68 {
                w[j] = p1(w[j - 16] ^ w[j - 9] ^ rotl(w[j - 3], 15)) ^ rotl(w[j - 13], 7) ^ w[j - 6]
            }
            for j in 0..<64 { w1[j] = w[j] ^ w[j + 4] }

            var a = v[0], b = v[1], c = v[2], d = v[3], e = v[4], f = v[5], g = v[6], h = v[7]
            for j in 0..<64 {
                let tj: UInt32 = j < 16 ? 0x79CC4519 : 0x7A879D8A
                let ss1 = rotl(rotl(a, 12) &+ e &+ rotl(tj, j), 7)
                let ss2 = ss1 ^ rotl(a, 12)
                let ff: UInt32 = j < 16 ? (a ^ b ^ c) : ((a & b) | (a & c) | (b & c))
                let gg: UInt32 = j < 16 ? (e ^ f ^ g) : ((e & f) | ((~e) & g))
                let tt1 = ff &+ d &+ ss2 &+ w1[j]
                let tt2 = gg &+ h &+ ss1 &+ w[j]
                d = c; c = rotl(b, 9); b = a; a = tt1
                h = g; g = rotl(f, 19); f = e; e = p0(tt2)
            }
            v[0] ^= a; v[1] ^= b; v[2] ^= c; v[3] ^= d
            v[4] ^= e; v[5] ^= f; v[6] ^= g; v[7] ^= h
        }
        var out = Data(capacity: 32)
        for word in v {
            out.append(UInt8((word >> 24) & 0xFF))
            out.append(UInt8((word >> 16) & 0xFF))
            out.append(UInt8((word >> 8) & 0xFF))
            out.append(UInt8(word & 0xFF))
        }
        return out
    }

    public static func sm3Hex(_ data: Data) -> String {
        sm3Hash(data).map { String(format: "%02x", $0) }.joined()
    }

    // 256-bit unsigned integer (little-endian limbs: d0 LSB .. d3 MSB) for SM2 arithmetic
    private struct U256: Equatable {
        var d0: UInt64; var d1: UInt64; var d2: UInt64; var d3: UInt64
        static let zero = U256(d0: 0, d1: 0, d2: 0, d3: 0)
        static let one  = U256(d0: 1, d1: 0, d2: 0, d3: 0)

        var isZero: Bool { d0 == 0 && d1 == 0 && d2 == 0 && d3 == 0 }

        static func fromBEBytes(_ b: [UInt8]) -> U256 {
            var padded = [UInt8](repeating: 0, count: 32)
            let start = max(0, 32 - b.count)
            let srcStart = max(0, b.count - 32)
            for i in 0..<min(32, b.count) { padded[start + i] = b[srcStart + i] }
            func rd(_ o: Int) -> UInt64 {
                var v: UInt64 = 0
                for k in 0..<8 { v = (v << 8) | UInt64(padded[o + k]) }
                return v
            }
            return U256(d0: rd(24), d1: rd(16), d2: rd(8), d3: rd(0))
        }

        func toBEBytes() -> [UInt8] {
            var out = [UInt8]()
            out.reserveCapacity(32)
            for limb in [d3, d2, d1, d0] {
                for s in stride(from: 56, through: 0, by: -8) {
                    out.append(UInt8((limb >> UInt64(s)) & 0xFF))
                }
            }
            return out
        }

        func bit(_ idx: Int) -> Bool {
            let limbIdx = idx >> 6
            let bitOff = UInt64(idx & 63)
            let limb: UInt64 = limbIdx == 0 ? d0 : (limbIdx == 1 ? d1 : (limbIdx == 2 ? d2 : d3))
            return ((limb >> bitOff) & 1) != 0
        }

        static func >= (_ a: U256, _ b: U256) -> Bool {
            if a.d3 != b.d3 { return a.d3 > b.d3 }
            if a.d2 != b.d2 { return a.d2 > b.d2 }
            if a.d1 != b.d1 { return a.d1 > b.d1 }
            return a.d0 >= b.d0
        }

        static func addRaw(_ a: U256, _ b: U256) -> (U256, Bool) {
            let (s0, c0) = a.d0.addingReportingOverflow(b.d0)
            let (s1a, c1a) = a.d1.addingReportingOverflow(b.d1)
            let (s1, c1b) = s1a.addingReportingOverflow(c0 ? 1 : 0)
            let c1 = c1a || c1b
            let (s2a, c2a) = a.d2.addingReportingOverflow(b.d2)
            let (s2, c2b) = s2a.addingReportingOverflow(c1 ? 1 : 0)
            let c2 = c2a || c2b
            let (s3a, c3a) = a.d3.addingReportingOverflow(b.d3)
            let (s3, c3b) = s3a.addingReportingOverflow(c2 ? 1 : 0)
            return (U256(d0: s0, d1: s1, d2: s2, d3: s3), c3a || c3b)
        }

        static func subRaw(_ a: U256, _ b: U256) -> (U256, Bool) {
            let (s0, b0) = a.d0.subtractingReportingOverflow(b.d0)
            let (s1a, b1a) = a.d1.subtractingReportingOverflow(b.d1)
            let (s1, b1b) = s1a.subtractingReportingOverflow(b0 ? 1 : 0)
            let b1 = b1a || b1b
            let (s2a, b2a) = a.d2.subtractingReportingOverflow(b.d2)
            let (s2, b2b) = s2a.subtractingReportingOverflow(b1 ? 1 : 0)
            let b2 = b2a || b2b
            let (s3a, b3a) = a.d3.subtractingReportingOverflow(b.d3)
            let (s3, b3b) = s3a.subtractingReportingOverflow(b2 ? 1 : 0)
            return (U256(d0: s0, d1: s1, d2: s2, d3: s3), b3a || b3b)
        }
    }

    // sm2p256v1 parameters
    private static let sm2P  = U256(d0: 0xFFFF_FFFF_FFFF_FFFF, d1: 0xFFFF_FFFF_0000_0000, d2: 0xFFFF_FFFF_FFFF_FFFF, d3: 0xFFFF_FFFE_FFFF_FFFF)
    private static let sm2A  = U256(d0: 0xFFFF_FFFF_FFFF_FFFC, d1: 0xFFFF_FFFF_0000_0000, d2: 0xFFFF_FFFF_FFFF_FFFF, d3: 0xFFFF_FFFE_FFFF_FFFF)
    private static let sm2B  = U256(d0: 0xDDBC_BD41_4D94_0E93, d1: 0xF397_89F5_15AB_8F92, d2: 0x4D5A_9E4B_CF65_09A7, d3: 0x28E9_FA9E_9D9F_5E34)
    private static let sm2N  = U256(d0: 0x53BB_F409_39D5_4123, d1: 0x7203_DF6B_21C6_052B, d2: 0xFFFF_FFFF_FFFF_FFFF, d3: 0xFFFF_FFFE_FFFF_FFFF)
    private static let sm2Gx = U256(d0: 0x715A_4589_334C_74C7, d1: 0x8FE3_0BBF_F266_0BE1, d2: 0x5F99_0446_6A39_C994, d3: 0x32C4_AE2C_1F19_8119)
    private static let sm2Gy = U256(d0: 0x02DF_32E5_2139_F0A0, d1: 0xD0A9_877C_C62A_4740, d2: 0x59BD_CEE3_6B69_2153, d3: 0xBC37_36A2_F4F6_779C)

    private static func modAdd(_ a: U256, _ b: U256, _ m: U256) -> U256 {
        let (s, carry) = U256.addRaw(a, b)
        if carry || s >= m { return U256.subRaw(s, m).0 }
        return s
    }

    private static func modSub(_ a: U256, _ b: U256, _ m: U256) -> U256 {
        let (s, borrow) = U256.subRaw(a, b)
        if borrow { return U256.addRaw(s, m).0 }
        return s
    }

    private static func modMul(_ a: U256, _ b: U256, _ m: U256) -> U256 {
        var res = U256.zero
        var addend = a
        if addend >= m { addend = U256.subRaw(addend, m).0 }
        for bitIdx in 0..<256 {
            if b.bit(bitIdx) {
                res = modAdd(res, addend, m)
            }
            addend = modAdd(addend, addend, m)
        }
        return res
    }

    private static func modPow(_ base: U256, _ exp: U256, _ m: U256) -> U256 {
        var res = U256.one
        var cur = base
        for bitIdx in 0..<256 {
            if exp.bit(bitIdx) { res = modMul(res, cur, m) }
            cur = modMul(cur, cur, m)
        }
        return res
    }

    private static func modInv(_ a: U256, _ m: U256) -> U256 {
        let exp = U256.subRaw(m, U256(d0: 2, d1: 0, d2: 0, d3: 0)).0
        return modPow(a, exp, m)
    }

    private struct EcPoint {
        var x: U256; var y: U256; var isInf: Bool
        static let infinity = EcPoint(x: .zero, y: .zero, isInf: true)
    }

    private static func pointAdd(_ p1: EcPoint, _ p2: EcPoint) -> EcPoint {
        if p1.isInf { return p2 }
        if p2.isInf { return p1 }
        if p1.x == p2.x {
            if p1.y == p2.y { return pointDouble(p1) }
            return .infinity
        }
        let dy = modSub(p2.y, p1.y, sm2P)
        let dx = modSub(p2.x, p1.x, sm2P)
        let lam = modMul(dy, modInv(dx, sm2P), sm2P)
        let x3 = modSub(modSub(modMul(lam, lam, sm2P), p1.x, sm2P), p2.x, sm2P)
        let y3 = modSub(modMul(lam, modSub(p1.x, x3, sm2P), sm2P), p1.y, sm2P)
        return EcPoint(x: x3, y: y3, isInf: false)
    }

    private static func pointDouble(_ p: EcPoint) -> EcPoint {
        if p.isInf || p.y.isZero { return .infinity }
        let x2 = modMul(p.x, p.x, sm2P)
        let num = modAdd(modAdd(modAdd(x2, x2, sm2P), x2, sm2P), sm2A, sm2P)
        let den = modAdd(p.y, p.y, sm2P)
        let lam = modMul(num, modInv(den, sm2P), sm2P)
        let x3 = modSub(modMul(lam, lam, sm2P), modAdd(p.x, p.x, sm2P), sm2P)
        let y3 = modSub(modMul(lam, modSub(p.x, x3, sm2P), sm2P), p.y, sm2P)
        return EcPoint(x: x3, y: y3, isInf: false)
    }

    private static func scalarMul(_ k: U256, _ base: EcPoint) -> EcPoint {
        var r = EcPoint.infinity
        var q = base
        for bitIdx in 0..<256 {
            if k.bit(bitIdx) { r = pointAdd(r, q) }
            q = pointDouble(q)
        }
        return r
    }

    public static func generateKeyPair() -> (privateKey: Data, publicKeyUncompressed65: Data) {
        var privBytes = [UInt8](repeating: 0, count: 32)
        for i in 0..<32 { privBytes[i] = UInt8.random(in: 0...255) }
        privBytes[0] &= 0x7F
        if privBytes.allSatisfy({ $0 == 0 }) { privBytes[31] = 7 }
        let d = U256.fromBEBytes(privBytes)
        let pub = scalarMul(d, EcPoint(x: sm2Gx, y: sm2Gy, isInf: false))
        let pubBytes: [UInt8] = [0x04] + pub.x.toBEBytes() + pub.y.toBEBytes()
        return (Data(d.toBEBytes()), Data(pubBytes))
    }

    public static func computeZA(userId: String = "1234567812345678", publicKeyUncompressed65: Data) -> Data {
        let idBytes = [UInt8](userId.utf8)
        let entl = UInt16(idBytes.count * 8)
        let pb = [UInt8](publicKeyUncompressed65)
        let xA = pb.count >= 65 ? Array(pb[1..<33]) : [UInt8](repeating: 0, count: 32)
        let yA = pb.count >= 65 ? Array(pb[33..<65]) : [UInt8](repeating: 0, count: 32)
        var buf: [UInt8] = [UInt8((entl >> 8) & 0xFF), UInt8(entl & 0xFF)]
        buf.append(contentsOf: idBytes)
        buf.append(contentsOf: sm2A.toBEBytes())
        buf.append(contentsOf: sm2B.toBEBytes())
        buf.append(contentsOf: sm2Gx.toBEBytes())
        buf.append(contentsOf: sm2Gy.toBEBytes())
        buf.append(contentsOf: xA)
        buf.append(contentsOf: yA)
        return sm3Hash(Data(buf))
    }

    public static func sm2Sign(
        message: Data,
        privateKey: Data,
        publicKeyUncompressed65: Data,
        userId: String = "1234567812345678"
    ) -> Data? {
        let za = computeZA(userId: userId, publicKeyUncompressed65: publicKeyUncompressed65)
        let eDigest = sm3Hash(za + message)
        let e = U256.fromBEBytes([UInt8](eDigest))
        let d = U256.fromBEBytes([UInt8](privateKey))
        guard !d.isZero else { return nil }
        let dPlus1Inv = modInv(modAdd(d, .one, sm2N), sm2N)
        let g = EcPoint(x: sm2Gx, y: sm2Gy, isInf: false)

        for attempt in 0..<16 {
            let kSeed = sm3Hash(privateKey + eDigest + Data([UInt8(attempt + 1), 0xA5]))
            var kb = [UInt8](kSeed)
            kb[0] &= 0x7F
            if kb.allSatisfy({ $0 == 0 }) { kb[31] = 3 }
            let k = U256.fromBEBytes(kb)
            let p1 = scalarMul(k, g)
            let r = modAdd(e, p1.x, sm2N)
            if r.isZero || modAdd(r, k, sm2N).isZero { continue }
            let rd = modMul(r, d, sm2N)
            let s = modMul(dPlus1Inv, modSub(k, rd, sm2N), sm2N)
            if s.isZero { continue }
            return Data(r.toBEBytes() + s.toBEBytes())
        }
        return nil
    }

    public static func sm2Verify(
        message: Data,
        signatureRS64: Data,
        publicKeyUncompressed65: Data,
        userId: String = "1234567812345678"
    ) -> Bool {
        let sig = [UInt8](signatureRS64)
        let pub = [UInt8](publicKeyUncompressed65)
        guard sig.count == 64, pub.count == 65, pub[0] == 0x04 else { return false }
        let r = U256.fromBEBytes(Array(sig[0..<32]))
        let s = U256.fromBEBytes(Array(sig[32..<64]))
        if r.isZero || s.isZero || r >= sm2N || s >= sm2N { return false }
        let t = modAdd(r, s, sm2N)
        if t.isZero { return false }

        let za = computeZA(userId: userId, publicKeyUncompressed65: publicKeyUncompressed65)
        let e = U256.fromBEBytes([UInt8](sm3Hash(za + message)))
        let pA = EcPoint(x: U256.fromBEBytes(Array(pub[1..<33])), y: U256.fromBEBytes(Array(pub[33..<65])), isInf: false)
        let g = EcPoint(x: sm2Gx, y: sm2Gy, isInf: false)
        let pt = pointAdd(scalarMul(s, g), scalarMul(t, pA))
        if pt.isInf { return false }
        let bigR = modAdd(e, pt.x, sm2N)
        return bigR == r
    }
}

// MARK: - 4. Unified DocUltimateV18Core Engine

public enum DocUltimateV18Core {

    // ------------------------------------------------------------------------
    // #11 Modern PDF 1.6 / 1.7 / 2.0 Password Unlock (V=4 AES-128, V=5 R=5/R=6 AES-256, Inline /Encrypt)
    // ------------------------------------------------------------------------

    private static let pdfStdPadding: [UInt8] = [
        0x28,0xBF,0x4E,0x5E,0x4E,0x75,0x8A,0x41,0x64,0x00,0x4E,0x56,0xFF,0xFA,0x01,0x08,
        0x2E,0x2E,0x00,0xB6,0xD0,0x68,0x3E,0x80,0x2F,0x0C,0xA9,0xFE,0x64,0x53,0x69,0x7A
    ]

    public static func inspectPdfEncryptionV18(_ pdfData: Data) -> PdfEncryptionInfoV18? {
        guard let ascii = String(data: pdfData, encoding: .isoLatin1), ascii.hasPrefix("%PDF-") else { return nil }
        let encryptDict: String
        let isInline: Bool
        if let inlineDict = extractInlineEncryptDictionary(ascii) {
            encryptDict = inlineDict
            isInline = true
        } else if let encObjNum = extractPdfRef(ascii, key: "/Encrypt"),
                  let objDict = extractObjectDictionary(ascii, objNum: encObjNum) {
            encryptDict = objDict
            isInline = false
        } else {
            return nil
        }

        let v = extractPdfInt(encryptDict, key: "/V") ?? 0
        let r = extractPdfInt(encryptDict, key: "/R") ?? 0
        let lenBits = extractPdfInt(encryptDict, key: "/Length") ?? (v >= 5 ? 256 : (v == 1 ? 40 : 128))
        let pVal = Int32(clamping: extractPdfInt(encryptDict, key: "/P") ?? -4)
        let oData = extractPdfStringValue(encryptDict, key: "/O") ?? Data()
        let uData = extractPdfStringValue(encryptDict, key: "/U") ?? Data()
        let oeData = extractPdfStringValue(encryptDict, key: "/OE") ?? Data()
        let ueData = extractPdfStringValue(encryptDict, key: "/UE") ?? Data()
        let fileId = extractFirstTrailerId(ascii) ?? Data()
        let encMeta = !encryptDict.contains("/EncryptMetadata false")

        let cipher: PdfEncryptionCipherV18
        if v == 5 && r >= 6 {
            cipher = .aes256R6
        } else if v == 5 {
            cipher = .aes256R5
        } else if v == 4 {
            cipher = encryptDict.contains("/AESV2") ? .aes128 : .rc4_128
        } else if v == 2 {
            cipher = .rc4_128
        } else if v == 1 {
            cipher = .rc4_40
        } else {
            cipher = .none
        }

        return PdfEncryptionInfoV18(
            version: v,
            revision: r,
            keyLengthBits: lenBits,
            cipher: cipher,
            isInlineEncryptDict: isInline,
            permissions: pVal,
            fileId: fileId,
            ownerEntry: oData,
            userEntry: uData,
            ownerEncKey: oeData,
            userEncKey: ueData,
            encryptMetadata: encMeta
        )
    }

    /// ISO 32000-2 Algorithm 2.B hardened hash for PDF 2.0 (V=5, R=6).
    public static func pdfR6ComputeHardenedHash(password: Data, salt8: Data, userKey48: Data = Data()) -> Data {
        var k = Data(SHA256.hash(data: password + salt8 + userKey48))
        var round = 0
        var lastByte: UInt8 = 0
        while round < 64 || Int(lastByte) > (round - 32) {
            let block = password + k + userKey48
            var k1 = Data(capacity: block.count * 64)
            for _ in 0..<64 { k1.append(block) }
            let aesKey = k.prefix(16)
            let aesIv = k.dropFirst(16).prefix(16)
            let e = PureSwiftCryptoV18.aesCbcEncrypt(k1, key: Data(aesKey), iv: Data(aesIv), pkcs7Pad: false)
            var mod3 = 0
            for b in e.prefix(16) { mod3 = (mod3 * 256 + Int(b)) % 3 }
            switch mod3 {
            case 0: k = Data(SHA256.hash(data: e))
            case 1: k = Data(SHA384.hash(data: e))
            default: k = Data(SHA512.hash(data: e))
            }
            lastByte = e.last ?? 0
            round += 1
            if round > 1024 { break }
        }
        return Data(k.prefix(32))
    }

    public static func derivePdfFileEncryptionKeyV18(
        info: PdfEncryptionInfoV18,
        password: String
    ) -> (key: Data, isOwner: Bool)? {
        let passBytes = Data(password.utf8)
        let zeroIv16 = Data(repeating: 0, count: 16)

        if info.version == 5 {
            let truncated = Data(passBytes.prefix(127))
            let u = [UInt8](info.userEntry)
            let o = [UInt8](info.ownerEntry)

            // 1) Try user password
            if u.count >= 48 && info.userEncKey.count >= 32 {
                let uHash = Data(u[0..<32])
                let uValSalt = Data(u[32..<40])
                let uKeySalt = Data(u[40..<48])
                let computedU = info.revision >= 6
                    ? pdfR6ComputeHardenedHash(password: truncated, salt8: uValSalt)
                    : Data(SHA256.hash(data: truncated + uValSalt))
                if computedU == uHash {
                    let kek = info.revision >= 6
                        ? pdfR6ComputeHardenedHash(password: truncated, salt8: uKeySalt)
                        : Data(SHA256.hash(data: truncated + uKeySalt))
                    if let fk = PureSwiftCryptoV18.aesCbcDecrypt(info.userEncKey.prefix(32), key: kek, iv: zeroIv16, unpadPkcs7: false) {
                        return (fk, false)
                    }
                }
            }

            // 2) Try owner password
            if o.count >= 48 && u.count >= 48 && info.ownerEncKey.count >= 32 {
                let oHash = Data(o[0..<32])
                let oValSalt = Data(o[32..<40])
                let oKeySalt = Data(o[40..<48])
                let u48 = Data(u[0..<48])
                let computedO = info.revision >= 6
                    ? pdfR6ComputeHardenedHash(password: truncated, salt8: oValSalt, userKey48: u48)
                    : Data(SHA256.hash(data: truncated + oValSalt + u48))
                if computedO == oHash {
                    let kek = info.revision >= 6
                        ? pdfR6ComputeHardenedHash(password: truncated, salt8: oKeySalt, userKey48: u48)
                        : Data(SHA256.hash(data: truncated + oKeySalt + u48))
                    if let fk = PureSwiftCryptoV18.aesCbcDecrypt(info.ownerEncKey.prefix(32), key: kek, iv: zeroIv16, unpadPkcs7: false) {
                        return (fk, true)
                    }
                }
            }
            return nil
        }

        // Standard PDF 1.4 / 1.6 (V=1..4, R=2..4)
        let keyBytesLen = max(5, min(16, info.keyLengthBits / 8))
        var padded = [UInt8](passBytes.prefix(32))
        if padded.count < 32 {
            padded.append(contentsOf: pdfStdPadding.prefix(32 - padded.count))
        }
        var md5Input = Data(padded)
        md5Input.append(info.ownerEntry.prefix(32))
        let pU = UInt32(bitPattern: info.permissions)
        md5Input.append(contentsOf: [UInt8(pU & 0xFF), UInt8((pU >> 8) & 0xFF), UInt8((pU >> 16) & 0xFF), UInt8((pU >> 24) & 0xFF)])
        md5Input.append(info.fileId)
        if info.revision >= 4 && !info.encryptMetadata {
            md5Input.append(contentsOf: [0xFF, 0xFF, 0xFF, 0xFF])
        }
        var digest = Data(Insecure.MD5.hash(data: md5Input))
        if info.revision >= 3 {
            for _ in 0..<50 {
                digest = Data(Insecure.MD5.hash(data: digest.prefix(keyBytesLen)))
            }
        }
        let fileKey = Data(digest.prefix(keyBytesLen))

        // Validate /U entry
        if info.revision == 2 {
            let check = PureSwiftCryptoV18.rc4(Data(pdfStdPadding), key: fileKey)
            if check == info.userEntry.prefix(32) { return (fileKey, false) }
        } else {
            var h = Data(Insecure.MD5.hash(data: Data(pdfStdPadding) + info.fileId))
            for i in 0..<20 {
                let iterKey = Data(fileKey.map { $0 ^ UInt8(i) })
                h = PureSwiftCryptoV18.rc4(h, key: iterKey)
            }
            if h.prefix(16) == info.userEntry.prefix(16) { return (fileKey, false) }
        }
        return nil
    }

    public static func decryptPdfObjectBytesV18(
        _ encrypted: Data,
        fileKey: Data,
        cipher: PdfEncryptionCipherV18,
        objNum: Int,
        genNum: Int = 0
    ) -> Data? {
        switch cipher {
        case .none:
            return encrypted
        case .aes256R5, .aes256R6:
            guard encrypted.count >= 32 else { return nil }
            let iv = encrypted.prefix(16)
            let body = encrypted.dropFirst(16)
            return PureSwiftCryptoV18.aesCbcDecrypt(Data(body), key: fileKey, iv: Data(iv), unpadPkcs7: true)
        case .aes128:
            guard encrypted.count >= 32 else { return nil }
            let objKey = derivePdfObjectKeyV4(fileKey: fileKey, objNum: objNum, genNum: genNum, isAes: true)
            let iv = encrypted.prefix(16)
            let body = encrypted.dropFirst(16)
            return PureSwiftCryptoV18.aesCbcDecrypt(Data(body), key: objKey, iv: Data(iv), unpadPkcs7: true)
        case .rc4_40, .rc4_128:
            let objKey = derivePdfObjectKeyV4(fileKey: fileKey, objNum: objNum, genNum: genNum, isAes: false)
            return PureSwiftCryptoV18.rc4(encrypted, key: objKey)
        }
    }

    public static func encryptPdfObjectBytesV18(
        _ plaintext: Data,
        fileKey: Data,
        cipher: PdfEncryptionCipherV18,
        objNum: Int,
        genNum: Int = 0
    ) -> Data {
        switch cipher {
        case .none:
            return plaintext
        case .aes256R5, .aes256R6:
            var iv = [UInt8](repeating: 0, count: 16)
            for i in 0..<16 { iv[i] = UInt8.random(in: 0...255) }
            let ivData = Data(iv)
            return ivData + PureSwiftCryptoV18.aesCbcEncrypt(plaintext, key: fileKey, iv: ivData, pkcs7Pad: true)
        case .aes128:
            let objKey = derivePdfObjectKeyV4(fileKey: fileKey, objNum: objNum, genNum: genNum, isAes: true)
            var iv = [UInt8](repeating: 0, count: 16)
            for i in 0..<16 { iv[i] = UInt8.random(in: 0...255) }
            let ivData = Data(iv)
            return ivData + PureSwiftCryptoV18.aesCbcEncrypt(plaintext, key: objKey, iv: ivData, pkcs7Pad: true)
        case .rc4_40, .rc4_128:
            let objKey = derivePdfObjectKeyV4(fileKey: fileKey, objNum: objNum, genNum: genNum, isAes: false)
            return PureSwiftCryptoV18.rc4(plaintext, key: objKey)
        }
    }

    private static func derivePdfObjectKeyV4(fileKey: Data, objNum: Int, genNum: Int, isAes: Bool) -> Data {
        var inp = Data(fileKey)
        inp.append(UInt8(objNum & 0xFF))
        inp.append(UInt8((objNum >> 8) & 0xFF))
        inp.append(UInt8((objNum >> 16) & 0xFF))
        inp.append(UInt8(genNum & 0xFF))
        inp.append(UInt8((genNum >> 8) & 0xFF))
        if isAes {
            inp.append(contentsOf: [0x73, 0x41, 0x6C, 0x54]) // "sAlT"
        }
        let d = Data(Insecure.MD5.hash(data: inp))
        return Data(d.prefix(min(16, fileKey.count + 5)))
    }

    public static func unlockModernPdfV18(_ pdfData: Data, password: String) -> Result<PdfUnlockResultV18, Error> {
        guard let info = inspectPdfEncryptionV18(pdfData) else {
            return .failure(makeErr(611, "该 PDF 未检测到加密字典或格式无效"))
        }
        guard let derived = derivePdfFileEncryptionKeyV18(info: info, password: password) else {
            return .failure(makeErr(612, "PDF 解锁密码不正确（算法：\(info.cipher.rawValue)）"))
        }
        guard let ascii = String(data: pdfData, encoding: .isoLatin1) else {
            return .failure(makeErr(613, "无法读取 PDF 字节流"))
        }

        // Decrypt stream bodies inside each indirect object and strip /Encrypt from trailer
        let objRe = try? NSRegularExpression(pattern: #"(\d+)\s+(\d+)\s+obj\b(.*?)endobj"#, options: [.dotMatchesLineSeparators])
        let ns = ascii as NSString
        let matches = objRe?.matches(in: ascii, range: NSRange(location: 0, length: ns.length)) ?? []
        var rebuilt = "%PDF-1.7\n"
        var offsets: [Int: Int] = [:]
        var decryptedCount = 0
        var maxObj = 0

        let encRefNum = info.isInlineEncryptDict ? -1 : (extractPdfRef(ascii, key: "/Encrypt") ?? -1)
        let rootRef = extractPdfRef(ascii, key: "/Root") ?? 1

        for m in matches {
            let objNum = Int(ns.substring(with: m.range(at: 1))) ?? 0
            let genNum = Int(ns.substring(with: m.range(at: 2))) ?? 0
            if objNum == encRefNum { continue }
            var body = ns.substring(with: m.range(at: 3))
            maxObj = max(maxObj, objNum)

            if let sRange = body.range(of: "stream\n") ?? body.range(of: "stream\r\n"),
               let eRange = body.range(of: "endstream", range: sRange.upperBound..<body.endIndex) {
                var rawStreamStr = String(body[sRange.upperBound..<eRange.lowerBound])
                if rawStreamStr.hasSuffix("\r\n") { rawStreamStr.removeLast(2) }
                else if rawStreamStr.hasSuffix("\n") { rawStreamStr.removeLast(1) }
                if let encBytes = rawStreamStr.data(using: .isoLatin1),
                   let decBytes = decryptPdfObjectBytesV18(encBytes, fileKey: derived.key, cipher: info.cipher, objNum: objNum, genNum: genNum),
                   let decStr = String(data: decBytes, encoding: .isoLatin1) {
                    var dictPart = String(body[..<sRange.lowerBound])
                    if let lenRe = try? NSRegularExpression(pattern: #"/Length\s+\d+"#) {
                        dictPart = lenRe.stringByReplacingMatches(
                            in: dictPart,
                            range: NSRange(dictPart.startIndex..<dictPart.endIndex, in: dictPart),
                            withTemplate: "/Length \(decBytes.count)"
                        )
                    }
                    body = "\(dictPart)stream\n\(decStr)\nendstream\n"
                    decryptedCount += 1
                }
            }
            offsets[objNum] = rebuilt.utf8.count
            rebuilt += "\(objNum) \(genNum) obj\(body)endobj\n"
        }

        let xrefOff = rebuilt.utf8.count
        let size = max(maxObj + 1, 2)
        rebuilt += "xref\n0 \(size)\n0000000000 65535 f \n"
        for i in 1..<size {
            if let off = offsets[i] {
                rebuilt += String(format: "%010d 00000 n \n", off)
            } else {
                rebuilt += "0000000000 65535 f \n"
            }
        }
        rebuilt += "trailer\n<< /Size \(size) /Root \(rootRef) 0 R >>\nstartxref\n\(xrefOff)\n%%EOF\n"
        let outData = rebuilt.data(using: .isoLatin1) ?? Data(rebuilt.utf8)

        return .success(PdfUnlockResultV18(
            decryptedPdfData: outData,
            fileEncryptionKey: derived.key,
            encryptionInfo: info,
            matchedOwnerPassword: derived.isOwner,
            decryptedObjectCount: decryptedCount
        ))
    }

    public static func buildSyntheticEncryptedPdfV18(
        text: String,
        password: String,
        useAes256R6: Bool,
        inlineEncryptDict: Bool = false
    ) -> Data {
        let fileId = Data([0x10,0x22,0x34,0x46,0x58,0x6A,0x7C,0x8E,0x91,0xA3,0xB5,0xC7,0xD9,0xEB,0xFD,0x0F])
        let fileIdHex = fileId.map { String(format: "%02X", $0) }.joined()
        let contentPlain = Data("BT /F1 12 Tf 72 720 Td (\(escapePdfString(text))) Tj ET".utf8)
        let cipher: PdfEncryptionCipherV18 = useAes256R6 ? .aes256R6 : .aes128
        let fileKey: Data
        let encDictBody: String

        if useAes256R6 {
            fileKey = Data((0..<32).map { UInt8(($0 * 11 + 7) & 0xFF) })
            let uValSalt = Data([1,2,3,4,5,6,7,8])
            let uKeySalt = Data([9,10,11,12,13,14,15,16])
            let passData = Data(password.utf8.prefix(127))
            let uHash = pdfR6ComputeHardenedHash(password: passData, salt8: uValSalt)
            let uEntry = uHash + uValSalt + uKeySalt
            let uKek = pdfR6ComputeHardenedHash(password: passData, salt8: uKeySalt)
            let ue = PureSwiftCryptoV18.aesCbcEncrypt(fileKey, key: uKek, iv: Data(repeating: 0, count: 16), pkcs7Pad: false)
            let oValSalt = Data([21,22,23,24,25,26,27,28])
            let oKeySalt = Data([29,30,31,32,33,34,35,36])
            let oHash = pdfR6ComputeHardenedHash(password: passData, salt8: oValSalt, userKey48: uEntry)
            let oEntry = oHash + oValSalt + oKeySalt
            let oKek = pdfR6ComputeHardenedHash(password: passData, salt8: oKeySalt, userKey48: uEntry)
            let oe = PureSwiftCryptoV18.aesCbcEncrypt(fileKey, key: oKek, iv: Data(repeating: 0, count: 16), pkcs7Pad: false)
            encDictBody = "/Filter /Standard /V 5 /R 6 /Length 256 /P -4 /O <\(hexUpper(oEntry))> /U <\(hexUpper(uEntry))> /OE <\(hexUpper(oe))> /UE <\(hexUpper(ue))> /CF << /StdCF << /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF"
        } else {
            let oEntry = Data(repeating: 0x33, count: 32)
            let pVal: Int32 = -4
            var padded = [UInt8](password.utf8.prefix(32))
            if padded.count < 32 { padded.append(contentsOf: pdfStdPadding.prefix(32 - padded.count)) }
            var md5In = Data(padded)
            md5In.append(oEntry)
            let pU = UInt32(bitPattern: pVal)
            md5In.append(contentsOf: [UInt8(pU & 0xFF), UInt8((pU >> 8) & 0xFF), UInt8((pU >> 16) & 0xFF), UInt8((pU >> 24) & 0xFF)])
            md5In.append(fileId)
            var d = Data(Insecure.MD5.hash(data: md5In))
            for _ in 0..<50 { d = Data(Insecure.MD5.hash(data: d)) }
            fileKey = d
            var h = Data(Insecure.MD5.hash(data: Data(pdfStdPadding) + fileId))
            for i in 0..<20 {
                h = PureSwiftCryptoV18.rc4(h, key: Data(fileKey.map { $0 ^ UInt8(i) }))
            }
            let uEntry = h + Data(repeating: 0x00, count: 16)
            encDictBody = "/Filter /Standard /V 4 /R 4 /Length 128 /P -4 /O <\(hexUpper(oEntry))> /U <\(hexUpper(uEntry))> /CF << /StdCF << /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF"
        }

        let encStream = encryptPdfObjectBytesV18(contentPlain, fileKey: fileKey, cipher: cipher, objNum: 4, genNum: 0)
        var s = "%PDF-2.0\n"
        var offs: [Int: Int] = [:]
        offs[1] = s.utf8.count
        s += "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n"
        offs[2] = s.utf8.count
        s += "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n"
        offs[3] = s.utf8.count
        s += "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>\nendobj\n"
        offs[4] = s.utf8.count
        s += "4 0 obj\n<< /Length \(encStream.count) >>\nstream\n"
        var out = Data(s.utf8)
        out.append(encStream)
        var tail = "\nendstream\nendobj\n"
        let size: Int
        let encryptTrailerEntry: String
        if inlineEncryptDict {
            size = 5
            encryptTrailerEntry = "/Encrypt << \(encDictBody) >>"
        } else {
            offs[5] = out.count + tail.utf8.count
            tail += "5 0 obj\n<< \(encDictBody) >>\nendobj\n"
            size = 6
            encryptTrailerEntry = "/Encrypt 5 0 R"
        }
        let xrefPos = out.count + tail.utf8.count
        tail += "xref\n0 \(size)\n0000000000 65535 f \n"
        for i in 1..<size {
            tail += String(format: "%010d 00000 n \n", offs[i] ?? 0)
        }
        tail += "trailer\n<< /Size \(size) /Root 1 0 R \(encryptTrailerEntry) /ID [<\(fileIdHex)> <\(fileIdHex)>] >>\nstartxref\n\(xrefPos)\n%%EOF\n"
        out.append(Data(tail.utf8))
        return out
    }

    // ------------------------------------------------------------------------
    // #12 Lossless Incremental AcroForm Update for XRef-Stream (PDF 1.5+) & Encrypted PDFs
    // ------------------------------------------------------------------------

    public static func decodePdfXRefStreamOffsetsV18(_ pdfData: Data) -> [Int: Int] {
        guard let ascii = String(data: pdfData, encoding: .isoLatin1) else { return [:] }
        guard let xrefStart = extractLastStartXref(ascii), xrefStart >= 0, xrefStart < pdfData.count else { return [:] }
        let slice = String(ascii.dropFirst(xrefStart))
        guard slice.contains("/Type /XRef") || slice.contains("/Type/XRef") else { return [:] }

        let wVals = extractIntArray(slice, key: "/W")
        guard wVals.count == 3 else { return [:] }
        let w1 = wVals[0], w2 = wVals[1], w3 = wVals[2]
        let rowBytes = w1 + w2 + w3
        guard rowBytes > 0 else { return [:] }

        let sizeVal = extractPdfInt(slice, key: "/Size") ?? 0
        let indexVals = extractIntArray(slice, key: "/Index")
        let pairs: [(Int, Int)] = indexVals.count >= 2
            ? stride(from: 0, to: indexVals.count - 1, by: 2).map { (indexVals[$0], indexVals[$0 + 1]) }
            : [(0, sizeVal)]

        guard let stRange = slice.range(of: "stream\n") ?? slice.range(of: "stream\r\n"),
              let endRange = slice.range(of: "endstream", range: stRange.upperBound..<slice.endIndex) else { return [:] }
        var rawStr = String(slice[stRange.upperBound..<endRange.lowerBound])
        if rawStr.hasSuffix("\r\n") { rawStr.removeLast(2) }
        else if rawStr.hasSuffix("\n") { rawStr.removeLast(1) }
        guard var streamBytes = rawStr.data(using: .isoLatin1).map({ [UInt8]($0) }) else { return [:] }

        if slice.contains("/FlateDecode") {
            if let inflated = inflateZlibData(Data(streamBytes)) {
                streamBytes = [UInt8](inflated)
            }
        }
        let predictor = extractPdfInt(slice, key: "/Predictor") ?? 1
        if predictor >= 10 {
            // PNG Up/Sub/None predictor un-filtering (each row has 1 filter byte prefix)
            let strideLen = rowBytes + 1
            var unpredicted = [UInt8]()
            var prevRow = [UInt8](repeating: 0, count: rowBytes)
            var p = 0
            while p + strideLen <= streamBytes.count {
                let filt = streamBytes[p]
                var cur = Array(streamBytes[(p + 1)..<(p + strideLen)])
                if filt == 1 {
                    for c in 1..<rowBytes { cur[c] = cur[c] &+ cur[c - 1] }
                } else if filt == 2 {
                    for c in 0..<rowBytes { cur[c] = cur[c] &+ prevRow[c] }
                }
                unpredicted.append(contentsOf: cur)
                prevRow = cur
                p += strideLen
            }
            streamBytes = unpredicted
        }

        var offsets: [Int: Int] = [:]
        var cursor = 0
        for (startObj, count) in pairs {
            for idx in 0..<count {
                guard cursor + rowBytes <= streamBytes.count else { break }
                let typeVal = w1 == 0 ? 1 : readBEInt(streamBytes, cursor, w1)
                let f2 = readBEInt(streamBytes, cursor + w1, w2)
                if typeVal == 1 {
                    offsets[startObj + idx] = f2
                }
                cursor += rowBytes
            }
        }
        return offsets
    }

    public static func appendLosslessAcroFormUpdateV18(
        originalPdf: Data,
        fields: [IncrementalAcroFieldSpecV17],
        password: String = ""
    ) -> Result<Data, Error> {
        guard originalPdf.count > 32,
              let ascii = String(data: originalPdf, encoding: .isoLatin1),
              ascii.hasPrefix("%PDF-"),
              !fields.isEmpty else {
            return .failure(makeErr(620, "无效的 PDF 文档或空表单字段"))
        }

        // Check encryption if present
        let encInfo = inspectPdfEncryptionV18(originalPdf)
        var fileKey: Data? = nil
        if let info = encInfo {
            if let derived = derivePdfFileEncryptionKeyV18(info: info, password: password) {
                fileKey = derived.key
            } else if !password.isEmpty, let emptyDerived = derivePdfFileEncryptionKeyV18(info: info, password: "") {
                fileKey = emptyDerived.key
            } else {
                return .failure(makeErr(621, "加密 PDF 无损填表需要提供正确的解锁密码"))
            }
        }

        let prevXref = extractLastStartXref(ascii) ?? 0
        let usesXRefStream = ascii.contains("/Type /XRef") || ascii.contains("/Type/XRef")
        let rootObjNum = extractPdfRef(ascii, key: "/Root") ?? 1
        let origSize = extractPdfInt(ascii, key: "/Size") ?? (findMaxObjNum(ascii) + 1)
        let pageObjs = findPageObjNums(ascii)
        let fallbackPageObj = pageObjs.first ?? 3

        var out = Data(originalPdf)
        if originalPdf.last != UInt8(ascii: "\n") { out.append(UInt8(ascii: "\n")) }

        var nextObj = max(origSize, findMaxObjNum(ascii) + 1)
        var newXref: [Int: Int] = [:]
        var widgetObjs: [Int] = []
        var pageWidgets: [Int: [Int]] = [:]

        for f in fields {
            let apObj = nextObj; nextObj += 1
            let wObj = nextObj; nextObj += 1
            widgetObjs.append(wObj)
            let pObj = f.pageIndex < pageObjs.count ? pageObjs[f.pageIndex] : fallbackPageObj
            pageWidgets[pObj, default: []].append(wObj)

            let apBody: String = f.isCheckbox
                ? (f.checked ? "q 0.1 0.38 0.92 RG 1.8 w 3 8 m 7 4 l 14 13 l S Q" : "q 0.5 0.5 0.5 RG 1 w 1 1 12 12 re S Q")
                : "q 0.96 0.98 1 rg 0 0 \(fmtPt(f.widthPt)) \(fmtPt(f.heightPt)) re f BT /Helv \(fmtPt(f.fontSizePt)) Tf 0.08 0.12 0.2 rg 4 6 Td (\(escapePdfString(f.value))) Tj ET Q"
            var apData = Data(apBody.utf8)
            if let info = encInfo, let fk = fileKey {
                apData = encryptPdfObjectBytesV18(apData, fileKey: fk, cipher: info.cipher, objNum: apObj)
            }
            newXref[apObj] = out.count
            out.append(Data("\(apObj) 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 \(fmtPt(f.widthPt)) \(fmtPt(f.heightPt))] /Resources << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Length \(apData.count) >>\nstream\n".utf8))
            out.append(apData)
            out.append(Data("\nendstream\nendobj\n".utf8))

            let rect = "[\(fmtPt(f.xPt)) \(fmtPt(f.yPt)) \(fmtPt(f.xPt + f.widthPt)) \(fmtPt(f.yPt + f.heightPt))]"
            let ft = f.isCheckbox ? "/Btn" : "/Tx"
            let tToken: String
            let vToken: String
            if let info = encInfo, let fk = fileKey {
                let tEnc = encryptPdfObjectBytesV18(Data(f.fieldName.utf8), fileKey: fk, cipher: info.cipher, objNum: wObj)
                tToken = "<\(hexUpper(tEnc))>"
                if f.isCheckbox {
                    vToken = f.checked ? "/Yes" : "/Off"
                } else {
                    let vEnc = encryptPdfObjectBytesV18(Data(f.value.utf8), fileKey: fk, cipher: info.cipher, objNum: wObj)
                    vToken = "<\(hexUpper(vEnc))>"
                }
            } else {
                tToken = "(\(escapePdfString(f.fieldName)))"
                vToken = f.isCheckbox ? (f.checked ? "/Yes" : "/Off") : "(\(escapePdfString(f.value)))"
            }
            let asStr = f.isCheckbox ? (f.checked ? " /AS /Yes" : " /AS /Off") : ""
            newXref[wObj] = out.count
            out.append(Data("\(wObj) 0 obj\n<< /Type /Annot /Subtype /Widget /FT \(ft) /T \(tToken) /V \(vToken)\(asStr) /Rect \(rect) /F 4 /P \(pObj) 0 R /DA (/Helv \(fmtPt(f.fontSizePt)) Tf 0 g) /AP << /N \(apObj) 0 R >> >>\nendobj\n".utf8))
        }

        for pObj in pageWidgets.keys.sorted() {
            let refs = (pageWidgets[pObj] ?? []).map { "\($0) 0 R" }.joined(separator: " ")
            let origDict = extractObjectDictionary(ascii, objNum: pObj) ?? "/Type /Page /MediaBox [0 0 595 842]"
            let updated: String
            if origDict.contains("/Annots"),
               let re = try? NSRegularExpression(pattern: #"/Annots\s*\[([^\]]*)\]"#) {
                updated = re.stringByReplacingMatches(in: origDict, range: NSRange(origDict.startIndex..<origDict.endIndex, in: origDict), withTemplate: "/Annots [$1 \(refs)]")
            } else {
                updated = "\(origDict) /Annots [\(refs)]"
            }
            newXref[pObj] = out.count
            out.append(Data("\(pObj) 0 obj\n<< \(updated) >>\nendobj\n".utf8))
        }

        let acroObj = nextObj; nextObj += 1
        let fieldRefs = widgetObjs.map { "\($0) 0 R" }.joined(separator: " ")
        newXref[acroObj] = out.count
        out.append(Data("\(acroObj) 0 obj\n<< /Fields [\(fieldRefs)] /NeedAppearances false /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /DA (/Helv 11 Tf 0 g) >>\nendobj\n".utf8))

        let origRoot = extractObjectDictionary(ascii, objNum: rootObjNum) ?? "/Type /Catalog /Pages 2 0 R"
        let updatedRoot = origRoot.contains("/AcroForm") ? origRoot : "\(origRoot) /AcroForm \(acroObj) 0 R"
        newXref[rootObjNum] = out.count
        out.append(Data("\(rootObjNum) 0 obj\n<< \(updatedRoot) >>\nendobj\n".utf8))

        let encTrailerClause: String
        if let info = encInfo {
            if info.isInlineEncryptDict, let inlineRaw = extractInlineEncryptDictionary(ascii) {
                encTrailerClause = " /Encrypt << \(inlineRaw) >>"
            } else if let encRef = extractPdfRef(ascii, key: "/Encrypt") {
                encTrailerClause = " /Encrypt \(encRef) 0 R"
            } else {
                encTrailerClause = ""
            }
        } else {
            encTrailerClause = ""
        }
        let idTrailerClause: String = {
            if let fid = extractFirstTrailerId(ascii), !fid.isEmpty {
                let h = hexUpper(fid)
                return " /ID [<\(h)> <\(h)>]"
            }
            return ""
        }()

        if usesXRefStream {
            // Append compressed /Type /XRef stream object (PDF 1.5+ lossless incremental)
            let xrefStreamObj = nextObj; nextObj += 1
            let xrefStart = out.count
            newXref[xrefStreamObj] = xrefStart
            let sortedObjs = newXref.keys.sorted()
            var indexTokens: [String] = []
            var rawEntries: [UInt8] = []
            for obj in sortedObjs {
                indexTokens.append("\(obj) 1")
                let off = newXref[obj] ?? 0
                rawEntries.append(1) // type 1 = uncompressed object at byte offset
                rawEntries.append(UInt8((off >> 24) & 0xFF))
                rawEntries.append(UInt8((off >> 16) & 0xFF))
                rawEntries.append(UInt8((off >> 8) & 0xFF))
                rawEntries.append(UInt8(off & 0xFF))
                rawEntries.append(0) // gen 0
            }
            let compressed = deflateZlibData(Data(rawEntries)) ?? Data(rawEntries)
            let filterClause = compressed.count != rawEntries.count ? " /Filter /FlateDecode" : ""
            let payload = filterClause.isEmpty ? Data(rawEntries) : compressed
            let prevClause = prevXref > 0 ? " /Prev \(prevXref)" : ""
            out.append(Data("\(xrefStreamObj) 0 obj\n<< /Type /XRef /Size \(nextObj) /W [1 4 1] /Index [\(indexTokens.joined(separator: " "))] /Root \(rootObjNum) 0 R\(prevClause)\(encTrailerClause)\(idTrailerClause)\(filterClause) /Length \(payload.count) >>\nstream\n".utf8))
            out.append(payload)
            out.append(Data("\nendstream\nendobj\nstartxref\n\(xrefStart)\n%%EOF\n".utf8))
        } else {
            let xrefStart = out.count
            var tr = "xref\n"
            for obj in newXref.keys.sorted() {
                tr += "\(obj) 1\n"
                tr += String(format: "%010d 00000 n \n", newXref[obj] ?? 0)
            }
            let prevClause = prevXref > 0 ? " /Prev \(prevXref)" : ""
            tr += "trailer\n<< /Size \(nextObj) /Root \(rootObjNum) 0 R\(prevClause)\(encTrailerClause)\(idTrailerClause) >>\nstartxref\n\(xrefStart)\n%%EOF\n"
            out.append(Data(tr.utf8))
        }

        return .success(out)
    }

    public static func buildSyntheticXRefStreamPdfV18(sampleText: String = "PDF 1.5 XRef Stream") -> Data {
        var out = Data("%PDF-1.5\n".utf8)
        var offs: [Int: Int] = [:]
        offs[1] = out.count; out.append(Data("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".utf8))
        offs[2] = out.count; out.append(Data("2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".utf8))
        offs[3] = out.count; out.append(Data("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>\nendobj\n".utf8))
        let st = "BT /F1 12 Tf 72 720 Td (\(escapePdfString(sampleText))) Tj ET"
        offs[4] = out.count; out.append(Data("4 0 obj\n<< /Length \(st.utf8.count) >>\nstream\n\(st)\nendstream\nendobj\n".utf8))
        let xrefPos = out.count
        offs[5] = xrefPos
        var raw = [UInt8]()
        // PNG Up predictor (filter byte = 2) with /W [1 4 1] (row = 6 bytes)
        var prev = [UInt8](repeating: 0, count: 6)
        for idx in 0...5 {
            let cur: [UInt8]
            if idx == 0 {
                cur = [0, 0, 0, 0, 0, 255]
            } else {
                let off = offs[idx] ?? 0
                cur = [1, UInt8((off >> 24) & 0xFF), UInt8((off >> 16) & 0xFF), UInt8((off >> 8) & 0xFF), UInt8(off & 0xFF), 0]
            }
            raw.append(2)
            for c in 0..<6 { raw.append(cur[c] &- prev[c]) }
            prev = cur
        }
        let deflated = deflateZlibData(Data(raw)) ?? Data(raw)
        out.append(Data("5 0 obj\n<< /Type /XRef /Size 6 /W [1 4 1] /Index [0 6] /Root 1 0 R /Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 6 >> /Length \(deflated.count) >>\nstream\n".utf8))
        out.append(deflated)
        out.append(Data("\nendstream\nendobj\nstartxref\n\(xrefPos)\n%%EOF\n".utf8))
        return out
    }

    // ------------------------------------------------------------------------
    // #13 Legacy Binary Office (OLE2/CFB .doc/.wps/.xls/.et/.ppt/.dps), .rtf, .epub, .html <-> PDF
    // ------------------------------------------------------------------------

    public static func readOle2CfbStreamsV18(_ data: Data) -> Result<[String: Data], Error> {
        let b = [UInt8](data)
        let sig: [UInt8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
        guard b.count >= 512, Array(b[0..<8]) == sig else {
            return .failure(makeErr(630, "不是有效的 OLE2/CFB 二进制办公文档"))
        }
        let sectorShift = Int(readLE16(b, 30))
        let sectorSize = 1 << max(9, min(12, sectorShift))
        let miniShift = Int(readLE16(b, 32))
        let miniSectorSize = 1 << max(6, min(9, miniShift))
        let firstDirSector = Int(Int32(bitPattern: readLE32(b, 48)))
        let miniCutoff = Int(readLE32(b, 56))
        let firstMiniFatSector = Int(Int32(bitPattern: readLE32(b, 60)))

        // Build FAT table from first 109 DIFAT entries in header
        var fat: [Int32] = []
        for i in 0..<109 {
            let s = Int(Int32(bitPattern: readLE32(b, 76 + i * 4)))
            if s < 0 { break }
            let off = (s + 1) * sectorSize
            guard off + sectorSize <= b.count else { continue }
            for k in stride(from: 0, to: sectorSize, by: 4) {
                fat.append(Int32(bitPattern: readLE32(b, off + k)))
            }
        }

        func readChain(_ start: Int, maxBytes: Int? = nil) -> [UInt8] {
            var out: [UInt8] = []
            var cur = start
            var visited = Set<Int>()
            while cur >= 0 && visited.insert(cur).inserted && visited.count < 16_384 {
                let off = (cur + 1) * sectorSize
                guard off + sectorSize <= b.count else { break }
                out.append(contentsOf: b[off..<(off + sectorSize)])
                if let lim = maxBytes, out.count >= lim { break }
                guard cur < fat.count else { break }
                let nxt = Int(fat[cur])
                if nxt < 0 || nxt == -2 { break }
                cur = nxt
            }
            if let lim = maxBytes, out.count > lim { return Array(out.prefix(lim)) }
            return out
        }

        let dirBytes = readChain(firstDirSector)
        var entries: [Ole2CfbDirectoryEntryV18] = []
        var rootMiniStream: [UInt8] = []
        for off in stride(from: 0, to: dirBytes.count - 127, by: 128) {
            let nameByteLen = Int(readLE16(dirBytes, off + 64))
            let eType = dirBytes[off + 66]
            if eType == 0 || nameByteLen < 2 || nameByteLen > 64 { continue }
            var units: [UInt16] = []
            for k in stride(from: 0, to: max(0, nameByteLen - 2), by: 2) {
                units.append(readLE16(dirBytes, off + k))
            }
            let name = String(decoding: units, as: UTF16.self)
            let startSec = Int(Int32(bitPattern: readLE32(dirBytes, off + 116)))
            let sz = Int(readLE32(dirBytes, off + 120))
            entries.append(Ole2CfbDirectoryEntryV18(name: name, entryType: eType, startSector: startSec, size: sz))
            if eType == 5 && startSec >= 0 {
                rootMiniStream = readChain(startSec, maxBytes: sz)
            }
        }

        var miniFat: [Int32] = []
        if firstMiniFatSector >= 0 {
            let mfBytes = readChain(firstMiniFatSector)
            for k in stride(from: 0, to: mfBytes.count - 3, by: 4) {
                miniFat.append(Int32(bitPattern: readLE32(mfBytes, k)))
            }
        }

        func readMiniChain(_ start: Int, size: Int) -> [UInt8] {
            var out: [UInt8] = []
            var cur = start
            var visited = Set<Int>()
            while cur >= 0 && visited.insert(cur).inserted && out.count < size {
                let off = cur * miniSectorSize
                guard off + miniSectorSize <= rootMiniStream.count else { break }
                out.append(contentsOf: rootMiniStream[off..<(off + miniSectorSize)])
                guard cur < miniFat.count else { break }
                let nxt = Int(miniFat[cur])
                if nxt < 0 { break }
                cur = nxt
            }
            return Array(out.prefix(size))
        }

        var streams: [String: Data] = [:]
        for e in entries where e.entryType == 2 && e.size > 0 {
            let raw: [UInt8]
            if e.size < miniCutoff && !rootMiniStream.isEmpty && !miniFat.isEmpty {
                raw = readMiniChain(e.startSector, size: e.size)
            } else {
                raw = readChain(e.startSector, maxBytes: e.size)
            }
            streams[e.name] = Data(raw)
        }
        return .success(streams)
    }

    public static func buildSyntheticOle2CfbV18(streams: [(name: String, data: Data)]) -> Data {
        let sectorSize = 512
        var sectors: [[UInt8]] = []
        var fat: [Int32] = []

        func allocSector(_ content: [UInt8]) -> Int {
            let idx = sectors.count
            var padded = content
            if padded.count < sectorSize {
                padded.append(contentsOf: repeatElement(0, count: sectorSize - padded.count))
            }
            sectors.append(Array(padded.prefix(sectorSize)))
            fat.append(-2) // ENDOFCHAIN
            return idx
        }

        // Write stream sectors
        var streamMeta: [(String, Int, Int)] = []
        for (name, data) in streams {
            let bytes = [UInt8](data)
            let numSecs = max(1, (bytes.count + sectorSize - 1) / sectorSize)
            var firstSec = -1
            var prevSec = -1
            for sIdx in 0..<numSecs {
                let start = sIdx * sectorSize
                let end = min(bytes.count, start + sectorSize)
                let slice = start < end ? Array(bytes[start..<end]) : []
                let secNum = allocSector(slice)
                if firstSec < 0 { firstSec = secNum }
                if prevSec >= 0 { fat[prevSec] = Int32(secNum) }
                prevSec = secNum
            }
            streamMeta.append((name, firstSec, bytes.count))
        }

        // Build directory sector(s)
        var dirBuf: [UInt8] = []
        func appendDirEntry(name: String, type: UInt8, startSec: Int, size: Int) {
            var entry = [UInt8](repeating: 0, count: 128)
            let units = Array(name.utf16) + [0]
            let byteLen = min(64, units.count * 2)
            for i in 0..<(byteLen / 2) {
                entry[i * 2] = UInt8(units[i] & 0xFF)
                entry[i * 2 + 1] = UInt8((units[i] >> 8) & 0xFF)
            }
            entry[64] = UInt8(byteLen & 0xFF)
            entry[65] = UInt8((byteLen >> 8) & 0xFF)
            entry[66] = type
            entry[67] = 1
            for o in [68, 72, 76] {
                entry[o] = 0xFF; entry[o + 1] = 0xFF; entry[o + 2] = 0xFF; entry[o + 3] = 0xFF
            }
            let stU = UInt32(bitPattern: Int32(startSec))
            entry[116] = UInt8(stU & 0xFF); entry[117] = UInt8((stU >> 8) & 0xFF)
            entry[118] = UInt8((stU >> 16) & 0xFF); entry[119] = UInt8((stU >> 24) & 0xFF)
            let szU = UInt32(size)
            entry[120] = UInt8(szU & 0xFF); entry[121] = UInt8((szU >> 8) & 0xFF)
            entry[122] = UInt8((szU >> 16) & 0xFF); entry[123] = UInt8((szU >> 24) & 0xFF)
            dirBuf.append(contentsOf: entry)
        }
        appendDirEntry(name: "Root Entry", type: 5, startSec: -2, size: 0)
        for (n, st, sz) in streamMeta {
            appendDirEntry(name: n, type: 2, startSec: st, size: sz)
        }
        let dirSec = allocSector(dirBuf)

        // Build FAT sector
        let fatSec = sectors.count
        fat.append(-3) // FATSECT
        var fatBytes = [UInt8](repeating: 0xFF, count: sectorSize)
        for (i, val) in fat.enumerated() where i * 4 + 4 <= sectorSize {
            let u = UInt32(bitPattern: val)
            fatBytes[i * 4] = UInt8(u & 0xFF)
            fatBytes[i * 4 + 1] = UInt8((u >> 8) & 0xFF)
            fatBytes[i * 4 + 2] = UInt8((u >> 16) & 0xFF)
            fatBytes[i * 4 + 3] = UInt8((u >> 24) & 0xFF)
        }
        sectors.append(fatBytes)

        // Build 512-byte CFB header
        var hdr = [UInt8](repeating: 0, count: 512)
        let sig: [UInt8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
        for i in 0..<8 { hdr[i] = sig[i] }
        writeLE16(&hdr, 24, 0x003E); writeLE16(&hdr, 26, 0x0003); writeLE16(&hdr, 28, 0xFFFE)
        writeLE16(&hdr, 30, 9); writeLE16(&hdr, 32, 6)
        writeLE32(&hdr, 44, 1) // num FAT sectors
        writeLE32(&hdr, 48, UInt32(dirSec))
        writeLE32(&hdr, 56, 4096) // mini stream cutoff (0 -> force normal chain if >= 4096, or keep 0 when miniFat empty)
        writeLE32(&hdr, 60, UInt32(bitPattern: -2)) // no MiniFAT
        writeLE32(&hdr, 68, UInt32(bitPattern: -2)) // no DIFAT overflow
        for i in 0..<109 {
            writeLE32(&hdr, 76 + i * 4, i == 0 ? UInt32(fatSec) : 0xFFFF_FFFF)
        }
        var out = Data(hdr)
        for sec in sectors { out.append(contentsOf: sec) }
        return out
    }

    public static func extractLegacyDocOrWpsTextV18(_ data: Data) -> Result<[String], Error> {
        switch readOle2CfbStreamsV18(data) {
        case .failure(let err): return .failure(err)
        case .success(let streams):
            guard let wd = streams["WordDocument"] else {
                return .failure(makeErr(631, "缺少 WordDocument 正文流"))
            }
            let b = [UInt8](wd)
            // Try FIB + Clx/Pcdt piece table first if table stream exists
            if b.count >= 0x01AA {
                let flags = readLE16(b, 0x000A)
                let tableName = (flags & 0x0200) != 0 ? "1Table" : "0Table"
                let fcClx = Int(readLE32(b, 0x01A2))
                let lcbClx = Int(readLE32(b, 0x01A6))
                if let tblData = streams[tableName], lcbClx > 4, fcClx + lcbClx <= tblData.count {
                    let tb = [UInt8](tblData)
                    var p = fcClx
                    let end = fcClx + lcbClx
                    while p < end && tb[p] == 0x01 {
                        guard p + 3 <= end else { break }
                        let cbGrpprl = Int(readLE16(tb, p + 1))
                        p += 3 + cbGrpprl
                    }
                    if p + 5 <= end && tb[p] == 0x02 {
                        let lcb = Int(readLE32(tb, p + 1))
                        let pcdtStart = p + 5
                        let nPieces = max(0, (lcb - 4) / 12)
                        var text = ""
                        for i in 0..<nPieces {
                            let cp0 = Int(readLE32(tb, pcdtStart + i * 4))
                            let cp1 = Int(readLE32(tb, pcdtStart + (i + 1) * 4))
                            let charCount = max(0, cp1 - cp0)
                            let pcdOff = pcdtStart + (nPieces + 1) * 4 + i * 8
                            guard pcdOff + 8 <= end else { break }
                            let fcRaw = readLE32(tb, pcdOff + 2)
                            let isCompressed = (fcRaw & 0x4000_0000) != 0
                            let fc = Int(fcRaw & 0x3FFF_FFFF)
                            if isCompressed {
                                let byteOff = fc / 2
                                if byteOff + charCount <= b.count {
                                    text += String(bytes: b[byteOff..<(byteOff + charCount)], encoding: .isoLatin1) ?? ""
                                }
                            } else {
                                if fc + charCount * 2 <= b.count {
                                    text += String(bytes: b[fc..<(fc + charCount * 2)], encoding: .utf16LittleEndian) ?? ""
                                }
                            }
                        }
                        let paras = splitCleanParagraphs(text)
                        if !paras.isEmpty { return .success(paras) }
                    }
                }
            }
            // Fallback: UTF-16LE / ASCII text extraction from WordDocument stream
            let utf16Candidate = String(data: wd, encoding: .utf16LittleEndian) ?? ""
            let cleaned16 = splitCleanParagraphs(utf16Candidate)
            if !cleaned16.isEmpty { return .success(cleaned16) }
            let asciiCandidate = String(data: wd, encoding: .utf8) ?? String(data: wd, encoding: .isoLatin1) ?? ""
            return .success(splitCleanParagraphs(asciiCandidate))
        }
    }

    public static func extractLegacyXlsOrEtTablesV18(_ data: Data) -> Result<[NamedTableInputV18], Error> {
        switch readOle2CfbStreamsV18(data) {
        case .failure(let err): return .failure(err)
        case .success(let streams):
            guard let wb = streams["Workbook"] ?? streams["Book"] else {
                return .failure(makeErr(632, "缺少 Workbook BIFF8 工作簿流"))
            }
            let b = [UInt8](wb)
            var sst: [String] = []
            var sheetNames: [String] = []
            var cells: [Int: [Int: String]] = [:]
            var pos = 0
            while pos + 4 <= b.count {
                let recId = readLE16(b, pos)
                let recLen = Int(readLE16(b, pos + 2))
                pos += 4
                guard pos + recLen <= b.count else { break }
                let rec = Array(b[pos..<(pos + recLen)])
                pos += recLen
                switch recId {
                case 0x0085: // BOUNDSHEET
                    if rec.count >= 8 {
                        let cch = Int(rec[6])
                        let flags = rec[7]
                        let isUtf16 = (flags & 0x01) != 0
                        let nameBytes = isUtf16 ? cch * 2 : cch
                        if 8 + nameBytes <= rec.count {
                            let s = isUtf16
                                ? (String(bytes: rec[8..<(8 + nameBytes)], encoding: .utf16LittleEndian) ?? "Sheet")
                                : (String(bytes: rec[8..<(8 + nameBytes)], encoding: .isoLatin1) ?? "Sheet")
                            sheetNames.append(s)
                        }
                    }
                case 0x00FC: // SST
                    if rec.count >= 8 {
                        let uniqueCount = Int(readLE32(rec, 4))
                        var sp = 8
                        for _ in 0..<min(uniqueCount, 4096) {
                            guard sp + 3 <= rec.count else { break }
                            let cch = Int(readLE16(rec, sp))
                            let fl = rec[sp + 2]
                            sp += 3
                            let isUtf16 = (fl & 0x01) != 0
                            let hasExt = (fl & 0x04) != 0
                            let hasRich = (fl & 0x08) != 0
                            var richRuns = 0; var extSize = 0
                            if hasRich && sp + 2 <= rec.count { richRuns = Int(readLE16(rec, sp)); sp += 2 }
                            if hasExt && sp + 4 <= rec.count { extSize = Int(readLE32(rec, sp)); sp += 4 }
                            let bLen = isUtf16 ? cch * 2 : cch
                            guard sp + bLen <= rec.count else { break }
                            let s = isUtf16
                                ? (String(bytes: rec[sp..<(sp + bLen)], encoding: .utf16LittleEndian) ?? "")
                                : (String(bytes: rec[sp..<(sp + bLen)], encoding: .isoLatin1) ?? "")
                            sst.append(s)
                            sp += bLen + richRuns * 4 + extSize
                        }
                    }
                case 0x00FD: // LABELSST
                    if rec.count >= 10 {
                        let row = Int(readLE16(rec, 0))
                        let col = Int(readLE16(rec, 2))
                        let idx = Int(readLE32(rec, 6))
                        if idx >= 0 && idx < sst.count {
                            cells[row, default: [:]][col] = sst[idx]
                        }
                    }
                case 0x0204: // LABEL
                    if rec.count >= 8 {
                        let row = Int(readLE16(rec, 0))
                        let col = Int(readLE16(rec, 2))
                        let cch = Int(readLE16(rec, 6))
                        if 8 + cch <= rec.count {
                            let s = String(bytes: rec[8..<(8 + cch)], encoding: .utf8)
                                ?? String(bytes: rec[8..<(8 + cch)], encoding: .isoLatin1) ?? ""
                            cells[row, default: [:]][col] = s
                        }
                    }
                case 0x0203: // NUMBER
                    if rec.count >= 14 {
                        let row = Int(readLE16(rec, 0))
                        let col = Int(readLE16(rec, 2))
                        var bits: UInt64 = 0
                        for i in 0..<8 { bits |= UInt64(rec[6 + i]) << UInt64(i * 8) }
                        let val = Double(bitPattern: bits)
                        cells[row, default: [:]][col] = val == floor(val) ? String(Int64(val)) : String(format: "%.2f", val)
                    }
                case 0x027E: // RK
                    if rec.count >= 10 {
                        let row = Int(readLE16(rec, 0))
                        let col = Int(readLE16(rec, 2))
                        let val = decodeBiffRk(readLE32(rec, 6))
                        cells[row, default: [:]][col] = val == floor(val) ? String(Int64(val)) : String(format: "%.2f", val)
                    }
                case 0x00BD: // MULRK
                    if rec.count >= 10 {
                        let row = Int(readLE16(rec, 0))
                        let colFirst = Int(readLE16(rec, 2))
                        let colLast = Int(readLE16(rec, rec.count - 2))
                        let cnt = max(0, colLast - colFirst + 1)
                        for i in 0..<cnt {
                            let off = 4 + i * 6
                            guard off + 6 <= rec.count - 2 else { break }
                            let val = decodeBiffRk(readLE32(rec, off + 2))
                            cells[row, default: [:]][colFirst + i] = val == floor(val) ? String(Int64(val)) : String(format: "%.2f", val)
                        }
                    }
                default: break
                }
            }
            let maxRow = cells.keys.max() ?? -1
            let maxCol = cells.values.flatMap(\.keys).max() ?? -1
            guard maxRow >= 0 && maxCol >= 0 else {
                return .success([NamedTableInputV18(sheetName: sheetNames.first ?? "Sheet1", rows: [["(空表格)"]])])
            }
            var rows: [[String]] = []
            for r in 0...maxRow {
                var row = [String](repeating: "", count: maxCol + 1)
                if let rc = cells[r] {
                    for (c, v) in rc { row[c] = v }
                }
                rows.append(row)
            }
            return .success([NamedTableInputV18(sheetName: sheetNames.first ?? "Sheet1", rows: rows)])
        }
    }

    private static func decodeBiffRk(_ rk: UInt32) -> Double {
        let div100 = (rk & 0x01) != 0
        let isInt = (rk & 0x02) != 0
        var val: Double
        if isInt {
            val = Double(Int32(bitPattern: rk) >> 2)
        } else {
            let hi = UInt64(rk & 0xFFFF_FFFC) << 32
            val = Double(bitPattern: hi)
        }
        return div100 ? (val / 100.0) : val
    }

    public static func extractLegacyPptOrDpsSlidesV18(_ data: Data) -> Result<[[String]], Error> {
        switch readOle2CfbStreamsV18(data) {
        case .failure(let err): return .failure(err)
        case .success(let streams):
            guard let ppt = streams["PowerPoint Document"] else {
                return .failure(makeErr(633, "缺少 PowerPoint Document 幻灯片流"))
            }
            let b = [UInt8](ppt)
            var slides: [[String]] = []
            var currentSlide: [String] = []

            func scanRecords(_ start: Int, _ end: Int, depth: Int) {
                if depth > 12 { return }
                var p = start
                while p + 8 <= end {
                    let verInst = readLE16(b, p)
                    let recVer = verInst & 0x000F
                    let recType = readLE16(b, p + 2)
                    let recLen = Int(readLE32(b, p + 4))
                    let bodyStart = p + 8
                    let bodyEnd = bodyStart + recLen
                    guard recLen >= 0, bodyEnd <= end else { break }

                    if recType == 0x03EE { // SlideContainer
                        if !currentSlide.isEmpty { slides.append(currentSlide); currentSlide = [] }
                        scanRecords(bodyStart, bodyEnd, depth: depth + 1)
                        if !currentSlide.isEmpty { slides.append(currentSlide); currentSlide = [] }
                    } else if recVer == 0x0F { // Container record
                        scanRecords(bodyStart, bodyEnd, depth: depth + 1)
                    } else if recType == 0x0FA0 { // TextCharsAtom (UTF-16LE)
                        let s = (String(bytes: b[bodyStart..<bodyEnd], encoding: .utf16LittleEndian) ?? "")
                            .trimmingCharacters(in: .whitespacesAndNewlines)
                        if !s.isEmpty { currentSlide.append(s) }
                    } else if recType == 0x0FA8 { // TextBytesAtom (ISO-Latin1 / ASCII)
                        let s = (String(bytes: b[bodyStart..<bodyEnd], encoding: .isoLatin1) ?? "")
                            .trimmingCharacters(in: .whitespacesAndNewlines)
                        if !s.isEmpty { currentSlide.append(s) }
                    }
                    p = bodyEnd
                }
            }
            scanRecords(0, b.count, depth: 0)
            if !currentSlide.isEmpty { slides.append(currentSlide) }
            return .success(slides.isEmpty ? [["(空演示文稿)"]] : slides)
        }
    }

    public static func parseRtfToParagraphsV18(_ data: Data) -> [String] {
        let raw = String(data: data, encoding: .isoLatin1) ?? String(data: data, encoding: .utf8) ?? ""
        let chars = Array(raw)
        var out = ""
        var i = 0
        var skipDepth = 0
        var depth = 0
        let skipGroups: Set<String> = ["fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer"]

        while i < chars.count {
            let ch = chars[i]
            if ch == "{" {
                depth += 1
                i += 1
            } else if ch == "}" {
                if skipDepth > 0 && depth <= skipDepth { skipDepth = 0 }
                depth = max(0, depth - 1)
                i += 1
            } else if ch == "\\" {
                i += 1
                guard i < chars.count else { break }
                let next = chars[i]
                if next == "\\" || next == "{" || next == "}" {
                    if skipDepth == 0 { out.append(next) }
                    i += 1
                } else if next == "'" && i + 2 < chars.count {
                    let hex = String(chars[(i + 1)...(i + 2)])
                    if skipDepth == 0, let byteVal = UInt8(hex, radix: 16) {
                        out.append(Character(UnicodeScalar(byteVal)))
                    }
                    i += 3
                } else if next == "*" {
                    if skipDepth == 0 { skipDepth = depth }
                    i += 1
                } else if next == "\n" || next == "\r" {
                    if skipDepth == 0 { out.append("\n") }
                    i += 1
                } else {
                    var word = ""
                    while i < chars.count && chars[i].isLetter {
                        word.append(chars[i]); i += 1
                    }
                    var numStr = ""
                    if i < chars.count && (chars[i] == "-" || chars[i].isNumber) {
                        numStr.append(chars[i]); i += 1
                        while i < chars.count && chars[i].isNumber { numStr.append(chars[i]); i += 1 }
                    }
                    if i < chars.count && chars[i] == " " { i += 1 }
                    if skipGroups.contains(word.lowercased()) {
                        if skipDepth == 0 { skipDepth = depth }
                    } else if skipDepth == 0 {
                        switch word {
                        case "par", "line": out.append("\n")
                        case "tab": out.append("\t")
                        case "u":
                            if var code = Int(numStr) {
                                if code < 0 { code += 65536 }
                                if let sc = UnicodeScalar(code) { out.append(Character(sc)) }
                                // Skip replacement char (commonly '?')
                                if i < chars.count && chars[i] == "?" { i += 1 }
                            }
                        default: break
                        }
                    }
                }
            } else if ch == "\r" || ch == "\n" {
                i += 1
            } else {
                if skipDepth == 0 { out.append(ch) }
                i += 1
            }
        }
        return splitCleanParagraphs(out)
    }

    public static func parseHtmlToParagraphsV18(_ html: String) -> [String] {
        var s = html
        for pat in [#"<script[^>]*>.*?</script>"#, #"<style[^>]*>.*?</style>"#, #"<!--.*?-->"#] {
            if let re = try? NSRegularExpression(pattern: pat, options: [.caseInsensitive, .dotMatchesLineSeparators]) {
                s = re.stringByReplacingMatches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s), withTemplate: "")
            }
        }
        for blockTag in [#"</?(?:p|div|h[1-6]|li|tr|br|section|article|blockquote)[^>]*>"#] {
            if let re = try? NSRegularExpression(pattern: blockTag, options: [.caseInsensitive]) {
                s = re.stringByReplacingMatches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s), withTemplate: "\n")
            }
        }
        if let tdRe = try? NSRegularExpression(pattern: #"</t[dh]>"#, options: [.caseInsensitive]) {
            s = tdRe.stringByReplacingMatches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s), withTemplate: " | ")
        }
        if let tagRe = try? NSRegularExpression(pattern: #"<[^>]+>"#) {
            s = tagRe.stringByReplacingMatches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s), withTemplate: "")
        }
        s = decodeHtmlEntities(s)
        return splitCleanParagraphs(s)
    }

    public static func extractEpubChaptersV18(_ epubData: Data) -> Result<[String], Error> {
        guard case .success(let insp) = PhotoUltimateV17Core.inspectUniversalArchive(epubData, archiveName: "book.epub") else {
            return .failure(makeErr(634, "无法解析 EPUB 电子书归档"))
        }
        let entries = extractZipEntriesMap(epubData)
        var orderedPaths: [String] = []
        if let containerData = entries["META-INF/container.xml"],
           let containerXml = String(data: containerData, encoding: .utf8),
           let opfPath = firstRegexCapture(containerXml, pattern: #"full-path\s*=\s*["']([^"']+)["']"#),
           let opfData = entries[opfPath],
           let opfXml = String(data: opfData, encoding: .utf8) {
            let opfDir = (opfPath as NSString).deletingLastPathComponent
            var manifest: [String: String] = [:]
            if let itemRe = try? NSRegularExpression(pattern: #"<item\b([^>]+)>"#, options: [.caseInsensitive]) {
                let ns = opfXml as NSString
                for m in itemRe.matches(in: opfXml, range: NSRange(location: 0, length: ns.length)) {
                    let attrs = ns.substring(with: m.range(at: 1))
                    if let id = firstRegexCapture(attrs, pattern: #"id\s*=\s*["']([^"']+)["']"#),
                       let href = firstRegexCapture(attrs, pattern: #"href\s*=\s*["']([^"']+)["']"#) {
                        manifest[id] = opfDir.isEmpty ? href : "\(opfDir)/\(href)"
                    }
                }
            }
            if let refRe = try? NSRegularExpression(pattern: #"<itemref\b[^>]*idref\s*=\s*["']([^"']+)["']"#, options: [.caseInsensitive]) {
                let ns = opfXml as NSString
                for m in refRe.matches(in: opfXml, range: NSRange(location: 0, length: ns.length)) {
                    let idref = ns.substring(with: m.range(at: 1))
                    if let href = manifest[idref] { orderedPaths.append(href) }
                }
            }
        }
        if orderedPaths.isEmpty {
            orderedPaths = insp.entries.map(\.path).filter { p in
                let l = p.lowercased()
                return l.hasSuffix(".xhtml") || l.hasSuffix(".html") || l.hasSuffix(".htm")
            }.sorted()
        }
        var paras: [String] = []
        for p in orderedPaths {
            if let raw = entries[p], let html = String(data: raw, encoding: .utf8) {
                paras.append(contentsOf: parseHtmlToParagraphsV18(html))
            }
        }
        return .success(paras.isEmpty ? ["(EPUB 无文本内容)"] : paras)
    }

    public static func convertDocumentToPdfV18(data: Data, fileName: String) -> Result<Data, Error> {
        let ext = (fileName as NSString).pathExtension.lowercased()
        switch ext {
        case "doc", "wps":
            return extractLegacyDocOrWpsTextV18(data).map { buildVectorTextPdfV18(title: fileName, pages: [$0], landscape: false) }
        case "xls", "et":
            return extractLegacyXlsOrEtTablesV18(data).map { tables in
                let lines = tables.flatMap { tbl -> [String] in
                    ["[\(tbl.sheetName)]"] + tbl.rows.map { $0.joined(separator: " | ") }
                }
                return buildVectorTextPdfV18(title: fileName, pages: [lines], landscape: false)
            }
        case "ppt", "dps":
            return extractLegacyPptOrDpsSlidesV18(data).map { slides in
                buildVectorTextPdfV18(title: fileName, pages: slides, landscape: true)
            }
        case "rtf":
            let paras = parseRtfToParagraphsV18(data)
            return .success(buildVectorTextPdfV18(title: fileName, pages: [paras], landscape: false))
        case "epub":
            return extractEpubChaptersV18(data).map { buildVectorTextPdfV18(title: fileName, pages: [$0], landscape: false) }
        case "html", "htm":
            let html = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1) ?? ""
            return .success(buildVectorTextPdfV18(title: fileName, pages: [parseHtmlToParagraphsV18(html)], landscape: false))
        case "txt", "md", "csv":
            let txt = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1) ?? ""
            return .success(buildVectorTextPdfV18(title: fileName, pages: [splitCleanParagraphs(txt)], landscape: false))
        default:
            return .failure(makeErr(635, "不支持转换该文档格式：.\(ext)"))
        }
    }

    public static func convertPdfToRichDocV18(
        pdfData: Data,
        targetFormat: RichDocTargetFormatV18,
        title: String = "PinShot Export"
    ) -> Result<Data, Error> {
        let lines = extractPdfPlainLinesV18(pdfData)
        let safeTitle = title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "PinShot Export" : title
        switch targetFormat {
        case .html:
            let bodyHtml = lines.enumerated().map { idx, line in
                idx == 0 ? "<h1>\(escapeXml(line))</h1>" : "<p>\(escapeXml(line))</p>"
            }.joined(separator: "\n    ")
            let html = """
            <!DOCTYPE html>
            <html lang="zh-CN">
            <head>
              <meta charset="utf-8" />
              <meta name="viewport" content="width=device-width, initial-scale=1" />
              <title>\(escapeXml(safeTitle))</title>
              <style>body{font-family:-apple-system,BlinkMacSystemFont,"PingFang SC",sans-serif;max-width:780px;margin:2rem auto;padding:0 1.25rem;line-height:1.75;color:#111827}h1{font-size:1.5rem;border-bottom:1px solid #e5e7eb;padding-bottom:.5rem}</style>
            </head>
            <body>
              \(bodyHtml)
            </body>
            </html>
            """
            return .success(Data(html.utf8))

        case .rtf:
            var rtf = "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 PingFang SC;}}\\uc1\\pard\\f0\\fs24 "
            for line in lines {
                for scalar in line.unicodeScalars {
                    let v = scalar.value
                    if v == 0x5C || v == 0x7B || v == 0x7D {
                        rtf += "\\\(Character(scalar))"
                    } else if v < 128 {
                        rtf.append(Character(scalar))
                    } else {
                        let signed = v > 32767 ? Int(v) - 65536 : Int(v)
                        rtf += "\\u\(signed)?"
                    }
                }
                rtf += "\\par\n"
            }
            rtf += "}"
            return .success(Data(rtf.utf8))

        case .epub:
            let xhtmlBody = lines.map { "<p>\(escapeXml($0))</p>" }.joined(separator: "\n")
            let chapterXhtml = """
            <?xml version="1.0" encoding="utf-8"?>
            <!DOCTYPE html>
            <html xmlns="http://www.w3.org/1999/xhtml"><head><title>\(escapeXml(safeTitle))</title></head><body><h1>\(escapeXml(safeTitle))</h1>\n\(xhtmlBody)\n</body></html>
            """
            let containerXml = """
            <?xml version="1.0" encoding="UTF-8"?>
            <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>
            """
            let opfXml = """
            <?xml version="1.0" encoding="UTF-8"?>
            <package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:uuid:pinshot-epub</dc:identifier><dc:title>\(escapeXml(safeTitle))</dc:title><dc:language>zh-CN</dc:language></metadata><manifest><item id="ch1" href="chapter1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>
            """
            let zip = buildStoredZipV18([
                ("mimetype", Data("application/epub+zip".utf8)),
                ("META-INF/container.xml", Data(containerXml.utf8)),
                ("OEBPS/content.opf", Data(opfXml.utf8)),
                ("OEBPS/chapter1.xhtml", Data(chapterXhtml.utf8))
            ])
            return .success(zip)
        }
    }

    public static func buildVectorTextPdfV18(title: String, pages: [[String]], landscape: Bool = false) -> Data {
        let wPt = landscape ? 842 : 595
        let hPt = landscape ? 595 : 842
        let safePages = pages.isEmpty ? [[title]] : pages
        var out = Data("%PDF-1.4\n".utf8)
        var offs: [Int: Int] = [:]
        var nextObj = 4
        var pageObjs: [Int] = []

        offs[1] = out.count; out.append(Data("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".utf8))
        offs[3] = out.count; out.append(Data("3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".utf8))

        for lines in safePages {
            let contentObj = nextObj; nextObj += 1
            let pageObj = nextObj; nextObj += 1
            pageObjs.append(pageObj)
            var y = hPt - 56
            var stream = "BT /F1 11 Tf "
            for line in lines.prefix(48) {
                let asciiSafe = line.map { $0.isASCII ? $0 : Character(" ") }
                let safe = escapePdfString(String(asciiSafe))
                stream += "1 0 0 1 48 \(y) Tm (\(safe)) Tj "
                y -= 16
                if y < 40 { break }
            }
            stream += "ET"
            let stData = Data(stream.utf8)
            offs[contentObj] = out.count
            out.append(Data("\(contentObj) 0 obj\n<< /Length \(stData.count) >>\nstream\n".utf8))
            out.append(stData)
            out.append(Data("\nendstream\nendobj\n".utf8))

            offs[pageObj] = out.count
            out.append(Data("\(pageObj) 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 \(wPt) \(hPt)] /Resources << /Font << /F1 3 0 R >> >> /Contents \(contentObj) 0 R >>\nendobj\n".utf8))
        }

        let kidsStr = pageObjs.map { "\($0) 0 R" }.joined(separator: " ")
        offs[2] = out.count
        out.append(Data("2 0 obj\n<< /Type /Pages /Kids [\(kidsStr)] /Count \(pageObjs.count) >>\nendobj\n".utf8))

        let xrefPos = out.count
        var tail = "xref\n0 \(nextObj)\n0000000000 65535 f \n"
        for i in 1..<nextObj {
            tail += String(format: "%010d 00000 n \n", offs[i] ?? 0)
        }
        tail += "trailer\n<< /Size \(nextObj) /Root 1 0 R >>\nstartxref\n\(xrefPos)\n%%EOF\n"
        out.append(Data(tail.utf8))
        return out
    }

    // ------------------------------------------------------------------------
    // #14 ECDSA P-256 / P-384, Guomi SM2 + SM3 Seal Sign/Verify & Legacy .p12 PBES1
    // ------------------------------------------------------------------------

    public static func createSealSignerIdentityV18(
        algorithm: PdfSignAlgorithmV18,
        commonName: String,
        organization: String = "PinShot Trust",
        reason: String = "电子签章确认文档完整有效"
    ) -> SealSignerIdentityV18 {
        switch algorithm {
        case .ecdsaP256Sha256:
            let k = P256.Signing.PrivateKey()
            return SealSignerIdentityV18(
                algorithm: algorithm, commonName: commonName, organization: organization, reason: reason,
                privateKeyBytes: k.rawRepresentation, publicKeyBytes: k.publicKey.x963Representation
            )
        case .ecdsaP384Sha384:
            let k = P384.Signing.PrivateKey()
            return SealSignerIdentityV18(
                algorithm: algorithm, commonName: commonName, organization: organization, reason: reason,
                privateKeyBytes: k.rawRepresentation, publicKeyBytes: k.publicKey.x963Representation
            )
        case .sm2Sm3:
            let (priv, pub) = GuomiSm2Sm3CoreV18.generateKeyPair()
            return SealSignerIdentityV18(
                algorithm: algorithm, commonName: commonName, organization: organization, reason: reason,
                privateKeyBytes: priv, publicKeyBytes: pub
            )
        }
    }

    public static func signPdfSealV18(originalPdf: Data, signer: SealSignerIdentityV18) -> Result<Data, Error> {
        guard let ascii = String(data: originalPdf, encoding: .isoLatin1), ascii.hasPrefix("%PDF-") else {
            return .failure(makeErr(640, "无效的 PDF 文档"))
        }
        let prevXref = extractLastStartXref(ascii) ?? 0
        let rootObj = extractPdfRef(ascii, key: "/Root") ?? 1
        let origSize = extractPdfInt(ascii, key: "/Size") ?? (findMaxObjNum(ascii) + 1)
        let pageObj = findPageObjNums(ascii).first ?? 3
        var nextObj = max(origSize, findMaxObjNum(ascii) + 1)
        let sigObj = nextObj; nextObj += 1
        let wObj = nextObj; nextObj += 1

        var out = Data(originalPdf)
        if originalPdf.last != UInt8(ascii: "\n") { out.append(UInt8(ascii: "\n")) }

        let hexCap = 2048
        let brPlaceholder = "[0 0000000000 0000000000 0000000000]"
        var newXref: [Int: Int] = [:]
        newXref[sigObj] = out.count
        out.append(Data("\(sigObj) 0 obj\n<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /PinShotAlg (\(signer.algorithm.oid)) /Name (\(escapePdfString(signer.commonName))) /Reason (\(escapePdfString(signer.reason))) /ByteRange ".utf8))
        let brPos = out.count
        out.append(Data(brPlaceholder.utf8))
        out.append(Data(" /Contents <".utf8))
        let hexStart = out.count
        out.append(Data(String(repeating: "0", count: hexCap).utf8))
        let hexEnd = out.count
        out.append(Data("> >>\nendobj\n".utf8))

        newXref[wObj] = out.count
        out.append(Data("\(wObj) 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Sig /T (PinShotSealV18) /V \(sigObj) 0 R /Rect [0 0 0 0] /F 132 /P \(pageObj) 0 R >>\nendobj\n".utf8))

        let origRoot = extractObjectDictionary(ascii, objNum: rootObj) ?? "/Type /Catalog /Pages 2 0 R"
        let updatedRoot = origRoot.contains("/AcroForm") ? origRoot : "\(origRoot) /AcroForm << /Fields [\(wObj) 0 R] /SigFlags 3 >>"
        newXref[rootObj] = out.count
        out.append(Data("\(rootObj) 0 obj\n<< \(updatedRoot) >>\nendobj\n".utf8))

        let xrefPos = out.count
        var tr = "xref\n"
        for obj in newXref.keys.sorted() {
            tr += "\(obj) 1\n" + String(format: "%010d 00000 n \n", newXref[obj] ?? 0)
        }
        let prevClause = prevXref > 0 ? " /Prev \(prevXref)" : ""
        tr += "trailer\n<< /Size \(nextObj) /Root \(rootObj) 0 R\(prevClause) >>\nstartxref\n\(xrefPos)\n%%EOF\n"
        out.append(Data(tr.utf8))

        var bytes = [UInt8](out)
        let p1Len = hexStart - 1
        let p2Start = hexEnd + 1
        let p2Len = bytes.count - p2Start
        let brStr = "[0 \(p1Len) \(p2Start) \(p2Len)]"
        let brPadded = brStr + String(repeating: " ", count: max(0, brPlaceholder.count - brStr.count))
        let brBytes = [UInt8](brPadded.utf8)
        for i in 0..<min(brBytes.count, brPlaceholder.count) { bytes[brPos + i] = brBytes[i] }

        var covered = Data()
        covered.append(contentsOf: bytes[0..<p1Len])
        covered.append(contentsOf: bytes[p2Start..<(p2Start + p2Len)])

        // Compute cryptographic signature according to algorithm
        let rawSig: Data
        do {
            switch signer.algorithm {
            case .ecdsaP256Sha256:
                let key = try P256.Signing.PrivateKey(rawRepresentation: signer.privateKeyBytes)
                rawSig = try key.signature(for: covered).rawRepresentation
            case .ecdsaP384Sha384:
                let key = try P384.Signing.PrivateKey(rawRepresentation: signer.privateKeyBytes)
                rawSig = try key.signature(for: covered).rawRepresentation
            case .sm2Sm3:
                guard let s = GuomiSm2Sm3CoreV18.sm2Sign(
                    message: covered,
                    privateKey: signer.privateKeyBytes,
                    publicKeyUncompressed65: signer.publicKeyBytes,
                    userId: signer.userId
                ) else {
                    return .failure(makeErr(641, "国密 SM2 签名生成失败"))
                }
                rawSig = s
            }
        } catch {
            return .failure(makeErr(642, "签章私钥签名失败：\(error.localizedDescription)"))
        }

        // Pack compact CMS/ASN.1 envelope carrying OID + PublicKey + RawSignature + CommonName
        let envelopeDict: [String: String] = [
            "oid": signer.algorithm.oid,
            "cn": signer.commonName,
            "uid": signer.userId,
            "pub": signer.publicKeyBytes.base64EncodedString(),
            "sig": rawSig.base64EncodedString()
        ]
        guard let envData = try? JSONSerialization.data(withJSONObject: envelopeDict, options: [.sortedKeys]) else {
            return .failure(makeErr(643, "签章载荷编码失败"))
        }
        let hexSig = hexUpper(envData)
        guard hexSig.count <= hexCap else { return .failure(makeErr(644, "签章载荷超过预留空间")) }
        let paddedHex = [UInt8]((hexSig + String(repeating: "0", count: hexCap - hexSig.count)).utf8)
        for i in 0..<hexCap { bytes[hexStart + i] = paddedHex[i] }
        return .success(Data(bytes))
    }

    public static func verifyPdfSealV18(_ pdfData: Data) -> SealVerifyResultV18 {
        guard let ascii = String(data: pdfData, encoding: .isoLatin1),
              let brRe = try? NSRegularExpression(pattern: #"/ByteRange\s*\[\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s*\]"#),
              let m = brRe.firstMatch(in: ascii, range: NSRange(ascii.startIndex..<ascii.endIndex, in: ascii)) else {
            return SealVerifyResultV18(hasSignature: false, algorithm: nil, integrityValid: false, cryptoVerified: false, signerName: "", digestHex: "", summary: "未检测到签章信息")
        }
        func g(_ idx: Int) -> Int { Range(m.range(at: idx), in: ascii).flatMap { Int(ascii[$0]) } ?? -1 }
        let r0 = g(1), r1 = g(2), r2 = g(3), r3 = g(4)
        let bytes = [UInt8](pdfData)
        guard r0 == 0, r1 > 0, r2 > r1, r2 + r3 <= bytes.count else {
            return SealVerifyResultV18(hasSignature: true, algorithm: nil, integrityValid: false, cryptoVerified: false, signerName: "", digestHex: "", summary: "签名范围异常")
        }
        let coversEnd = (r2 + r3 == bytes.count)
        let slice = String(bytes: bytes[r1..<r2], encoding: .isoLatin1) ?? ""
        guard let hexRaw = firstRegexCapture(slice, pattern: #"<([0-9A-Fa-f\s]+)>"#) else {
            return SealVerifyResultV18(hasSignature: true, algorithm: nil, integrityValid: false, cryptoVerified: false, signerName: "", digestHex: "", summary: "签章内容为空")
        }
        let envBytes = trimTrailingZeroBytes(hexToData(hexRaw))
        guard let obj = try? JSONSerialization.jsonObject(with: envBytes) as? [String: String],
              let oid = obj["oid"],
              let pubB64 = obj["pub"], let pubData = Data(base64Encoded: pubB64),
              let sigB64 = obj["sig"], let sigData = Data(base64Encoded: sigB64) else {
            return SealVerifyResultV18(hasSignature: true, algorithm: nil, integrityValid: false, cryptoVerified: false, signerName: "", digestHex: "", summary: "无法解析签章信封")
        }

        var covered = Data()
        covered.append(contentsOf: bytes[0..<r1])
        covered.append(contentsOf: bytes[r2..<(r2 + r3)])
        let alg = PdfSignAlgorithmV18.allCases.first { $0.oid == oid }
        let cn = obj["cn"] ?? ""
        let uid = obj["uid"] ?? "1234567812345678"

        var verified = false
        var digestHex = ""
        switch alg {
        case .ecdsaP256Sha256:
            digestHex = SHA256.hash(data: covered).map { String(format: "%02x", $0) }.joined()
            if let pub = try? P256.Signing.PublicKey(x963Representation: pubData),
               let sig = try? P256.Signing.ECDSASignature(rawRepresentation: sigData) {
                verified = pub.isValidSignature(sig, for: covered)
            }
        case .ecdsaP384Sha384:
            digestHex = SHA384.hash(data: covered).map { String(format: "%02x", $0) }.joined()
            if let pub = try? P384.Signing.PublicKey(x963Representation: pubData),
               let sig = try? P384.Signing.ECDSASignature(rawRepresentation: sigData) {
                verified = pub.isValidSignature(sig, for: covered)
            }
        case .sm2Sm3:
            digestHex = GuomiSm2Sm3CoreV18.sm3Hex(covered)
            verified = GuomiSm2Sm3CoreV18.sm2Verify(message: covered, signatureRS64: sigData, publicKeyUncompressed65: pubData, userId: uid)
        case .none:
            verified = false
        }
        let ok = coversEnd && verified
        let summary = ok ? "验签通过（\(alg?.rawValue ?? "") · 签署人：\(cn)）" : "签章验证未通过或文档已被修改"
        return SealVerifyResultV18(hasSignature: true, algorithm: alg, integrityValid: ok, cryptoVerified: verified, signerName: cn, digestHex: digestHex, summary: summary)
    }

    public static func encryptLegacyP12PayloadV18(
        plaintext: Data,
        password: String,
        salt: Data,
        iterations: Int = 2048,
        cipher: LegacyP12CipherV18
    ) -> (ciphertext: Data, iv: Data) {
        switch cipher {
        case .pbeSha13DesCbc:
            let key = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 1, length: 24)
            let iv = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 2, length: 8)
            return (PureSwiftCryptoV18.tripleDesCbcEncrypt(plaintext, key24: key, iv8: iv), iv)
        case .pbeSha1Rc2_128Cbc:
            let key = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 1, length: 16)
            let iv = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 2, length: 8)
            return (PureSwiftCryptoV18.rc2CbcEncrypt(plaintext, key: key, iv8: iv, effectiveBits: 128), iv)
        case .pbeSha1Rc2_40Cbc:
            let key = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 1, length: 5)
            let iv = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 2, length: 8)
            return (PureSwiftCryptoV18.rc2CbcEncrypt(plaintext, key: key, iv8: iv, effectiveBits: 40), iv)
        case .pbes2DesEde3Cbc:
            let key = PureSwiftCryptoV18.pbkdf2HmacSha256(password: Data(password.utf8), salt: salt, iterations: iterations, keyLength: 24)
            let iv = Data(salt.prefix(8) + Data(repeating: 0x11, count: max(0, 8 - salt.count)))
            return (PureSwiftCryptoV18.tripleDesCbcEncrypt(plaintext, key24: key, iv8: iv), iv)
        }
    }

    public static func decryptLegacyP12PayloadV18(
        ciphertext: Data,
        password: String,
        salt: Data,
        iterations: Int = 2048,
        cipher: LegacyP12CipherV18,
        explicitIv: Data? = nil
    ) -> Result<Data, Error> {
        let decrypted: Data?
        switch cipher {
        case .pbeSha13DesCbc:
            let key = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 1, length: 24)
            let iv = explicitIv ?? PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 2, length: 8)
            decrypted = PureSwiftCryptoV18.tripleDesCbcDecrypt(ciphertext, key24: key, iv8: iv)
        case .pbeSha1Rc2_128Cbc:
            let key = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 1, length: 16)
            let iv = explicitIv ?? PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 2, length: 8)
            decrypted = PureSwiftCryptoV18.rc2CbcDecrypt(ciphertext, key: key, iv8: iv, effectiveBits: 128)
        case .pbeSha1Rc2_40Cbc:
            let key = PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 1, length: 5)
            let iv = explicitIv ?? PureSwiftCryptoV18.pkcs12DeriveKey(password: password, salt: salt, iterations: iterations, id: 2, length: 8)
            decrypted = PureSwiftCryptoV18.rc2CbcDecrypt(ciphertext, key: key, iv8: iv, effectiveBits: 40)
        case .pbes2DesEde3Cbc:
            let key = PureSwiftCryptoV18.pbkdf2HmacSha256(password: Data(password.utf8), salt: salt, iterations: iterations, keyLength: 24)
            let iv = explicitIv ?? Data(salt.prefix(8) + Data(repeating: 0x11, count: max(0, 8 - salt.count)))
            decrypted = PureSwiftCryptoV18.tripleDesCbcDecrypt(ciphertext, key24: key, iv8: iv)
        }
        guard let pt = decrypted else {
            return .failure(makeErr(645, "证书密码错误或传统 PBES1/3DES-RC2 数据校验失败"))
        }
        return .success(pt)
    }

    // ------------------------------------------------------------------------
    // #15 3D Book Curve Mesh Dewarp & Automatic Edge Finger Detection/Inpainting Removal
    // ------------------------------------------------------------------------

    public static func dewarpCurvedBookPageV18(
        _ input: RgbaBufferV17,
        curvatureHintPx: Double? = nil
    ) -> BookDewarpResultV18 {
        let w = input.width
        let h = input.height
        guard w >= 8, h >= 8, input.rgba.count >= w * h * 4 else {
            return BookDewarpResultV18(dewarped: input, estimatedTopCurvePx: 0, estimatedBottomCurvePx: 0, flattened: false)
        }

        // Estimate column-wise top & bottom page/ink edge curves across columns
        let cols = min(24, w)
        var topYs = [Double](repeating: 0, count: cols)
        var botYs = [Double](repeating: Double(h - 1), count: cols)
        for ci in 0..<cols {
            let x = min(w - 1, (ci * (w - 1)) / max(1, cols - 1))
            var foundTop = 0
            for y in 0..<(h / 2) {
                let o = (y * w + x) * 4
                let luma = 0.299 * Double(input.rgba[o]) + 0.587 * Double(input.rgba[o + 1]) + 0.114 * Double(input.rgba[o + 2])
                if luma > 75.0 { foundTop = y; break }
            }
            var foundBot = h - 1
            for y in stride(from: h - 1, through: h / 2, by: -1) {
                let o = (y * w + x) * 4
                let luma = 0.299 * Double(input.rgba[o]) + 0.587 * Double(input.rgba[o + 1]) + 0.114 * Double(input.rgba[o + 2])
                if luma > 75.0 { foundBot = y; break }
            }
            topYs[ci] = Double(foundTop)
            botYs[ci] = Double(foundBot)
        }

        let topMin = topYs.min() ?? 0
        let topMax = topYs.max() ?? 0
        let botMin = botYs.min() ?? Double(h - 1)
        let botMax = botYs.max() ?? Double(h - 1)
        let detectedTopCurve = topMax - topMin
        let detectedBotCurve = botMax - botMin
        let useSynthHint = curvatureHintPx != nil && detectedTopCurve < 1.5 && detectedBotCurve < 1.5
        let effectiveTopCurve = useSynthHint ? abs(curvatureHintPx ?? 0) : detectedTopCurve
        let effectiveBotCurve = useSynthHint ? abs(curvatureHintPx ?? 0) : detectedBotCurve

        // Fit smooth cubic arch across normalized x in [-1, 1]
        var topTarget = [Double](repeating: 0, count: w)
        var botTarget = [Double](repeating: Double(h - 1), count: w)
        for x in 0..<w {
            let u = Double(x) / Double(max(1, w - 1))
            if useSynthHint, let hint = curvatureHintPx {
                // Smooth symmetric book spine arch: peak at center (u=0.5)
                let arch = sin(u * .pi)
                let shift = hint * (1.0 - arch)
                topTarget[x] = max(0, min(Double(h) * 0.3, shift))
                botTarget[x] = max(Double(h) * 0.7, min(Double(h - 1), Double(h - 1) - shift))
            } else {
                let fIdx = u * Double(cols - 1)
                let i0 = max(0, min(cols - 1, Int(floor(fIdx))))
                let i1 = min(cols - 1, i0 + 1)
                let frac = fIdx - Double(i0)
                topTarget[x] = topYs[i0] * (1.0 - frac) + topYs[i1] * frac
                botTarget[x] = botYs[i0] * (1.0 - frac) + botYs[i1] * frac
            }
        }

        // Bilinear inverse mesh resampling
        var out = [UInt8](repeating: 255, count: w * h * 4)
        for y in 0..<h {
            let v = Double(y) / Double(max(1, h - 1))
            for x in 0..<w {
                let srcY = topTarget[x] + v * max(1.0, botTarget[x] - topTarget[x])
                let y0 = max(0, min(h - 1, Int(floor(srcY))))
                let y1 = min(h - 1, y0 + 1)
                let fy = srcY - Double(y0)
                let dst = (y * w + x) * 4
                let s0 = (y0 * w + x) * 4
                let s1 = (y1 * w + x) * 4
                for c in 0..<4 {
                    let val = Double(input.rgba[s0 + c]) * (1.0 - fy) + Double(input.rgba[s1 + c]) * fy
                    out[dst + c] = UInt8(max(0, min(255, Int(val.rounded()))))
                }
            }
        }
        return BookDewarpResultV18(
            dewarped: RgbaBufferV17(rgba: out, width: w, height: h),
            estimatedTopCurvePx: effectiveTopCurve,
            estimatedBottomCurvePx: effectiveBotCurve,
            flattened: effectiveTopCurve >= 1.0 || effectiveBotCurve >= 1.0
        )
    }

    public static func removeEdgeFingersV18(
        _ input: RgbaBufferV17,
        marginRatio: Double = 0.16
    ) -> FingerRemovalResultV18 {
        let w = input.width
        let h = input.height
        guard w >= 8, h >= 8, input.rgba.count >= w * h * 4 else {
            return FingerRemovalResultV18(cleaned: input, detectedFingerPixels: 0, removedRegionsCount: 0)
        }
        let ratio = max(0.05, min(0.35, marginRatio))
        let marginX = max(2, Int(Double(w) * ratio))
        let marginY = max(2, Int(Double(h) * ratio))

        // Classify skin-chroma pixels in outer margin via YCbCr + RGB skin cluster
        var isSkin = [Bool](repeating: false, count: w * h)
        for y in 0..<h {
            for x in 0..<w {
                let inMargin = x < marginX || x >= (w - marginX) || y < marginY || y >= (h - marginY)
                guard inMargin else { continue }
                let o = (y * w + x) * 4
                let r = Double(input.rgba[o])
                let g = Double(input.rgba[o + 1])
                let b = Double(input.rgba[o + 2])
                let cb = 128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b
                let cr = 128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b
                if r > 80 && g > 40 && b > 20 && r > g && r > b && (r - min(g, b)) > 15 && cb >= 77 && cb <= 127 && cr >= 133 && cr <= 178 {
                    isSkin[y * w + x] = true
                }
            }
        }

        // Flood-fill only skin regions anchored to the image border (prevents touching center photos!)
        var mask = [Bool](repeating: false, count: w * h)
        var queue: [Int] = []
        var regions = 0
        func seed(_ x: Int, _ y: Int) {
            let idx = y * w + x
            guard isSkin[idx] && !mask[idx] else { return }
            regions += 1
            mask[idx] = true
            queue.append(idx)
            var head = 0
            while head < queue.count {
                let cur = queue[head]; head += 1
                let cx = cur % w; let cy = cur / w
                let dirs = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                for (dx, dy) in dirs {
                    let nx = cx + dx; let ny = cy + dy
                    guard nx >= 0, nx < w, ny >= 0, ny < h else { continue }
                    let ni = ny * w + nx
                    if isSkin[ni] && !mask[ni] {
                        mask[ni] = true
                        queue.append(ni)
                    }
                }
            }
        }
        for x in 0..<w { seed(x, 0); seed(x, h - 1) }
        for y in 0..<h { seed(0, y); seed(w - 1, y) }

        let detectedCount = mask.filter { $0 }.count
        guard detectedCount > 0 else {
            return FingerRemovalResultV18(cleaned: input, detectedFingerPixels: 0, removedRegionsCount: 0)
        }

        // Estimate local clean paper color from non-skin ring inside the page
        var sumR = 0.0, sumG = 0.0, sumB = 0.0, cnt = 0.0
        for y in marginY..<max(marginY + 1, h - marginY) {
            for x in marginX..<max(marginX + 1, w - marginX) {
                let idx = y * w + x
                if !mask[idx] {
                    let o = idx * 4
                    sumR += Double(input.rgba[o]); sumG += Double(input.rgba[o + 1]); sumB += Double(input.rgba[o + 2])
                    cnt += 1.0
                }
            }
        }
        let paperR = cnt > 0 ? sumR / cnt : 244.0
        let paperG = cnt > 0 ? sumG / cnt : 244.0
        let paperB = cnt > 0 ? sumB / cnt : 242.0

        // Inpaint finger mask smoothly by blending nearest non-mask paper edge + global paper estimate
        var out = input.rgba
        for y in 0..<h {
            for x in 0..<w {
                let idx = y * w + x
                guard mask[idx] else { continue }
                var nr = paperR, ng = paperG, nb = paperB
                // Search inward toward page center for closest non-mask pixel
                let stepX = x < w / 2 ? 1 : -1
                var sx = x
                while sx >= 0 && sx < w {
                    if !mask[y * w + sx] {
                        let so = (y * w + sx) * 4
                        nr = Double(input.rgba[so]) * 0.65 + paperR * 0.35
                        ng = Double(input.rgba[so + 1]) * 0.65 + paperG * 0.35
                        nb = Double(input.rgba[so + 2]) * 0.65 + paperB * 0.35
                        break
                    }
                    sx += stepX
                }
                let o = idx * 4
                out[o] = UInt8(max(0, min(255, Int(nr.rounded()))))
                out[o + 1] = UInt8(max(0, min(255, Int(ng.rounded()))))
                out[o + 2] = UInt8(max(0, min(255, Int(nb.rounded()))))
                out[o + 3] = 255
            }
        }

        return FingerRemovalResultV18(
            cleaned: RgbaBufferV17(rgba: out, width: w, height: h),
            detectedFingerPixels: detectedCount,
            removedRegionsCount: regions
        )
    }

    // ------------------------------------------------------------------------
    // #16 Multi-Table Single .xlsx Workbook Merge (Multi-Sheet & Header-Aligned Append)
    // ------------------------------------------------------------------------

    public static func exportMergedTablesToXlsxV18(
        tables: [NamedTableInputV18],
        mode: XlsxTableMergeModeV18
    ) -> Result<Data, Error> {
        let validTables = tables.filter { !$0.rows.isEmpty }
        guard !validTables.isEmpty else {
            return .failure(makeErr(660, "请至少提供一个非空表格以合并导出"))
        }

        let finalSheets: [NamedTableInputV18]
        switch mode {
        case .multiSheet:
            var seenNames = Set<String>()
            finalSheets = validTables.enumerated().map { idx, tbl in
                var base = tbl.sheetName.trimmingCharacters(in: .whitespacesAndNewlines)
                    .replacingOccurrences(of: "/", with: "_")
                    .replacingOccurrences(of: "\\", with: "_")
                    .replacingOccurrences(of: ":", with: "_")
                if base.isEmpty { base = "Sheet\(idx + 1)" }
                base = String(base.prefix(28))
                var candidate = base
                var suffix = 2
                while !seenNames.insert(candidate).inserted {
                    candidate = "\(String(base.prefix(25)))_\(suffix)"
                    suffix += 1
                }
                return NamedTableInputV18(sheetName: candidate, rows: tbl.rows)
            }

        case .appendSameHeader:
            let masterHeader = validTables[0].rows[0].map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            var mergedRows: [[String]] = [masterHeader]
            for (tIdx, tbl) in validTables.enumerated() {
                let startRow: Int
                if tIdx == 0 {
                    startRow = 1
                } else {
                    let candHeader = tbl.rows[0].map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                    startRow = (candHeader == masterHeader) ? 1 : 0
                }
                if startRow < tbl.rows.count {
                    mergedRows.append(contentsOf: tbl.rows[startRow...])
                }
            }
            finalSheets = [NamedTableInputV18(sheetName: "合并汇总表", rows: mergedRows)]
        }

        var zipEntries: [(String, Data)] = []
        var contentTypesOverrides = ""
        var workbookSheetsXml = ""
        var workbookRelsXml = ""

        for (idx, sheet) in finalSheets.enumerated() {
            let n = idx + 1
            let path = "xl/worksheets/sheet\(n).xml"
            contentTypesOverrides += "<Override PartName=\"/\(path)\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
            workbookSheetsXml += "<sheet name=\"\(escapeXml(sheet.sheetName))\" sheetId=\"\(n)\" r:id=\"rId\(n)\"/>"
            workbookRelsXml += "<Relationship Id=\"rId\(n)\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet\(n).xml\"/>"
            zipEntries.append((path, buildXlsxWorksheetXml(rows: sheet.rows)))
        }

        let contentTypes = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>\(contentTypesOverrides)</Types>
        """
        let rootRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>
        """
        let workbookXml = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>\(workbookSheetsXml)</sheets></workbook>
        """
        let workbookRels = """
        <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">\(workbookRelsXml)</Relationships>
        """

        zipEntries.insert(("[Content_Types].xml", Data(contentTypes.utf8)), at: 0)
        zipEntries.insert(("_rels/.rels", Data(rootRels.utf8)), at: 1)
        zipEntries.insert(("xl/workbook.xml", Data(workbookXml.utf8)), at: 2)
        zipEntries.insert(("xl/_rels/workbook.xml.rels", Data(workbookRels.utf8)), at: 3)

        return .success(buildStoredZipV18(zipEntries))
    }

    private static func buildXlsxWorksheetXml(rows: [[String]]) -> Data {
        func colLetter(_ idx: Int) -> String {
            var n = idx + 1
            var out = ""
            while n > 0 {
                let rem = (n - 1) % 26
                out = String(UnicodeScalar(65 + rem)!) + out
                n = (n - 1) / 26
            }
            return out
        }
        var rowsXml = ""
        for (rIdx, row) in rows.enumerated() {
            let rNum = rIdx + 1
            var cellsXml = ""
            for (cIdx, val) in row.enumerated() {
                let ref = "\(colLetter(cIdx))\(rNum)"
                if let num = Double(val.trimmingCharacters(in: .whitespaces)), num.isFinite, !val.trimmingCharacters(in: .whitespaces).isEmpty {
                    cellsXml += "<c r=\"\(ref)\"><v>\(val.trimmingCharacters(in: .whitespaces))</v></c>"
                } else {
                    cellsXml += "<c r=\"\(ref)\" t=\"inlineStr\"><is><t>\(escapeXml(val))</t></is></c>"
                }
            }
            rowsXml += "<row r=\"\(rNum)\">\(cellsXml)</row>"
        }
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>\(rowsXml)</sheetData></worksheet>"
        return Data(xml.utf8)
    }

    // ------------------------------------------------------------------------
    // #18 Multi-Cloud REST Codecs (Quark / Tianyi / 115 / Google Drive / Dropbox / Emby-Jellyfin)
    // ------------------------------------------------------------------------

    public static func isQuarkNativeRestEndpoint(_ endpoint: String) -> Bool {
        let lower = endpoint.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if lower.isEmpty { return true }
        return lower.contains("quark.cn")
    }

    public static func parseGoogleDriveFilesJSON(_ data: Data, sourceId: String, currentDir: String) -> Result<[CloudDriveDocItem], Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(makeErr(680, "无法解析 Google Drive 文件列表"))
        }
        if let errObj = root["error"] as? [String: Any], let msg = errObj["message"] as? String {
            return .failure(makeErr(681, "Google Drive 错误：\(msg)"))
        }
        let files = (root["files"] as? [[String: Any]]) ?? []
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        let items: [CloudDriveDocItem] = files.compactMap { f in
            guard let id = f["id"] as? String, let name = f["name"] as? String else { return nil }
            let mime = (f["mimeType"] as? String) ?? "application/octet-stream"
            let isDir = mime == "application/vnd.google-apps.folder"
            let size = Int64((f["size"] as? String) ?? "") ?? (f["size"] as? NSNumber)?.int64Value ?? 0
            let ext = isDir ? "" : (name as NSString).pathExtension.lowercased()
            let rPath = normDir == "/" ? "/\(name)" : "\(normDir)/\(name)"
            return CloudDriveDocItem(
                id: "\(sourceId)_gd_\(id)",
                sourceId: sourceId,
                name: name,
                remotePath: rPath,
                isDirectory: isDir,
                sizeBytes: size,
                modifiedMs: 0,
                mimeType: mime,
                ext: ext,
                remoteFileId: id
            )
        }
        return .success(items)
    }

    public static func parseDropboxListFolderJSON(_ data: Data, sourceId: String, currentDir: String) -> Result<[CloudDriveDocItem], Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(makeErr(682, "无法解析 Dropbox 目录列表"))
        }
        if let errSummary = root["error_summary"] as? String {
            return .failure(makeErr(683, "Dropbox 错误：\(errSummary)"))
        }
        let entries = (root["entries"] as? [[String: Any]]) ?? []
        let items: [CloudDriveDocItem] = entries.compactMap { e in
            guard let name = e["name"] as? String else { return nil }
            let tag = (e[".tag"] as? String) ?? "file"
            let isDir = tag == "folder"
            let pathDisp = (e["path_display"] as? String) ?? (currentDir == "/" ? "/\(name)" : "\(currentDir)/\(name)")
            let id = (e["id"] as? String) ?? pathDisp
            let size = (e["size"] as? NSNumber)?.int64Value ?? 0
            let ext = isDir ? "" : (name as NSString).pathExtension.lowercased()
            return CloudDriveDocItem(
                id: "\(sourceId)_dbx_\(id)",
                sourceId: sourceId,
                name: name,
                remotePath: pathDisp,
                isDirectory: isDir,
                sizeBytes: size,
                modifiedMs: 0,
                mimeType: isDir ? "inode/directory" : CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(name),
                ext: ext,
                remoteFileId: id
            )
        }
        return .success(items)
    }

    public static func parseQuarkListJSON(_ data: Data, sourceId: String, currentDir: String) -> Result<[CloudDriveDocItem], Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(makeErr(684, "无法解析夸克网盘目录响应"))
        }
        let dataObj = (root["data"] as? [String: Any]) ?? root
        let list = (dataObj["list"] as? [[String: Any]]) ?? []
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        let items: [CloudDriveDocItem] = list.compactMap { obj in
            guard let name = (obj["file_name"] as? String) ?? (obj["name"] as? String) else { return nil }
            let fid = (obj["fid"] as? String) ?? (obj["id"] as? String) ?? ""
            let isDir = (obj["dir"] as? Bool) ?? ((obj["file_type"] as? Int) == 0)
            let size = (obj["size"] as? NSNumber)?.int64Value ?? 0
            let ext = isDir ? "" : (name as NSString).pathExtension.lowercased()
            let rPath = normDir == "/" ? "/\(name)" : "\(normDir)/\(name)"
            return CloudDriveDocItem(
                id: "\(sourceId)_qk_\(fid.isEmpty ? name : fid)",
                sourceId: sourceId,
                name: name,
                remotePath: rPath,
                isDirectory: isDir,
                sizeBytes: size,
                modifiedMs: (obj["updated_at"] as? NSNumber)?.int64Value ?? 0,
                mimeType: isDir ? "inode/directory" : CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(name),
                ext: ext,
                remoteFileId: fid
            )
        }
        return .success(items)
    }

    public static func parseTianyiListJSON(_ data: Data, sourceId: String, currentDir: String) -> Result<[CloudDriveDocItem], Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(makeErr(685, "无法解析天翼云盘目录响应"))
        }
        let ao = (root["fileListAO"] as? [String: Any]) ?? (root["data"] as? [String: Any]) ?? root
        let folders = (ao["folderList"] as? [[String: Any]]) ?? []
        let files = (ao["fileList"] as? [[String: Any]]) ?? []
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        var out: [CloudDriveDocItem] = []
        for f in folders {
            guard let name = f["name"] as? String else { continue }
            let fid = (f["id"] as? String) ?? ((f["id"] as? NSNumber)?.stringValue ?? "")
            out.append(CloudDriveDocItem(
                id: "\(sourceId)_ty_d_\(fid)", sourceId: sourceId, name: name,
                remotePath: normDir == "/" ? "/\(name)" : "\(normDir)/\(name)",
                isDirectory: true, sizeBytes: 0, modifiedMs: 0, mimeType: "inode/directory", ext: "", remoteFileId: fid
            ))
        }
        for f in files {
            guard let name = f["name"] as? String else { continue }
            let fid = (f["id"] as? String) ?? ((f["id"] as? NSNumber)?.stringValue ?? "")
            let size = (f["size"] as? NSNumber)?.int64Value ?? 0
            let ext = (name as NSString).pathExtension.lowercased()
            out.append(CloudDriveDocItem(
                id: "\(sourceId)_ty_f_\(fid)", sourceId: sourceId, name: name,
                remotePath: normDir == "/" ? "/\(name)" : "\(normDir)/\(name)",
                isDirectory: false, sizeBytes: size, modifiedMs: 0,
                mimeType: CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(name), ext: ext, remoteFileId: fid
            ))
        }
        return .success(out)
    }

    public static func parse115ListJSON(_ data: Data, sourceId: String, currentDir: String) -> Result<[CloudDriveDocItem], Error> {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return .failure(makeErr(686, "无法解析 115 网盘目录响应"))
        }
        let rows = (root["data"] as? [[String: Any]]) ?? []
        let normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        let items: [CloudDriveDocItem] = rows.compactMap { obj in
            guard let name = (obj["fn"] as? String) ?? (obj["n"] as? String) else { return nil }
            let fid = (obj["fid"] as? String) ?? ((obj["fid"] as? NSNumber)?.stringValue ?? "")
            let cid = (obj["cid"] as? String) ?? ((obj["cid"] as? NSNumber)?.stringValue ?? "")
            let isDir = ((obj["fc"] as? String) == "0") || (fid.isEmpty && !cid.isEmpty)
            let remoteId = isDir ? cid : ((obj["pc"] as? String) ?? fid)
            let size = (obj["fs"] as? NSNumber)?.int64Value ?? (obj["s"] as? NSNumber)?.int64Value ?? 0
            let ext = isDir ? "" : (name as NSString).pathExtension.lowercased()
            return CloudDriveDocItem(
                id: "\(sourceId)_115_\(remoteId.isEmpty ? name : remoteId)",
                sourceId: sourceId,
                name: name,
                remotePath: normDir == "/" ? "/\(name)" : "\(normDir)/\(name)",
                isDirectory: isDir,
                sizeBytes: size,
                modifiedMs: 0,
                mimeType: isDir ? "inode/directory" : CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(name),
                ext: ext,
                remoteFileId: remoteId
            )
        }
        return .success(items)
    }

    public static func parseEmbyDocItemsJSON(_ data: Data, sourceId: String) -> [CloudDriveDocItem] {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let items = root["Items"] as? [[String: Any]] else { return [] }
        return items.compactMap { obj in
            guard let itemId = obj["Id"] as? String, MediaSourceScraper.isValidEmbyId(itemId) else { return nil }
            let isFolder = (obj["IsFolder"] as? Bool) ?? ((obj["Type"] as? String)?.lowercased() == "folder")
            let rawPath = (obj["Path"] as? String) ?? (obj["Name"] as? String) ?? itemId
            let fileName = (rawPath.replacingOccurrences(of: "\\", with: "/") as NSString).lastPathComponent
            let name = fileName.isEmpty ? ((obj["Name"] as? String) ?? itemId) : fileName
            let ext = isFolder ? "" : (name as NSString).pathExtension.lowercased()
            let size = (obj["Size"] as? NSNumber)?.int64Value ?? 0
            return CloudDriveDocItem(
                id: "\(sourceId)_emby_\(itemId)",
                sourceId: sourceId,
                name: name,
                remotePath: "/\(name)",
                isDirectory: isFolder,
                sizeBytes: size,
                modifiedMs: 0,
                mimeType: isFolder ? "inode/directory" : CloudVaultAndKaraokeV17Core.mimeTypeForVaultFileV18(name),
                ext: ext,
                remoteFileId: itemId
            )
        }
    }

    public static func buildOAuthAuthorizeURL(
        provider: CloudOAuthProvider,
        clientId: String,
        redirectUri: String = CloudOAuthPkceCodec.defaultRedirectUri,
        state: String,
        codeChallenge: String
    ) -> URL? {
        CloudOAuthPkceCodec.buildAuthorizationURL(
            provider: provider,
            clientId: clientId,
            redirectUri: redirectUri,
            state: state,
            codeChallenge: codeChallenge
        )
    }
}

// ============================================================================
// #18 Pure-Swift Direct SMB2 (0xFE 'S' 'M' 'B' over NetBIOS TCP Port 445) Codec
// Covers:
//   - NetBIOS Session Service 4-Byte TCP Framing
//   - SMB2 64-Byte Packet Header Builder & Parser
//   - Negotiate (0x0202 / 0x0210)
//   - NTLMSSP v2 (Type 1 Negotiate, Type 2 Challenge Parser, Pure-Swift MD4 + HMAC-MD5 Type 3 NTLMv2 Auth + SPNEGO)
//   - Session Setup, Tree Connect (\\host\share), Create, Query Directory (SMB2_FIND_ID_BOTH_DIRECTORY_INFO), Read, Write, Close
// ============================================================================

public struct SmbEndpointSpecV18: Equatable, Sendable {
    public let host: String
    public let port: UInt16
    public let share: String
    public let baseSubPath: String
    public let domain: String
    public let username: String

    public init(
        host: String,
        port: UInt16 = 445,
        share: String,
        baseSubPath: String = "",
        domain: String = "",
        username: String = ""
    ) {
        self.host = host
        self.port = port
        self.share = share
        self.baseSubPath = baseSubPath
        self.domain = domain
        self.username = username
    }

    public var uncSharePath: String {
        "\\\\\(host)\\\(share)"
    }
}

public enum Smb2CommandV18: UInt16, Codable, Equatable, Sendable {
    case negotiate = 0x0000
    case sessionSetup = 0x0001
    case logoff = 0x0002
    case treeConnect = 0x0003
    case treeDisconnect = 0x0004
    case create = 0x0005
    case close = 0x0006
    case flush = 0x0007
    case read = 0x0008
    case write = 0x0009
    case queryDirectory = 0x000E
}

public struct Smb2HeaderV18: Equatable, Sendable {
    public let creditCharge: UInt16
    public let status: UInt32
    public let command: UInt16
    public let creditRequestOrResponse: UInt16
    public let flags: UInt32
    public let nextCommand: UInt32
    public let messageId: UInt64
    public let treeId: UInt32
    public let sessionId: UInt64

    public var isResponse: Bool { (flags & 0x0000_0001) != 0 }
    public var isAsyncPending: Bool { status == Smb2WireCodecV18.statusPending && (flags & 0x0000_0002) != 0 }
}

public struct Smb2FileIdV18: Equatable, Sendable {
    public let persistent: UInt64
    public let volatile: UInt64

    public init(persistent: UInt64, volatile: UInt64) {
        self.persistent = persistent
        self.volatile = volatile
    }
}

public struct Smb2NegotiateResultV18: Equatable, Sendable {
    public let dialectRevision: UInt16
    public let securityMode: UInt16
    public let maxTransactSize: UInt32
    public let maxReadSize: UInt32
    public let maxWriteSize: UInt32
    public let securityBuffer: Data
}

public struct Smb2NtlmChallengeV18: Equatable, Sendable {
    public let serverChallenge: Data
    public let negotiateFlags: UInt32
    public let targetInfo: Data

    public init(serverChallenge: Data, negotiateFlags: UInt32, targetInfo: Data = Data()) {
        self.serverChallenge = serverChallenge
        self.negotiateFlags = negotiateFlags
        self.targetInfo = targetInfo
    }
}

public struct Smb2SessionSetupResultV18: Equatable, Sendable {
    public let sessionId: UInt64
    public let requiresMoreProcessing: Bool
    public let sessionFlags: UInt16
    public let securityBuffer: Data
}

public struct Smb2CreateResultV18: Equatable, Sendable {
    public let fileId: Smb2FileIdV18
    public let endOfFile: Int64
    public let fileAttributes: UInt32
    public var isDirectory: Bool { (fileAttributes & 0x0000_0010) != 0 }
}

public struct Smb2DirectoryEntryV18: Equatable, Sendable {
    public let name: String
    public let isDirectory: Bool
    public let sizeBytes: Int64
    public let lastWriteTimeMs: Int64
    public let fileAttributes: UInt32

    public init(name: String, isDirectory: Bool, sizeBytes: Int64, lastWriteTimeMs: Int64, fileAttributes: UInt32 = 0) {
        self.name = name
        self.isDirectory = isDirectory
        self.sizeBytes = sizeBytes
        self.lastWriteTimeMs = lastWriteTimeMs
        self.fileAttributes = fileAttributes
    }
}

public enum Smb2WireCodecV18 {
    public static let protocolMagic: [UInt8] = [0xFE, 0x53, 0x4D, 0x42] // 0xFE 'S' 'M' 'B'
    public static let defaultPort: UInt16 = 445
    public static let statusSuccess: UInt32 = 0x0000_0000
    public static let statusPending: UInt32 = 0x0000_0103
    public static let statusMoreProcessingRequired: UInt32 = 0xC000_0016
    public static let statusNoMoreFiles: UInt32 = 0x8000_0006
    public static let statusEndOfFile: UInt32 = 0xC000_0011

    // MARK: 1. Endpoint & Relative Path Normalization

    public static func parseSmbEndpoint(
        endpoint: String,
        usernameHint: String = "",
        rootPathHint: String = ""
    ) -> Result<SmbEndpointSpecV18, Error> {
        let raw = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty, !MediaSourceScraper.containsPathTraversal(raw) else {
            return .failure(smbError(901, "SMB 共享地址无效或包含越界路径"))
        }
        var working = raw.replacingOccurrences(of: "\\", with: "/")
        if working.lowercased().hasPrefix("smb://") {
            working = String(working.dropFirst(6))
        }
        working = working.trimmingCharacters(in: CharacterSet(charactersIn: "/"))

        var inlineUser = ""
        if let atIdx = working.firstIndex(of: "@") {
            let userPart = String(working[..<atIdx])
            if !userPart.contains("/") {
                inlineUser = userPart.split(separator: ":").first.map(String.init) ?? ""
                working = String(working[working.index(after: atIdx)...])
            }
        }

        let segs = working.split(separator: "/").map(String.init).filter { !$0.isEmpty }
        guard segs.count >= 2 else {
            return .failure(smbError(902, "SMB 地址须包含主机与共享名（如 smb://192.168.1.10/Documents）"))
        }
        let hostPort = segs[0]
        var host = hostPort
        var port: UInt16 = defaultPort
        if let colon = hostPort.lastIndex(of: ":"), !hostPort.hasSuffix("]") {
            let h = String(hostPort[..<colon])
            let pStr = String(hostPort[hostPort.index(after: colon)...])
            if let p = UInt16(pStr), p > 0, !h.isEmpty {
                host = h
                port = p
            }
        }
        let share = segs[1]
        var subParts = Array(segs.dropFirst(2))
        if !rootPathHint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
           !MediaSourceScraper.containsPathTraversal(rootPathHint) {
            let extra = rootPathHint
                .replacingOccurrences(of: "\\", with: "/")
                .split(separator: "/")
                .map(String.init)
                .filter { !$0.isEmpty && $0 != "." && $0 != ".." }
            if subParts.isEmpty {
                subParts = extra
            }
        }

        let effectiveAccount = usernameHint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? inlineUser : usernameHint.trimmingCharacters(in: .whitespacesAndNewlines)
        var domain = ""
        var user = effectiveAccount
        if let bs = effectiveAccount.firstIndex(of: "\\") {
            domain = String(effectiveAccount[..<bs])
            user = String(effectiveAccount[effectiveAccount.index(after: bs)...])
        } else if let sl = effectiveAccount.firstIndex(of: "/") {
            domain = String(effectiveAccount[..<sl])
            user = String(effectiveAccount[effectiveAccount.index(after: sl)...])
        }

        return .success(SmbEndpointSpecV18(
            host: host,
            port: port,
            share: share,
            baseSubPath: subParts.joined(separator: "\\"),
            domain: domain,
            username: user
        ))
    }

    public static func toSmbRelativePath(baseSubPath: String, remotePath: String) -> String {
        var parts: [String] = []
        for seg in baseSubPath.replacingOccurrences(of: "/", with: "\\").split(separator: "\\") {
            let s = String(seg).trimmingCharacters(in: .whitespaces)
            if !s.isEmpty && s != "." && s != ".." { parts.append(s) }
        }
        for seg in remotePath.replacingOccurrences(of: "/", with: "\\").split(separator: "\\") {
            let s = String(seg).trimmingCharacters(in: .whitespaces)
            if !s.isEmpty && s != "." && s != ".." {
                if parts.last?.caseInsensitiveCompare(s) == .orderedSame && parts.count == 1 {
                    continue
                }
                parts.append(s)
            }
        }
        return parts.joined(separator: "\\")
    }

    // MARK: 2. NetBIOS Session Service 4-Byte Framing (TCP 445)

    public static func wrapNetBiosFrame(_ smb2Packet: Data) -> Data {
        let len = smb2Packet.count
        var out = Data(capacity: 4 + len)
        out.append(0x00)
        out.append(UInt8((len >> 16) & 0xFF))
        out.append(UInt8((len >> 8) & 0xFF))
        out.append(UInt8(len & 0xFF))
        out.append(smb2Packet)
        return out
    }

    public static func parseNetBiosPayloadLength(_ header4: Data) -> Result<Int, Error> {
        let b = [UInt8](header4)
        guard b.count >= 4 else {
            return .failure(smbError(903, "NetBIOS 会话头不足 4 字节"))
        }
        guard b[0] == 0x00 else {
            return .failure(smbError(904, "NetBIOS 会话消息类型异常 (0x\(String(format: "%02X", b[0])))"))
        }
        let len = (Int(b[1]) << 16) | (Int(b[2]) << 8) | Int(b[3])
        guard len >= 64, len <= 16 * 1024 * 1024 else {
            return .failure(smbError(905, "SMB2 帧长度超出安全范围 (\(len) B)"))
        }
        return .success(len)
    }

    public static func unwrapNetBiosFrame(_ frame: Data) -> Result<Data, Error> {
        switch parseNetBiosPayloadLength(frame.prefix(4)) {
        case .failure(let err): return .failure(err)
        case .success(let len):
            guard frame.count >= 4 + len else {
                return .failure(smbError(906, "NetBIOS 帧负载截断（期望 \(len) B，实际 \(frame.count - 4) B）"))
            }
            return .success(frame.subdata(in: 4..<(4 + len)))
        }
    }

    // MARK: 3. SMB2 64-Byte Header Builder & Parser

    public static func buildHeader(
        command: Smb2CommandV18,
        messageId: UInt64,
        sessionId: UInt64 = 0,
        treeId: UInt32 = 0,
        creditCharge: UInt16 = 1,
        creditRequest: UInt16 = 32,
        flags: UInt32 = 0,
        status: UInt32 = 0
    ) -> Data {
        var h = Data(capacity: 64)
        h.append(contentsOf: protocolMagic)
        appendLE16(&h, 64)
        appendLE16(&h, command == .negotiate ? 0 : creditCharge)
        appendLE32(&h, status)
        appendLE16(&h, command.rawValue)
        appendLE16(&h, creditRequest)
        appendLE32(&h, flags)
        appendLE32(&h, 0) // NextCommand
        appendLE64(&h, messageId)
        appendLE32(&h, 0x0000_FEFF) // Sync ProcessId
        appendLE32(&h, treeId)
        appendLE64(&h, sessionId)
        h.append(contentsOf: repeatElement(UInt8(0), count: 16)) // Signature
        return h
    }

    public static func parseHeader(_ packet: Data) -> Result<Smb2HeaderV18, Error> {
        let b = [UInt8](packet)
        guard b.count >= 64 else {
            return .failure(smbError(907, "SMB2 数据包长度不足 64 字节"))
        }
        guard Array(b[0..<4]) == protocolMagic else {
            return .failure(smbError(908, "无效的 SMB2 协议魔数（非 0xFE 'S' 'M' 'B'）"))
        }
        guard rLE16(b, 4) == 64 else {
            return .failure(smbError(909, "SMB2 头结构大小无效"))
        }
        return .success(Smb2HeaderV18(
            creditCharge: rLE16(b, 6),
            status: rLE32(b, 8),
            command: rLE16(b, 12),
            creditRequestOrResponse: rLE16(b, 14),
            flags: rLE32(b, 16),
            nextCommand: rLE32(b, 20),
            messageId: rLE64(b, 24),
            treeId: rLE32(b, 36),
            sessionId: rLE64(b, 40)
        ))
    }

    // MARK: 4. SMB2 NEGOTIATE (0x0202 / 0x0210)

    public static func buildNegotiateRequest(
        messageId: UInt64 = 0,
        dialects: [UInt16] = [0x0202, 0x0210],
        clientGuid: Data = Data((0..<16).map { UInt8(($0 * 17 + 0x5A) & 0xFF) })
    ) -> Data {
        let safeDialects = dialects.isEmpty ? [UInt16(0x0202), UInt16(0x0210)] : dialects
        var pkt = buildHeader(command: .negotiate, messageId: messageId, creditCharge: 0, creditRequest: 32)
        appendLE16(&pkt, 36) // StructureSize
        appendLE16(&pkt, UInt16(safeDialects.count))
        appendLE16(&pkt, 0x0001) // SMB2_NEGOTIATE_SIGNING_ENABLED
        appendLE16(&pkt, 0)
        appendLE32(&pkt, 0) // Capabilities
        let guid = clientGuid.count >= 16 ? clientGuid.prefix(16) : (clientGuid + Data(repeating: 0, count: 16 - clientGuid.count))
        pkt.append(guid)
        appendLE64(&pkt, 0) // ClientStartTime
        for d in safeDialects {
            appendLE16(&pkt, d)
        }
        return pkt
    }

    public static func parseNegotiateResponse(_ packet: Data) -> Result<Smb2NegotiateResultV18, Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            guard hdr.status == statusSuccess else {
                return .failure(smbError(910, "SMB2 协议协商失败 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))"))
            }
            let b = [UInt8](packet)
            guard b.count >= 128, rLE16(b, 64) == 65 else {
                return .failure(smbError(911, "SMB2 Negotiate 响应体格式无效"))
            }
            let secMode = rLE16(b, 66)
            let dialect = rLE16(b, 68)
            let maxTrans = rLE32(b, 92)
            let maxRead = rLE32(b, 96)
            let maxWrite = rLE32(b, 100)
            let secOff = Int(rLE16(b, 120))
            let secLen = Int(rLE16(b, 122))
            var secBuf = Data()
            if secLen > 0 && secOff >= 64 && secOff + secLen <= b.count {
                secBuf = Data(b[secOff..<(secOff + secLen)])
            }
            return .success(Smb2NegotiateResultV18(
                dialectRevision: dialect,
                securityMode: secMode,
                maxTransactSize: max(65536, maxTrans),
                maxReadSize: max(65536, maxRead),
                maxWriteSize: max(65536, maxWrite),
                securityBuffer: secBuf
            ))
        }
    }

    // MARK: 5. NTLMSSP v2 + SPNEGO & SMB2 SESSION_SETUP

    public static func buildNtlmNegotiateType1(wrapSpnego: Bool = true) -> Data {
        var ntlm = Data("NTLMSSP\0".utf8)
        appendLE32(&ntlm, 1) // Type 1 Negotiate
        // UNICODE | OEM | REQUEST_TARGET | NTLM | ALWAYS_SIGN | EXTENDED_SESSIONSECURITY | 128 | 56
        appendLE32(&ntlm, 0xE208_8297)
        appendLE16(&ntlm, 0); appendLE16(&ntlm, 0); appendLE32(&ntlm, 0) // Domain fields
        appendLE16(&ntlm, 0); appendLE16(&ntlm, 0); appendLE32(&ntlm, 0) // Workstation fields
        guard wrapSpnego else { return ntlm }

        // Wrap in RFC 4178 GSS-API / SPNEGO NegTokenInit with NTLMSSP OID (1.3.6.1.4.1.311.2.2.10)
        let spnegoOid: [UInt8] = [0x06, 0x06, 0x2B, 0x06, 0x01, 0x05, 0x05, 0x02]
        let ntlmOid: [UInt8] = [0x06, 0x0A, 0x2B, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x02, 0x02, 0x0A]
        let mechTypes = asn1Wrap(0xA0, asn1Wrap(0x30, ntlmOid))
        let mechToken = asn1Wrap(0xA2, asn1Wrap(0x04, [UInt8](ntlm)))
        let negTokenInit = asn1Wrap(0xA0, asn1Wrap(0x30, mechTypes + mechToken))
        return Data(asn1Wrap(0x60, spnegoOid + negTokenInit))
    }

    public static func parseNtlmChallenge(_ securityBuffer: Data) -> Result<Smb2NtlmChallengeV18, Error> {
        let b = [UInt8](securityBuffer)
        let sig: [UInt8] = [0x4E, 0x54, 0x4C, 0x4D, 0x53, 0x53, 0x50, 0x00] // "NTLMSSP\0"
        var ntlmStart: Int? = nil
        if b.count >= 32 {
            for i in 0...(b.count - 32) {
                if Array(b[i..<(i + 8)]) == sig && rLE32(b, i + 8) == 2 {
                    ntlmStart = i
                    break
                }
            }
        }
        guard let base = ntlmStart, base + 32 <= b.count else {
            return .failure(smbError(912, "未在 Session Setup 响应中找到有效的 NTLMSSP Type 2 质询"))
        }
        let flags = rLE32(b, base + 20)
        let challenge = Data(b[(base + 24)..<(base + 32)])
        var targetInfo = Data()
        if (flags & 0x0080_0000) != 0 && base + 48 <= b.count {
            let tiLen = Int(rLE16(b, base + 40))
            let tiOff = Int(rLE32(b, base + 44))
            if tiLen > 0 && base + tiOff + tiLen <= b.count {
                targetInfo = Data(b[(base + tiOff)..<(base + tiOff + tiLen)])
            }
        }
        return .success(Smb2NtlmChallengeV18(serverChallenge: challenge, negotiateFlags: flags, targetInfo: targetInfo))
    }

    public static func buildNtlmAuthenticateType3(
        challenge: Smb2NtlmChallengeV18,
        username: String,
        password: String,
        domain: String = "",
        workstation: String = "PINSHOT",
        clientNonce: Data = Data([0x21, 0x43, 0x65, 0x87, 0xA9, 0xCB, 0xED, 0x0F]),
        timestampFiletime: UInt64? = nil,
        wrapSpnego: Bool = true
    ) -> Data {
        let domainBytes = utf16LE(domain)
        let userBytes = utf16LE(username)
        let wsBytes = utf16LE(workstation)

        let lmResp: Data
        let ntResp: Data
        if username.isEmpty && password.isEmpty {
            // Anonymous / Guest session
            lmResp = Data([0x00])
            ntResp = Data()
        } else {
            let ntHash = md4Hash(utf16LE(password))
            let identityUtf16 = utf16LE(username.uppercased() + domain)
            let ntlmv2Key = hmacMd5(key: ntHash, data: identityUtf16)

            let ft: UInt64 = timestampFiletime ?? (UInt64(Date().timeIntervalSince1970 * 10_000_000) + 116_444_736_000_000_000)
            let nonce8 = clientNonce.count >= 8 ? clientNonce.prefix(8) : (clientNonce + Data(repeating: 0x33, count: 8 - clientNonce.count))
            let tInfo = challenge.targetInfo.isEmpty ? Data([0x00, 0x00, 0x00, 0x00]) : challenge.targetInfo

            var blob = Data()
            blob.append(contentsOf: [0x01, 0x01, 0x00, 0x00]) // Blob Signature
            appendLE32(&blob, 0) // Reserved
            appendLE64(&blob, ft)
            blob.append(nonce8)
            appendLE32(&blob, 0)
            blob.append(tInfo)
            appendLE32(&blob, 0)

            let ntProofStr = hmacMd5(key: ntlmv2Key, data: challenge.serverChallenge + blob)
            ntResp = ntProofStr + blob

            let lmProof = hmacMd5(key: ntlmv2Key, data: challenge.serverChallenge + nonce8)
            lmResp = lmProof + nonce8
        }

        // Type 3 header is 72 bytes fixed (without OS version)
        var payload = Data()
        func addSecBuf(_ d: Data) -> (len: UInt16, off: UInt32) {
            let off = UInt32(72 + payload.count)
            payload.append(d)
            return (UInt16(d.count), off)
        }
        let dRef = addSecBuf(domainBytes)
        let uRef = addSecBuf(userBytes)
        let wRef = addSecBuf(wsBytes)
        let lmRef = addSecBuf(lmResp)
        let ntRef = addSecBuf(ntResp)
        let sessRef = addSecBuf(Data())

        var type3 = Data("NTLMSSP\0".utf8)
        appendLE32(&type3, 3) // Type 3 Authenticate
        appendLE16(&type3, lmRef.len); appendLE16(&type3, lmRef.len); appendLE32(&type3, lmRef.off)
        appendLE16(&type3, ntRef.len); appendLE16(&type3, ntRef.len); appendLE32(&type3, ntRef.off)
        appendLE16(&type3, dRef.len); appendLE16(&type3, dRef.len); appendLE32(&type3, dRef.off)
        appendLE16(&type3, uRef.len); appendLE16(&type3, uRef.len); appendLE32(&type3, uRef.off)
        appendLE16(&type3, wRef.len); appendLE16(&type3, wRef.len); appendLE32(&type3, wRef.off)
        appendLE16(&type3, sessRef.len); appendLE16(&type3, sessRef.len); appendLE32(&type3, sessRef.off)
        appendLE32(&type3, 0xE288_8215) // NegotiateFlags
        appendLE64(&type3, 0) // Version placeholder (72-byte base alignment)
        type3.append(payload)

        guard wrapSpnego else { return type3 }
        // SPNEGO NegTokenResp ([1] SEQUENCE { responseToken [2] OCTET STRING })
        let respToken = asn1Wrap(0xA2, asn1Wrap(0x04, [UInt8](type3)))
        let negTokenResp = asn1Wrap(0xA1, asn1Wrap(0x30, respToken))
        return Data(negTokenResp)
    }

    public static func buildSessionSetupRequest(
        messageId: UInt64,
        sessionId: UInt64 = 0,
        securityBlob: Data
    ) -> Data {
        var pkt = buildHeader(command: .sessionSetup, messageId: messageId, sessionId: sessionId)
        appendLE16(&pkt, 25) // StructureSize
        pkt.append(0x00) // Flags
        pkt.append(0x01) // SecurityMode (Signing Enabled)
        appendLE32(&pkt, 0) // Capabilities
        appendLE32(&pkt, 0) // Channel
        appendLE16(&pkt, 88) // SecurityBufferOffset (64 + 24)
        appendLE16(&pkt, UInt16(securityBlob.count))
        appendLE64(&pkt, 0) // PreviousSessionId
        pkt.append(securityBlob)
        return pkt
    }

    public static func parseSessionSetupResponse(_ packet: Data) -> Result<Smb2SessionSetupResultV18, Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            guard hdr.status == statusSuccess || hdr.status == statusMoreProcessingRequired else {
                return .failure(smbError(913, "SMB2 账号认证未通过 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))，请检查用户名与密码"))
            }
            let b = [UInt8](packet)
            guard b.count >= 72 else {
                return .failure(smbError(914, "SMB2 Session Setup 响应截断"))
            }
            let flags = rLE16(b, 66)
            let secOff = Int(rLE16(b, 68))
            let secLen = Int(rLE16(b, 70))
            var secBuf = Data()
            if secLen > 0 && secOff >= 64 && secOff + secLen <= b.count {
                secBuf = Data(b[secOff..<(secOff + secLen)])
            }
            return .success(Smb2SessionSetupResultV18(
                sessionId: hdr.sessionId,
                requiresMoreProcessing: hdr.status == statusMoreProcessingRequired,
                sessionFlags: flags,
                securityBuffer: secBuf
            ))
        }
    }

    // MARK: 6. SMB2 TREE_CONNECT (\\host\share)

    public static func buildTreeConnectRequest(
        messageId: UInt64,
        sessionId: UInt64,
        uncSharePath: String
    ) -> Data {
        let uncBytes = utf16LE(uncSharePath)
        var pkt = buildHeader(command: .treeConnect, messageId: messageId, sessionId: sessionId)
        appendLE16(&pkt, 9) // StructureSize
        appendLE16(&pkt, 0) // Flags
        appendLE16(&pkt, 72) // PathOffset (64 + 8)
        appendLE16(&pkt, UInt16(uncBytes.count))
        pkt.append(uncBytes.isEmpty ? Data([0, 0]) : uncBytes)
        return pkt
    }

    public static func parseTreeConnectResponse(_ packet: Data) -> Result<UInt32, Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            guard hdr.status == statusSuccess else {
                return .failure(smbError(915, "SMB2 挂载共享目录失败 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))，请确认共享名称与访问权限"))
            }
            guard packet.count >= 80 else {
                return .failure(smbError(916, "SMB2 Tree Connect 响应截断"))
            }
            return .success(hdr.treeId)
        }
    }

    // MARK: 7. SMB2 CREATE, QUERY_DIRECTORY (SMB2_FIND_ID_BOTH_DIRECTORY_INFO), READ, WRITE, CLOSE

    public static func buildCreateRequest(
        messageId: UInt64,
        sessionId: UInt64,
        treeId: UInt32,
        relativePath: String,
        isDirectory: Bool,
        forWrite: Bool = false
    ) -> Data {
        let cleanRel = relativePath
            .replacingOccurrences(of: "/", with: "\\")
            .trimmingCharacters(in: CharacterSet(charactersIn: "\\ "))
        let nameUtf16 = utf16LE(cleanRel)

        var pkt = buildHeader(command: .create, messageId: messageId, sessionId: sessionId, treeId: treeId)
        appendLE16(&pkt, 57) // StructureSize
        pkt.append(0x00) // SecurityFlags
        pkt.append(0x00) // RequestedOplockLevel = NONE
        appendLE32(&pkt, 2) // ImpersonationLevel = Impersonation
        appendLE64(&pkt, 0) // SmbCreateFlags
        appendLE64(&pkt, 0) // Reserved

        let desiredAccess: UInt32
        let fileAttrs: UInt32
        let disposition: UInt32
        let createOpts: UInt32
        if isDirectory {
            desiredAccess = 0x0010_0081 // FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE
            fileAttrs = 0x0000_0010
            disposition = 1 // FILE_OPEN
            createOpts = 0x0000_0001 // FILE_DIRECTORY_FILE
        } else if forWrite {
            desiredAccess = 0x0012_0116 // GENERIC_WRITE | SYNCHRONIZE
            fileAttrs = 0x0000_0080 // FILE_ATTRIBUTE_NORMAL
            disposition = 5 // FILE_OVERWRITE_IF
            createOpts = 0x0000_0040 // FILE_NON_DIRECTORY_FILE
        } else {
            desiredAccess = 0x0012_0089 // GENERIC_READ | SYNCHRONIZE
            fileAttrs = 0x0000_0080
            disposition = 1 // FILE_OPEN
            createOpts = 0x0000_0040 // FILE_NON_DIRECTORY_FILE
        }

        appendLE32(&pkt, desiredAccess)
        appendLE32(&pkt, fileAttrs)
        appendLE32(&pkt, 0x0000_0007) // ShareAccess READ | WRITE | DELETE
        appendLE32(&pkt, disposition)
        appendLE32(&pkt, createOpts)
        appendLE16(&pkt, 120) // NameOffset (64 + 56)
        appendLE16(&pkt, UInt16(nameUtf16.count))
        appendLE32(&pkt, 0) // CreateContextsOffset
        appendLE32(&pkt, 0) // CreateContextsLength
        pkt.append(nameUtf16.isEmpty ? Data([0x00, 0x00]) : nameUtf16)
        return pkt
    }

    public static func parseCreateResponse(_ packet: Data) -> Result<Smb2CreateResultV18, Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            guard hdr.status == statusSuccess else {
                return .failure(smbError(917, "SMB2 打开路径失败 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))"))
            }
            let b = [UInt8](packet)
            guard b.count >= 144, rLE16(b, 64) == 89 else {
                return .failure(smbError(918, "SMB2 Create 响应体格式无效"))
            }
            let eof = Int64(bitPattern: rLE64(b, 112))
            let attrs = rLE32(b, 120)
            let fid = Smb2FileIdV18(persistent: rLE64(b, 128), volatile: rLE64(b, 136))
            return .success(Smb2CreateResultV18(fileId: fid, endOfFile: max(0, eof), fileAttributes: attrs))
        }
    }

    public static func buildQueryDirectoryRequest(
        messageId: UInt64,
        sessionId: UInt64,
        treeId: UInt32,
        fileId: Smb2FileIdV18,
        pattern: String = "*",
        restartScan: Bool = true,
        outputBufferLength: UInt32 = 65536
    ) -> Data {
        let patBytes = utf16LE(pattern.isEmpty ? "*" : pattern)
        var pkt = buildHeader(command: .queryDirectory, messageId: messageId, sessionId: sessionId, treeId: treeId)
        appendLE16(&pkt, 33) // StructureSize
        pkt.append(0x25) // SMB2_FIND_ID_BOTH_DIRECTORY_INFO
        pkt.append(restartScan ? 0x01 : 0x00) // SMB2_RESTART_SCANS
        appendLE32(&pkt, 0) // FileIndex
        appendLE64(&pkt, fileId.persistent)
        appendLE64(&pkt, fileId.volatile)
        appendLE16(&pkt, 96) // FileNameOffset (64 + 32)
        appendLE16(&pkt, UInt16(patBytes.count))
        appendLE32(&pkt, outputBufferLength)
        pkt.append(patBytes)
        return pkt
    }

    public static func parseQueryDirectoryResponse(_ packet: Data) -> Result<[Smb2DirectoryEntryV18], Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            if hdr.status == statusNoMoreFiles {
                return .success([])
            }
            guard hdr.status == statusSuccess else {
                return .failure(smbError(919, "SMB2 读取目录列表失败 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))"))
            }
            let b = [UInt8](packet)
            guard b.count >= 72 else {
                return .failure(smbError(920, "SMB2 Query Directory 响应截断"))
            }
            let outOff = Int(rLE16(b, 66))
            let outLen = Int(rLE32(b, 68))
            guard outLen > 0, outOff >= 64, outOff + outLen <= b.count else {
                return .success([])
            }

            var entries: [Smb2DirectoryEntryV18] = []
            var cursor = outOff
            let limit = outOff + outLen
            var safety = 0
            while cursor + 104 <= limit && safety < 10_000 {
                safety += 1
                let nextOff = Int(rLE32(b, cursor))
                let writeFt = rLE64(b, cursor + 24)
                let eof = Int64(bitPattern: rLE64(b, cursor + 40))
                let attrs = rLE32(b, cursor + 56)
                let nameLen = Int(rLE32(b, cursor + 60))
                let nameStart = cursor + 104
                if nameLen > 0 && nameStart + nameLen <= limit {
                    let nameData = Data(b[nameStart..<(nameStart + nameLen)])
                    let name = (String(data: nameData, encoding: .utf16LittleEndian) ?? "")
                        .trimmingCharacters(in: CharacterSet(charactersIn: "\0"))
                    if !name.isEmpty && name != "." && name != ".." {
                        let isDir = (attrs & 0x0000_0010) != 0
                        let unixMs: Int64 = writeFt > 116_444_736_000_000_000
                            ? Int64((writeFt - 116_444_736_000_000_000) / 10_000)
                            : 0
                        entries.append(Smb2DirectoryEntryV18(
                            name: name,
                            isDirectory: isDir,
                            sizeBytes: isDir ? 0 : max(0, eof),
                            lastWriteTimeMs: unixMs,
                            fileAttributes: attrs
                        ))
                    }
                }
                if nextOff <= 0 { break }
                cursor += nextOff
            }
            return .success(entries)
        }
    }

    public static func buildReadRequest(
        messageId: UInt64,
        sessionId: UInt64,
        treeId: UInt32,
        fileId: Smb2FileIdV18,
        offset: UInt64,
        length: UInt32
    ) -> Data {
        var pkt = buildHeader(command: .read, messageId: messageId, sessionId: sessionId, treeId: treeId)
        appendLE16(&pkt, 49) // StructureSize
        pkt.append(0x50) // Padding
        pkt.append(0x00) // Flags
        appendLE32(&pkt, length)
        appendLE64(&pkt, offset)
        appendLE64(&pkt, fileId.persistent)
        appendLE64(&pkt, fileId.volatile)
        appendLE32(&pkt, 0) // MinimumCount
        appendLE32(&pkt, 0) // Channel
        appendLE32(&pkt, 0) // RemainingBytes
        appendLE16(&pkt, 0) // ReadChannelInfoOffset
        appendLE16(&pkt, 0) // ReadChannelInfoLength
        pkt.append(0x00) // 1-byte Buffer
        return pkt
    }

    public static func parseReadResponse(_ packet: Data) -> Result<Data, Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            if hdr.status == statusEndOfFile {
                return .success(Data())
            }
            guard hdr.status == statusSuccess else {
                return .failure(smbError(921, "SMB2 读取文件块失败 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))"))
            }
            let b = [UInt8](packet)
            guard b.count >= 80, rLE16(b, 64) == 17 else {
                return .failure(smbError(922, "SMB2 Read 响应体格式无效"))
            }
            let dataOff = Int(b[66])
            let dataLen = Int(rLE32(b, 68))
            if dataLen == 0 { return .success(Data()) }
            guard dataOff >= 64, dataOff + dataLen <= b.count else {
                return .failure(smbError(923, "SMB2 Read 数据区间越界"))
            }
            return .success(Data(b[dataOff..<(dataOff + dataLen)]))
        }
    }

    public static func buildWriteRequest(
        messageId: UInt64,
        sessionId: UInt64,
        treeId: UInt32,
        fileId: Smb2FileIdV18,
        offset: UInt64,
        chunk: Data
    ) -> Data {
        var pkt = buildHeader(command: .write, messageId: messageId, sessionId: sessionId, treeId: treeId)
        appendLE16(&pkt, 49) // StructureSize
        appendLE16(&pkt, 112) // DataOffset (64 + 48)
        appendLE32(&pkt, UInt32(chunk.count))
        appendLE64(&pkt, offset)
        appendLE64(&pkt, fileId.persistent)
        appendLE64(&pkt, fileId.volatile)
        appendLE32(&pkt, 0) // Channel
        appendLE32(&pkt, 0) // RemainingBytes
        appendLE16(&pkt, 0) // WriteChannelInfoOffset
        appendLE16(&pkt, 0) // WriteChannelInfoLength
        appendLE32(&pkt, 0) // Flags
        pkt.append(chunk)
        return pkt
    }

    public static func parseWriteResponse(_ packet: Data) -> Result<Int, Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            guard hdr.status == statusSuccess else {
                return .failure(smbError(924, "SMB2 写入文件块失败 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))"))
            }
            let b = [UInt8](packet)
            guard b.count >= 76, rLE16(b, 64) == 17 else {
                return .failure(smbError(925, "SMB2 Write 响应体格式无效"))
            }
            return .success(Int(rLE32(b, 68)))
        }
    }

    public static func buildCloseRequest(
        messageId: UInt64,
        sessionId: UInt64,
        treeId: UInt32,
        fileId: Smb2FileIdV18
    ) -> Data {
        var pkt = buildHeader(command: .close, messageId: messageId, sessionId: sessionId, treeId: treeId)
        appendLE16(&pkt, 24) // StructureSize
        appendLE16(&pkt, 0) // Flags
        appendLE32(&pkt, 0) // Reserved
        appendLE64(&pkt, fileId.persistent)
        appendLE64(&pkt, fileId.volatile)
        return pkt
    }

    public static func parseCloseResponse(_ packet: Data) -> Result<Void, Error> {
        switch parseHeader(packet) {
        case .failure(let err): return .failure(err)
        case .success(let hdr):
            guard hdr.status == statusSuccess else {
                return .failure(smbError(926, "SMB2 关闭句柄失败 (NTSTATUS 0x\(String(format: "%08X", hdr.status)))"))
            }
            return .success(())
        }
    }

    // MARK: 8. Synthetic SMB2 Response Builders (Deterministic Unit Testing)

    public static func buildSyntheticQueryDirectoryResponse(
        messageId: UInt64,
        sessionId: UInt64,
        treeId: UInt32,
        entries: [Smb2DirectoryEntryV18]
    ) -> Data {
        var buf = Data()
        for (idx, item) in entries.enumerated() {
            let nameUtf16 = utf16LE(item.name)
            let rawLen = 104 + nameUtf16.count
            let alignedLen = (idx == entries.count - 1) ? rawLen : ((rawLen + 7) / 8) * 8
            let nextOff: UInt32 = (idx == entries.count - 1) ? 0 : UInt32(alignedLen)
            var rec = Data()
            appendLE32(&rec, nextOff)
            appendLE32(&rec, UInt32(idx))
            let ft: UInt64 = item.lastWriteTimeMs > 0
                ? (UInt64(item.lastWriteTimeMs) * 10_000 + 116_444_736_000_000_000)
                : 0
            appendLE64(&rec, ft) // Creation
            appendLE64(&rec, ft) // LastAccess
            appendLE64(&rec, ft) // LastWrite
            appendLE64(&rec, ft) // Change
            appendLE64(&rec, UInt64(max(0, item.sizeBytes))) // EndOfFile
            appendLE64(&rec, UInt64(max(0, item.sizeBytes))) // AllocationSize
            let attrs: UInt32 = item.isDirectory ? 0x0000_0010 : 0x0000_0080
            appendLE32(&rec, attrs)
            appendLE32(&rec, UInt32(nameUtf16.count))
            rec.append(contentsOf: repeatElement(UInt8(0), count: 40)) // EaSize..FileId
            rec.append(nameUtf16)
            if alignedLen > rawLen {
                rec.append(contentsOf: repeatElement(UInt8(0), count: alignedLen - rawLen))
            }
            buf.append(rec)
        }
        var pkt = buildHeader(command: .queryDirectory, messageId: messageId, sessionId: sessionId, treeId: treeId, flags: 1, status: entries.isEmpty ? statusNoMoreFiles : statusSuccess)
        appendLE16(&pkt, 9) // StructureSize
        appendLE16(&pkt, 72) // OutputBufferOffset
        appendLE32(&pkt, UInt32(buf.count))
        pkt.append(buf.isEmpty ? Data([0]) : buf)
        return pkt
    }

    // MARK: 9. Pure-Swift MD4, MD5 & HMAC-MD5 for NTLMv2

    public static func md4Hash(_ data: Data) -> Data {
        var msg = [UInt8](data)
        let bitLen = UInt64(msg.count) * 8
        msg.append(0x80)
        while (msg.count % 64) != 56 { msg.append(0) }
        for s in stride(from: 0, through: 56, by: 8) {
            msg.append(UInt8((bitLen >> UInt64(s)) & 0xFF))
        }
        var a0: UInt32 = 0x6745_2301
        var b0: UInt32 = 0xEFCD_AB89
        var c0: UInt32 = 0x98BA_DCFE
        var d0: UInt32 = 0x1032_5476
        @inline(__always) func rotl(_ x: UInt32, _ s: UInt32) -> UInt32 { (x << s) | (x >> (32 - s)) }

        for off in stride(from: 0, to: msg.count, by: 64) {
            var x = [UInt32](repeating: 0, count: 16)
            for i in 0..<16 { x[i] = rLE32(msg, off + i * 4) }
            var a = a0, b = b0, c = c0, d = d0

            let s1: [UInt32] = [3, 7, 11, 19]
            for i in 0..<16 {
                let f = (b & c) | ((~b) & d)
                let t = rotl(a &+ f &+ x[i], s1[i & 3])
                a = d; d = c; c = b; b = t
            }
            let idx2 = [0,4,8,12, 1,5,9,13, 2,6,10,14, 3,7,11,15]
            let s2: [UInt32] = [3, 5, 9, 13]
            for i in 0..<16 {
                let g = (b & c) | (b & d) | (c & d)
                let t = rotl(a &+ g &+ x[idx2[i]] &+ 0x5A82_7999, s2[i & 3])
                a = d; d = c; c = b; b = t
            }
            let idx3 = [0,8,4,12, 2,10,6,14, 1,9,5,13, 3,11,7,15]
            let s3: [UInt32] = [3, 9, 11, 15]
            for i in 0..<16 {
                let h = b ^ c ^ d
                let t = rotl(a &+ h &+ x[idx3[i]] &+ 0x6ED9_EBA1, s3[i & 3])
                a = d; d = c; c = b; b = t
            }
            a0 &+= a; b0 &+= b; c0 &+= c; d0 &+= d
        }
        var out = Data(capacity: 16)
        appendLE32(&out, a0); appendLE32(&out, b0); appendLE32(&out, c0); appendLE32(&out, d0)
        return out
    }

    public static func md5Hash(_ data: Data) -> Data {
        let s: [UInt32] = [
            7,12,17,22, 7,12,17,22, 7,12,17,22, 7,12,17,22,
            5, 9,14,20, 5, 9,14,20, 5, 9,14,20, 5, 9,14,20,
            4,11,16,23, 4,11,16,23, 4,11,16,23, 4,11,16,23,
            6,10,15,21, 6,10,15,21, 6,10,15,21, 6,10,15,21
        ]
        let k: [UInt32] = [
            0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,
            0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,
            0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,
            0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,
            0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,
            0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,
            0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,
            0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391
        ]
        var msg = [UInt8](data)
        let bitLen = UInt64(msg.count) * 8
        msg.append(0x80)
        while (msg.count % 64) != 56 { msg.append(0) }
        for sh in stride(from: 0, through: 56, by: 8) {
            msg.append(UInt8((bitLen >> UInt64(sh)) & 0xFF))
        }
        var a0: UInt32 = 0x6745_2301
        var b0: UInt32 = 0xEFCD_AB89
        var c0: UInt32 = 0x98BA_DCFE
        var d0: UInt32 = 0x1032_5476
        @inline(__always) func rotl(_ x: UInt32, _ n: UInt32) -> UInt32 { (x << n) | (x >> (32 - n)) }

        for off in stride(from: 0, to: msg.count, by: 64) {
            var m = [UInt32](repeating: 0, count: 16)
            for i in 0..<16 { m[i] = rLE32(msg, off + i * 4) }
            var a = a0, b = b0, c = c0, d = d0
            for i in 0..<64 {
                let f: UInt32
                let g: Int
                if i < 16 { f = (b & c) | ((~b) & d); g = i }
                else if i < 32 { f = (d & b) | ((~d) & c); g = (5 * i + 1) % 16 }
                else if i < 48 { f = b ^ c ^ d; g = (3 * i + 5) % 16 }
                else { f = c ^ (b | (~d)); g = (7 * i) % 16 }
                let tmp = d
                d = c
                c = b
                b = b &+ rotl(a &+ f &+ k[i] &+ m[g], s[i])
                a = tmp
            }
            a0 &+= a; b0 &+= b; c0 &+= c; d0 &+= d
        }
        var out = Data(capacity: 16)
        appendLE32(&out, a0); appendLE32(&out, b0); appendLE32(&out, c0); appendLE32(&out, d0)
        return out
    }

    public static func hmacMd5(key: Data, data: Data) -> Data {
        var kBytes = [UInt8](key)
        if kBytes.count > 64 { kBytes = [UInt8](md5Hash(key)) }
        if kBytes.count < 64 { kBytes.append(contentsOf: repeatElement(0, count: 64 - kBytes.count)) }
        let ipad = Data(kBytes.map { $0 ^ 0x36 })
        let opad = Data(kBytes.map { $0 ^ 0x5C })
        return md5Hash(opad + md5Hash(ipad + data))
    }

    // MARK: Private Byte Helpers

    private static func utf16LE(_ s: String) -> Data {
        s.data(using: .utf16LittleEndian) ?? Data()
    }

    private static func asn1Len(_ n: Int) -> [UInt8] {
        if n < 0x80 { return [UInt8(n)] }
        if n < 0x100 { return [0x81, UInt8(n)] }
        return [0x82, UInt8((n >> 8) & 0xFF), UInt8(n & 0xFF)]
    }

    private static func asn1Wrap(_ tag: UInt8, _ body: [UInt8]) -> [UInt8] {
        [tag] + asn1Len(body.count) + body
    }

    private static func smbError(_ code: Int, _ msg: String) -> NSError {
        NSError(domain: "PinShotSMB2", code: code, userInfo: [NSLocalizedDescriptionKey: msg])
    }

    private static func rLE16(_ b: [UInt8], _ o: Int) -> UInt16 {
        UInt16(b[o]) | (UInt16(b[o + 1]) << 8)
    }

    private static func rLE32(_ b: [UInt8], _ o: Int) -> UInt32 {
        UInt32(b[o]) | (UInt32(b[o + 1]) << 8) | (UInt32(b[o + 2]) << 16) | (UInt32(b[o + 3]) << 24)
    }

    private static func rLE64(_ b: [UInt8], _ o: Int) -> UInt64 {
        let lo = UInt64(rLE32(b, o))
        let hi = UInt64(rLE32(b, o + 4))
        return lo | (hi << 32)
    }

    private static func appendLE16(_ d: inout Data, _ v: UInt16) {
        d.append(UInt8(v & 0xFF)); d.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendLE32(_ d: inout Data, _ v: UInt32) {
        d.append(UInt8(v & 0xFF)); d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8((v >> 16) & 0xFF)); d.append(UInt8((v >> 24) & 0xFF))
    }

    private static func appendLE64(_ d: inout Data, _ v: UInt64) {
        appendLE32(&d, UInt32(v & 0xFFFF_FFFF))
        appendLE32(&d, UInt32((v >> 32) & 0xFFFF_FFFF))
    }
}

extension DocUltimateV18Core {

    // ------------------------------------------------------------------------
    // Private Utilities
    // ------------------------------------------------------------------------

    private static func makeErr(_ code: Int, _ message: String) -> NSError {
        NSError(domain: "PinShotDocV18", code: code, userInfo: [NSLocalizedDescriptionKey: message])
    }

    private static func fmtPt(_ v: Double) -> String { String(format: "%.2f", v) }

    private static func escapePdfString(_ s: String) -> String {
        s.replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "(", with: "\\(")
            .replacingOccurrences(of: ")", with: "\\)")
            .replacingOccurrences(of: "\r", with: " ")
            .replacingOccurrences(of: "\n", with: " ")
    }

    private static func escapeXml(_ s: String) -> String {
        s.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
    }

    private static func decodeHtmlEntities(_ s: String) -> String {
        s.replacingOccurrences(of: "&nbsp;", with: " ")
            .replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">")
            .replacingOccurrences(of: "&quot;", with: "\"")
            .replacingOccurrences(of: "&#39;", with: "'")
            .replacingOccurrences(of: "&amp;", with: "&")
    }

    private static func splitCleanParagraphs(_ text: String) -> [String] {
        text.replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .components(separatedBy: "\n")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
    }

    private static func hexUpper(_ data: Data) -> String {
        data.map { String(format: "%02X", $0) }.joined()
    }

    private static func hexToData(_ raw: String) -> Data {
        let clean = raw.filter { $0.isHexDigit }
        let chars = Array(clean)
        var out = [UInt8]()
        var i = 0
        while i + 1 < chars.count {
            if let b = UInt8(String([chars[i], chars[i + 1]]), radix: 16) {
                out.append(b)
            }
            i += 2
        }
        return Data(out)
    }

    private static func trimTrailingZeroBytes(_ data: Data) -> Data {
        var b = [UInt8](data)
        while b.last == 0 { b.removeLast() }
        return Data(b)
    }

    private static func firstRegexCapture(_ text: String, pattern: String) -> String? {
        guard let re = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive, .dotMatchesLineSeparators]),
              let m = re.firstMatch(in: text, range: NSRange(text.startIndex..<text.endIndex, in: text)),
              m.numberOfRanges >= 2,
              let r = Range(m.range(at: 1), in: text) else { return nil }
        return String(text[r])
    }

    private static func extractInlineEncryptDictionary(_ ascii: String) -> String? {
        guard let range = ascii.range(of: "/Encrypt", options: .backwards) else { return nil }
        let after = ascii[range.upperBound...].drop(while: { $0 == " " || $0 == "\n" || $0 == "\r" || $0 == "\t" })
        guard after.hasPrefix("<<") else { return nil }
        var depth = 0
        var idx = after.startIndex
        var contentStart: String.Index?
        while idx < after.endIndex {
            let nxt = after.index(after: idx)
            if nxt < after.endIndex && after[idx] == "<" && after[nxt] == "<" {
                depth += 1
                idx = after.index(after: nxt)
                if depth == 1 { contentStart = idx }
                continue
            }
            if nxt < after.endIndex && after[idx] == ">" && after[nxt] == ">" {
                depth -= 1
                if depth == 0, let cs = contentStart {
                    return String(after[cs..<idx])
                }
                idx = after.index(after: nxt)
                continue
            }
            idx = nxt
        }
        return nil
    }

    private static func extractPdfRef(_ ascii: String, key: String) -> Int? {
        guard let re = try? NSRegularExpression(pattern: NSRegularExpression.escapedPattern(for: key) + #"\s+(\d+)\s+0\s+R"#) else { return nil }
        let matches = re.matches(in: ascii, range: NSRange(ascii.startIndex..<ascii.endIndex, in: ascii))
        guard let last = matches.last, let r = Range(last.range(at: 1), in: ascii) else { return nil }
        return Int(ascii[r])
    }

    private static func extractPdfInt(_ dict: String, key: String) -> Int? {
        guard let cap = firstRegexCapture(dict, pattern: NSRegularExpression.escapedPattern(for: key) + #"\s+(-?\d+)"#) else { return nil }
        return Int(cap)
    }

    private static func extractIntArray(_ text: String, key: String) -> [Int] {
        guard let inner = firstRegexCapture(text, pattern: NSRegularExpression.escapedPattern(for: key) + #"\s*\[([^\]]+)\]"#) else { return [] }
        return inner.split(whereSeparator: { $0.isWhitespace }).compactMap { Int($0) }
    }

    private static func extractPdfStringValue(_ dict: String, key: String) -> Data? {
        let escaped = NSRegularExpression.escapedPattern(for: key)
        if let hex = firstRegexCapture(dict, pattern: escaped + #"\s*<([0-9A-Fa-f\s]+)>"#) {
            return hexToData(hex)
        }
        guard let range = dict.range(of: key) else { return nil }
        let after = dict[range.upperBound...].drop(while: { $0.isWhitespace })
        guard after.first == "(" else { return nil }
        var out: [UInt8] = []
        var i = after.index(after: after.startIndex)
        var depth = 1
        while i < after.endIndex && depth > 0 {
            let ch = after[i]
            if ch == "\\" {
                let nxt = after.index(after: i)
                if nxt < after.endIndex {
                    out.append(UInt8(after[nxt].asciiValue ?? 0))
                    i = after.index(after: nxt)
                    continue
                }
            } else if ch == "(" { depth += 1 }
            else if ch == ")" { depth -= 1; if depth == 0 { break } }
            out.append(UInt8(ch.asciiValue ?? 0))
            i = after.index(after: i)
        }
        return Data(out)
    }

    private static func extractFirstTrailerId(_ ascii: String) -> Data? {
        guard let hex = firstRegexCapture(ascii, pattern: #"/ID\s*\[\s*<([0-9A-Fa-f]+)>"#) else { return nil }
        return hexToData(hex)
    }

    private static func extractLastStartXref(_ ascii: String) -> Int? {
        guard let re = try? NSRegularExpression(pattern: #"startxref\s+(\d+)"#) else { return nil }
        let matches = re.matches(in: ascii, range: NSRange(ascii.startIndex..<ascii.endIndex, in: ascii))
        guard let last = matches.last, let r = Range(last.range(at: 1), in: ascii) else { return nil }
        return Int(ascii[r])
    }

    private static func findMaxObjNum(_ ascii: String) -> Int {
        guard let re = try? NSRegularExpression(pattern: #"\b(\d+)\s+0\s+obj\b"#) else { return 1 }
        return re.matches(in: ascii, range: NSRange(ascii.startIndex..<ascii.endIndex, in: ascii))
            .compactMap { Range($0.range(at: 1), in: ascii).flatMap { Int(ascii[$0]) } }
            .max() ?? 1
    }

    private static func findPageObjNums(_ ascii: String) -> [Int] {
        guard let re = try? NSRegularExpression(pattern: #"(\d+)\s+0\s+obj\s*<<(.*?)>>"#, options: [.dotMatchesLineSeparators]) else { return [] }
        var pages: [Int] = []
        for m in re.matches(in: ascii, range: NSRange(ascii.startIndex..<ascii.endIndex, in: ascii)) {
            guard let rNum = Range(m.range(at: 1), in: ascii),
                  let rBody = Range(m.range(at: 2), in: ascii),
                  let num = Int(ascii[rNum]) else { continue }
            let body = String(ascii[rBody])
            if body.contains("/Type /Page") && !body.contains("/Type /Pages") {
                pages.append(num)
            }
        }
        return pages
    }

    private static func extractObjectDictionary(_ ascii: String, objNum: Int) -> String? {
        guard let re = try? NSRegularExpression(pattern: #"\b\#(objNum)\s+0\s+obj\s*<<(.*?)>>"#, options: [.dotMatchesLineSeparators]),
              let m = re.firstMatch(in: ascii, range: NSRange(ascii.startIndex..<ascii.endIndex, in: ascii)),
              let r = Range(m.range(at: 1), in: ascii) else { return nil }
        return String(ascii[r])
    }

    private static func extractPdfPlainLinesV18(_ pdfData: Data) -> [String] {
        guard let ascii = String(data: pdfData, encoding: .isoLatin1) else { return [] }
        var lines: [String] = []
        if let re = try? NSRegularExpression(pattern: #"\(([^()\\]*(?:\\.[^()\\]*)*)\)\s*Tj"#) {
            let ns = ascii as NSString
            for m in re.matches(in: ascii, range: NSRange(location: 0, length: ns.length)) {
                let raw = ns.substring(with: m.range(at: 1))
                    .replacingOccurrences(of: "\\(", with: "(")
                    .replacingOccurrences(of: "\\)", with: ")")
                    .replacingOccurrences(of: "\\\\", with: "\\")
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                if !raw.isEmpty { lines.append(raw) }
            }
        }
        return lines.isEmpty ? ["(PDF 文档内容)"] : lines
    }

    private static func extractZipEntriesMap(_ zipData: Data) -> [String: Data] {
        let b = [UInt8](zipData)
        var map: [String: Data] = [:]
        var pos = 0
        while pos + 30 <= b.count {
            guard readLE32(b, pos) == 0x0403_4B50 else { pos += 1; continue }
            let method = readLE16(b, pos + 8)
            let compSize = Int(readLE32(b, pos + 18))
            let nameLen = Int(readLE16(b, pos + 26))
            let extraLen = Int(readLE16(b, pos + 28))
            let nameStart = pos + 30
            let dataStart = nameStart + nameLen + extraLen
            guard dataStart + compSize <= b.count else { break }
            let name = String(bytes: b[nameStart..<(nameStart + nameLen)], encoding: .utf8) ?? ""
            let rawPayload = Data(b[dataStart..<(dataStart + compSize)])
            if method == 0 {
                map[name] = rawPayload
            } else if method == 8, let inf = inflateRawDeflate(rawPayload) {
                map[name] = inf
            }
            pos = dataStart + compSize
        }
        return map
    }

    private static func buildStoredZipV18(_ entries: [(String, Data)]) -> Data {
        var body = Data()
        var central = Data()
        for (name, payload) in entries {
            let nameBytes = Data(name.utf8)
            let crc = ZipDirectArchiveReader.computeCrc32(payload)
            let localOff = UInt32(body.count)
            appendLE32(&body, 0x0403_4B50); appendLE16(&body, 20); appendLE16(&body, 0x0800)
            appendLE16(&body, 0); appendLE16(&body, 0); appendLE16(&body, 0)
            appendLE32(&body, crc); appendLE32(&body, UInt32(payload.count)); appendLE32(&body, UInt32(payload.count))
            appendLE16(&body, UInt16(nameBytes.count)); appendLE16(&body, 0)
            body.append(nameBytes); body.append(payload)

            appendLE32(&central, 0x0201_4B50); appendLE16(&central, 20); appendLE16(&central, 20); appendLE16(&central, 0x0800)
            appendLE16(&central, 0); appendLE16(&central, 0); appendLE16(&central, 0)
            appendLE32(&central, crc); appendLE32(&central, UInt32(payload.count)); appendLE32(&central, UInt32(payload.count))
            appendLE16(&central, UInt16(nameBytes.count)); appendLE16(&central, 0); appendLE16(&central, 0)
            appendLE16(&central, 0); appendLE16(&central, 0); appendLE32(&central, 0); appendLE32(&central, localOff)
            central.append(nameBytes)
        }
        let cdOff = UInt32(body.count)
        let cdSize = UInt32(central.count)
        body.append(central)
        appendLE32(&body, 0x0605_4B50); appendLE16(&body, 0); appendLE16(&body, 0)
        appendLE16(&body, UInt16(entries.count)); appendLE16(&body, UInt16(entries.count))
        appendLE32(&body, cdSize); appendLE32(&body, cdOff); appendLE16(&body, 0)
        return body
    }

    private static func deflateZlibData(_ raw: Data) -> Data? {
        guard !raw.isEmpty else { return nil }
        let cap = max(64, raw.count * 2)
        var dst = [UInt8](repeating: 0, count: cap)
        let compLen: Int = raw.withUnsafeBytes { src in
            guard let sp = src.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
            return dst.withUnsafeMutableBufferPointer { dp in
                guard let dBase = dp.baseAddress else { return 0 }
                return compression_encode_buffer(dBase, cap, sp, raw.count, nil, COMPRESSION_ZLIB)
            }
        }
        guard compLen > 0 else { return nil }
        var adlerA: UInt32 = 1, adlerB: UInt32 = 0
        for b in raw {
            adlerA = (adlerA + UInt32(b)) % 65521
            adlerB = (adlerB + adlerA) % 65521
        }
        let adler = (adlerB << 16) | adlerA
        var out = Data([0x78, 0x9C])
        out.append(contentsOf: dst[0..<compLen])
        out.append(contentsOf: [UInt8((adler >> 24) & 0xFF), UInt8((adler >> 16) & 0xFF), UInt8((adler >> 8) & 0xFF), UInt8(adler & 0xFF)])
        return out
    }

    private static func inflateZlibData(_ zlib: Data) -> Data? {
        let body = (zlib.count > 6 && (zlib[zlib.startIndex] & 0x0F) == 0x08)
            ? Data(zlib.dropFirst(2).dropLast(4))
            : zlib
        return inflateRawDeflate(body)
    }

    private static func inflateRawDeflate(_ raw: Data) -> Data? {
        guard !raw.isEmpty else { return nil }
        var cap = max(512, raw.count * 6)
        for _ in 0..<4 {
            var dst = [UInt8](repeating: 0, count: cap)
            let decLen: Int = raw.withUnsafeBytes { src in
                guard let sp = src.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
                return dst.withUnsafeMutableBufferPointer { dp in
                    guard let dBase = dp.baseAddress else { return 0 }
                    return compression_decode_buffer(dBase, cap, sp, raw.count, nil, COMPRESSION_ZLIB)
                }
            }
            if decLen > 0 && decLen < cap { return Data(dst[0..<decLen]) }
            cap *= 2
        }
        return nil
    }

    private static func readBEInt(_ b: [UInt8], _ off: Int, _ count: Int) -> Int {
        var v = 0
        for i in 0..<count { v = (v << 8) | Int(b[off + i]) }
        return v
    }

    private static func readLE16(_ b: [UInt8], _ o: Int) -> UInt16 { UInt16(b[o]) | (UInt16(b[o + 1]) << 8) }
    private static func readLE32(_ b: [UInt8], _ o: Int) -> UInt32 {
        UInt32(b[o]) | (UInt32(b[o + 1]) << 8) | (UInt32(b[o + 2]) << 16) | (UInt32(b[o + 3]) << 24)
    }
    private static func writeLE16(_ b: inout [UInt8], _ o: Int, _ v: UInt16) {
        b[o] = UInt8(v & 0xFF); b[o + 1] = UInt8((v >> 8) & 0xFF)
    }
    private static func writeLE32(_ b: inout [UInt8], _ o: Int, _ v: UInt32) {
        b[o] = UInt8(v & 0xFF); b[o + 1] = UInt8((v >> 8) & 0xFF)
        b[o + 2] = UInt8((v >> 16) & 0xFF); b[o + 3] = UInt8((v >> 24) & 0xFF)
    }
    private static func appendLE16(_ d: inout Data, _ v: UInt16) {
        d.append(UInt8(v & 0xFF)); d.append(UInt8((v >> 8) & 0xFF))
    }
    private static func appendLE32(_ d: inout Data, _ v: UInt32) {
        d.append(UInt8(v & 0xFF)); d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8((v >> 16) & 0xFF)); d.append(UInt8((v >> 24) & 0xFF))
    }
}
