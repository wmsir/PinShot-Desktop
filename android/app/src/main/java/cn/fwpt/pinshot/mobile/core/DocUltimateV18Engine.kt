package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.math.BigInteger
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.Charset
import java.nio.charset.StandardCharsets
import java.security.KeyFactory
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.Signature
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import java.security.spec.PKCS8EncodedKeySpec
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import java.util.zip.Deflater
import java.util.zip.Inflater
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// ============================================================================
// PinShot Document & Crypto Ultimate v1.18 Engine (100% Pure JVM)
// Covers Items #11, #12, #13, #14, #15, #16
// ============================================================================

enum class PdfCipherKind(val label: String) {
    NONE("未加密"),
    RC4_40("RC4-40 (PDF 1.4)"),
    RC4_128("RC4-128 (PDF 1.4/1.6)"),
    AES_128_CBC("AES-128-CBC (PDF 1.6 V4/R4)"),
    AES_256_R5("AES-256-CBC (PDF 1.7 Ext3 V5/R5)"),
    AES_256_R6("AES-256-CBC (PDF 2.0 V5/R6)")
}

data class ModernPdfEncryptDict(
    val version: Int,
    val revision: Int,
    val keyLenBytes: Int,
    val permissions: Int,
    val oEntry: ByteArray,
    val uEntry: ByteArray,
    val oeEntry: ByteArray = ByteArray(0),
    val ueEntry: ByteArray = ByteArray(0),
    val permsEntry: ByteArray = ByteArray(0),
    val fileId: ByteArray = ByteArray(0),
    val encryptMetadata: Boolean = true,
    val cipherKind: PdfCipherKind = PdfCipherKind.RC4_128,
    val isInlineTrailerDict: Boolean = false,
    val encryptObjNum: Int? = null
)

data class ParsedXrefStreamInfo(
    val xrefObjNum: Int,
    val xrefStartOffset: Int,
    val rootObjNum: Int,
    val size: Int,
    val prevOffset: Int,
    val encryptObjNum: Int?,
    val idHexFirst: String,
    val objectOffsets: Map<Int, Int>
)

data class Sm2KeyPair(
    val privateKeyD: BigInteger,
    val publicKeyX: BigInteger,
    val publicKeyY: BigInteger
)

data class Sm2Signature(
    val r: BigInteger,
    val s: BigInteger
) {
    fun toDer(): ByteArray {
        val rBytes = toUnsignedDerInt(r)
        val sBytes = toUnsignedDerInt(s)
        val body = ByteArrayOutputStream().apply {
            write(0x02); writeDerLen(this, rBytes.size); write(rBytes)
            write(0x02); writeDerLen(this, sBytes.size); write(sBytes)
        }.toByteArray()
        return ByteArrayOutputStream().apply {
            write(0x30); writeDerLen(this, body.size); write(body)
        }.toByteArray()
    }

    companion object {
        private fun toUnsignedDerInt(v: BigInteger): ByteArray {
            val raw = v.toByteArray()
            return if (raw.isNotEmpty() && (raw[0].toInt() and 0x80) != 0) byteArrayOf(0) + raw else raw
        }

        private fun writeDerLen(out: ByteArrayOutputStream, len: Int) {
            when {
                len < 0x80 -> out.write(len)
                len < 0x100 -> { out.write(0x81); out.write(len) }
                else -> { out.write(0x82); out.write((len ushr 8) and 0xFF); out.write(len and 0xFF) }
            }
        }
    }
}

enum class SealSignatureAlgorithm(val label: String) {
    RSA_SHA256("RSA-SHA256"),
    ECDSA_P256("ECDSA P-256"),
    ECDSA_P384("ECDSA P-384"),
    SM2_SM3("国密 SM2+SM3")
}

data class SealVerifyV18Result(
    val valid: Boolean,
    val algorithm: SealSignatureAlgorithm,
    val signerName: String,
    val digestHex: String,
    val summary: String
)

enum class RichDocExportFormat(val ext: String, val mime: String, val label: String) {
    EPUB("epub", "application/epub+zip", "EPUB 电子书"),
    HTML("html", "text/html", "HTML5 网页文档"),
    RTF("rtf", "application/rtf", "RTF 富文本文档")
}

enum class XlsxTableMergeMode(val label: String) {
    MULTI_SHEET("多工作表合并 (Sheet1..N)"),
    APPEND_SAME_HEADER("同表头纵向追加合并")
}

data class ProofreadSyncLine(
    val index: Int,
    val text: String,
    val leftNorm: Float,
    val topNorm: Float,
    val rightNorm: Float,
    val bottomNorm: Float
)

data class BookDewarpMeshResult(
    val rgba: ByteArray,
    val width: Int,
    val height: Int,
    val maxVerticalShiftPx: Float,
    val fingersRemovedPixels: Int
)

object DocUltimateV18Engine {

    private val PDF_PADDING = byteArrayOf(
        0x28, 0xBF.toByte(), 0x4E, 0x5E, 0x4E, 0x75, 0x8A.toByte(), 0x41,
        0x64, 0x00, 0x4E, 0x56, 0xFF.toByte(), 0xFA.toByte(), 0x01, 0x08,
        0x2E, 0x2E, 0x00, 0xB6.toByte(), 0xD0.toByte(), 0x68, 0x3E, 0x80.toByte(),
        0x2F, 0x0C, 0xA9.toByte(), 0xFE.toByte(), 0x64, 0x53, 0x69, 0x7A
    )

    // ========================================================================
    // #11 Modern PDF 1.6/1.7/2.0 Password Unlock (Inline /Encrypt, V4/R4, V5/R5, V5/R6)
    // ========================================================================

    fun parseModernEncryptDict(pdfBytes: ByteArray): ModernPdfEncryptDict? {
        val latin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        if (!latin.contains("/Encrypt")) return null

        var dictBody: String? = null
        var isInline = false
        var encObjNum: Int? = null

        // Case A: Inline /Encrypt << ... >> inside trailer or XRef stream dictionary
        val inlineStart = Regex("""/Encrypt\s*<<""").findAll(latin).lastOrNull()
        if (inlineStart != null) {
            val extracted = extractBalancedDict(latin, inlineStart.range.last - 1)
            if (extracted != null) {
                dictBody = extracted
                isInline = true
            }
        }

        // Case B: Indirect reference /Encrypt N 0 R
        if (dictBody == null) {
            val refMatch = Regex("""/Encrypt\s+(\d+)\s+0\s+R""").findAll(latin).lastOrNull()
            val refNum = refMatch?.groupValues?.get(1)?.toIntOrNull()
            if (refNum != null) {
                encObjNum = refNum
                val objStart = Regex("""\b$refNum\s+0\s+obj\s*<<""").findAll(latin).lastOrNull()
                if (objStart != null) {
                    dictBody = extractBalancedDict(latin, objStart.range.last - 1)
                }
            }
        }

        // Case C: Fallback scan for any object containing /Filter /Standard
        if (dictBody == null) {
            val stdMatch = Regex("""(\d+)\s+0\s+obj\s*<<""").findAll(latin).firstOrNull { m ->
                val body = extractBalancedDict(latin, m.range.last - 1)
                body != null && body.contains("/Filter") && body.contains("/Standard")
            }
            if (stdMatch != null) {
                encObjNum = stdMatch.groupValues[1].toIntOrNull()
                dictBody = extractBalancedDict(latin, stdMatch.range.last - 1)
            }
        }

        val body = dictBody ?: return null
        val vVal = Regex("""/V\s+(\d+)""").find(body)?.groupValues?.get(1)?.toIntOrNull() ?: 2
        val rVal = Regex("""/R\s+(\d+)""").find(body)?.groupValues?.get(1)?.toIntOrNull() ?: if (vVal >= 5) 6 else 3
        val lenBits = Regex("""/Length\s+(\d+)""").find(body)?.groupValues?.get(1)?.toIntOrNull() ?: when {
            vVal >= 5 || rVal >= 5 -> 256
            rVal >= 3 -> 128
            else -> 40
        }
        val pVal = Regex("""/P\s+(-?\d+)""").find(body)?.groupValues?.get(1)?.toIntOrNull() ?: -4
        val oEntry = extractPdfDictBytes(body, "/O") ?: return null
        val uEntry = extractPdfDictBytes(body, "/U") ?: return null
        val oeEntry = extractPdfDictBytes(body, "/OE") ?: ByteArray(0)
        val ueEntry = extractPdfDictBytes(body, "/UE") ?: ByteArray(0)
        val permsEntry = extractPdfDictBytes(body, "/Perms") ?: ByteArray(0)
        val encryptMeta = !Regex("""/EncryptMetadata\s+false""").containsMatchIn(body)

        val idBytes = Regex("""/ID\s*\[\s*<([0-9A-Fa-f\s]+)>""").findAll(latin).lastOrNull()
            ?.groupValues?.get(1)?.let { fromHex(it) }
            ?: Regex("""/ID\s*\[\s*\(([^)]*)\)""").findAll(latin).lastOrNull()
                ?.groupValues?.get(1)?.let { unescapePdfLiteral(it) }
            ?: ByteArray(0)

        val cfm = Regex("""/CFM\s*/([A-Za-z0-9]+)""").find(body)?.groupValues?.get(1).orEmpty()
        val cipherKind = when {
            vVal >= 5 && rVal >= 6 -> PdfCipherKind.AES_256_R6
            vVal >= 5 && rVal == 5 -> PdfCipherKind.AES_256_R5
            vVal == 4 && cfm.equals("AESV2", ignoreCase = true) -> PdfCipherKind.AES_128_CBC
            vVal == 4 && cfm.equals("AESV3", ignoreCase = true) -> if (rVal >= 6) PdfCipherKind.AES_256_R6 else PdfCipherKind.AES_256_R5
            vVal == 4 -> PdfCipherKind.RC4_128
            lenBits <= 40 || rVal <= 2 -> PdfCipherKind.RC4_40
            else -> PdfCipherKind.RC4_128
        }

        val keyLenBytes = when (cipherKind) {
            PdfCipherKind.AES_256_R5, PdfCipherKind.AES_256_R6 -> 32
            PdfCipherKind.AES_128_CBC -> 16
            PdfCipherKind.RC4_40 -> (lenBits / 8).coerceIn(5, 16)
            else -> (lenBits / 8).coerceIn(5, 16)
        }

        return ModernPdfEncryptDict(
            version = vVal,
            revision = rVal,
            keyLenBytes = keyLenBytes,
            permissions = pVal,
            oEntry = oEntry,
            uEntry = uEntry,
            oeEntry = oeEntry,
            ueEntry = ueEntry,
            permsEntry = permsEntry,
            fileId = idBytes,
            encryptMetadata = encryptMeta,
            cipherKind = cipherKind,
            isInlineTrailerDict = isInline,
            encryptObjNum = encObjNum
        )
    }

    /**
     * ISO 32000-2 Algorithm 2.B iterative SHA-256 / SHA-384 / SHA-512 + AES-128-CBC hardening hash
     * used for PDF 2.0 (V=5, R=6) password validation & file encryption key unwrap.
     */
    fun computePdf20Algorithm2B(
        passwordUtf8: ByteArray,
        salt8: ByteArray,
        uKey48: ByteArray = ByteArray(0)
    ): ByteArray {
        val pwd = if (passwordUtf8.size > 127) passwordUtf8.copyOf(127) else passwordUtf8
        val initBuf = ByteArrayOutputStream(pwd.size + salt8.size + uKey48.size).apply {
            write(pwd)
            write(salt8)
            if (uKey48.isNotEmpty()) write(uKey48)
        }.toByteArray()

        var k = sha256(initBuf)
        var round = 0
        while (true) {
            val k1Unit = ByteArray(pwd.size + k.size + uKey48.size)
            System.arraycopy(pwd, 0, k1Unit, 0, pwd.size)
            System.arraycopy(k, 0, k1Unit, pwd.size, k.size)
            if (uKey48.isNotEmpty()) {
                System.arraycopy(uKey48, 0, k1Unit, pwd.size + k.size, uKey48.size)
            }
            val k1 = ByteArray(k1Unit.size * 64)
            for (rep in 0 until 64) {
                System.arraycopy(k1Unit, 0, k1, rep * k1Unit.size, k1Unit.size)
            }

            val aesKey = k.copyOfRange(0, 16)
            val aesIv = k.copyOfRange(16, 32)
            val cipher = Cipher.getInstance("AES/CBC/NoPadding").apply {
                init(Cipher.ENCRYPT_MODE, SecretKeySpec(aesKey, "AES"), IvParameterSpec(aesIv))
            }
            val e = cipher.doFinal(k1)

            // Big-endian unsigned first 16 bytes of E modulo 3
            val first16 = BigInteger(1, e.copyOfRange(0, 16))
            val mod3 = first16.mod(BigInteger.valueOf(3)).toInt()
            k = when (mod3) {
                0 -> sha256(e)
                1 -> sha384(e)
                else -> sha512(e)
            }

            round++
            val lastByte = e[e.size - 1].toInt() and 0xFF
            if (round >= 64 && lastByte <= round - 32) {
                break
            }
            if (round >= 512) break
        }
        return k.copyOf(32)
    }

    /**
     * Derives the PDF document's file encryption key for V=1..5, R=2..6 (supports both user & owner password).
     * Returns null if password does not match.
     */
    fun deriveModernFileEncryptionKey(meta: ModernPdfEncryptDict, password: String): ByteArray? {
        return when {
            meta.version >= 5 || meta.revision >= 5 -> deriveV5FileKey(meta, password)
            else -> deriveV1ToV4FileKey(meta, password)
        }
    }

    private fun deriveV1ToV4FileKey(meta: ModernPdfEncryptDict, password: String): ByteArray? {
        val padded = padPdfPassword32(password.toByteArray(StandardCharsets.ISO_8859_1))
        val seed = ByteArrayOutputStream(32 + meta.oEntry.size + 4 + meta.fileId.size + 4).apply {
            write(padded)
            write(meta.oEntry)
            write(le32(meta.permissions))
            write(meta.fileId)
            if (meta.revision >= 4 && !meta.encryptMetadata) {
                write(byteArrayOf(0xFF.toByte(), 0xFF.toByte(), 0xFF.toByte(), 0xFF.toByte()))
            }
        }.toByteArray()
        var hash = md5(seed)
        if (meta.revision >= 3) {
            for (i in 0 until 50) hash = md5(hash.copyOf(meta.keyLenBytes))
        }
        val key = hash.copyOf(meta.keyLenBytes)

        val valid = if (meta.revision >= 3) {
            val uSeed = ByteArray(32 + meta.fileId.size)
            System.arraycopy(PDF_PADDING, 0, uSeed, 0, 32)
            System.arraycopy(meta.fileId, 0, uSeed, 32, meta.fileId.size)
            var check = rc4Transform(key, md5(uSeed))
            for (r in 1..19) {
                val rk = ByteArray(key.size) { idx -> ((key[idx].toInt() and 0xFF) xor r).toByte() }
                check = rc4Transform(rk, check)
            }
            meta.uEntry.size >= 16 && (0 until 16).all { check[it] == meta.uEntry[it] }
        } else {
            val check = rc4Transform(key, PDF_PADDING)
            meta.uEntry.size >= 32 && check.contentEquals(meta.uEntry.copyOf(32))
        }
        return if (valid) key else null
    }

    private fun deriveV5FileKey(meta: ModernPdfEncryptDict, password: String): ByteArray? {
        val rawUtf8 = password.toByteArray(StandardCharsets.UTF_8)
        val pwd = if (rawUtf8.size > 127) rawUtf8.copyOf(127) else rawUtf8
        val zeroIv = ByteArray(16)

        // 1) Try User Password against /U (48 bytes: 32-byte hash + 8-byte validation salt + 8-byte key salt)
        if (meta.uEntry.size >= 48 && meta.ueEntry.size >= 32) {
            val uHashExpected = meta.uEntry.copyOfRange(0, 32)
            val uValSalt = meta.uEntry.copyOfRange(32, 40)
            val uKeySalt = meta.uEntry.copyOfRange(40, 48)
            val uHashCalc = if (meta.revision >= 6) {
                computePdf20Algorithm2B(pwd, uValSalt)
            } else {
                sha256(pwd + uValSalt)
            }
            if (uHashCalc.contentEquals(uHashExpected)) {
                val wrapKey = if (meta.revision >= 6) {
                    computePdf20Algorithm2B(pwd, uKeySalt)
                } else {
                    sha256(pwd + uKeySalt)
                }
                return aesCbcNoPadding(wrapKey, zeroIv, meta.ueEntry.copyOf(32), encrypt = false)
            }
        }

        // 2) Try Owner Password against /O (48 bytes) + /U (48 bytes)
        if (meta.oEntry.size >= 48 && meta.oeEntry.size >= 32 && meta.uEntry.size >= 48) {
            val u48 = meta.uEntry.copyOf(48)
            val oHashExpected = meta.oEntry.copyOfRange(0, 32)
            val oValSalt = meta.oEntry.copyOfRange(32, 40)
            val oKeySalt = meta.oEntry.copyOfRange(40, 48)
            val oHashCalc = if (meta.revision >= 6) {
                computePdf20Algorithm2B(pwd, oValSalt, u48)
            } else {
                sha256(pwd + oValSalt + u48)
            }
            if (oHashCalc.contentEquals(oHashExpected)) {
                val wrapKey = if (meta.revision >= 6) {
                    computePdf20Algorithm2B(pwd, oKeySalt, u48)
                } else {
                    sha256(pwd + oKeySalt + u48)
                }
                return aesCbcNoPadding(wrapKey, zeroIv, meta.oeEntry.copyOf(32), encrypt = false)
            }
        }
        return null
    }

    fun verifyModernPdfPassword(pdfBytes: ByteArray, password: String): Boolean {
        val meta = parseModernEncryptDict(pdfBytes) ?: return false
        return deriveModernFileEncryptionKey(meta, password) != null
    }

    fun decryptPdfObjectPayload(
        meta: ModernPdfEncryptDict,
        fileKey: ByteArray,
        objNum: Int,
        genNum: Int,
        encrypted: ByteArray
    ): ByteArray {
        return when (meta.cipherKind) {
            PdfCipherKind.NONE -> encrypted
            PdfCipherKind.RC4_40, PdfCipherKind.RC4_128 -> {
                val objKey = computeLegacyObjectKey(fileKey, objNum, genNum, isAes = false)
                rc4Transform(objKey, encrypted)
            }
            PdfCipherKind.AES_128_CBC -> {
                if (encrypted.size < 32) return encrypted
                val objKey = computeLegacyObjectKey(fileKey, objNum, genNum, isAes = true)
                val iv = encrypted.copyOfRange(0, 16)
                val body = encrypted.copyOfRange(16, encrypted.size)
                aesCbcPkcs7(objKey, iv, body, encrypt = false)
            }
            PdfCipherKind.AES_256_R5, PdfCipherKind.AES_256_R6 -> {
                if (encrypted.size < 32) return encrypted
                val iv = encrypted.copyOfRange(0, 16)
                val body = encrypted.copyOfRange(16, encrypted.size)
                aesCbcPkcs7(fileKey, iv, body, encrypt = false)
            }
        }
    }

    fun encryptPdfObjectPayload(
        meta: ModernPdfEncryptDict,
        fileKey: ByteArray,
        objNum: Int,
        genNum: Int,
        plain: ByteArray
    ): ByteArray {
        return when (meta.cipherKind) {
            PdfCipherKind.NONE -> plain
            PdfCipherKind.RC4_40, PdfCipherKind.RC4_128 -> {
                val objKey = computeLegacyObjectKey(fileKey, objNum, genNum, isAes = false)
                rc4Transform(objKey, plain)
            }
            PdfCipherKind.AES_128_CBC -> {
                val objKey = computeLegacyObjectKey(fileKey, objNum, genNum, isAes = true)
                val iv = deterministicIv(fileKey, objNum, genNum)
                iv + aesCbcPkcs7(objKey, iv, plain, encrypt = true)
            }
            PdfCipherKind.AES_256_R5, PdfCipherKind.AES_256_R6 -> {
                val iv = deterministicIv(fileKey, objNum, genNum)
                iv + aesCbcPkcs7(fileKey, iv, plain, encrypt = true)
            }
        }
    }

    /**
     * Unlocks PDF 1.4 / 1.6 (V=4 AES-128) / 1.7 Ext3 (V=5 R=5) / 2.0 (V=5 R=6) documents
     * including inline `/Encrypt << ... >>` dictionaries and rebuilds a clean unencrypted PDF.
     */
    fun decryptModernPdfStreams(pdfBytes: ByteArray, password: String): Result<ByteArray> = runCatching {
        val latin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        if (!latin.contains("/Encrypt")) return@runCatching pdfBytes
        val meta = parseModernEncryptDict(pdfBytes)
            ?: error("未能解析该 PDF 的加密字典结构")
        val fileKey = deriveModernFileEncryptionKey(meta, password)
            ?: error("PDF 打开密码不正确，请核对后重试")

        val objRegex = Regex("""(\d+)\s+(\d+)\s+obj\s*<<((?:(?!\bendobj\b)[\s\S])*?)>>\s*stream\r?\n""")
        val recoveredPages = mutableListOf<PdfPageInput>()
        val recoveredTextLines = mutableListOf<String>()

        for (match in objRegex.findAll(latin)) {
            val objNum = match.groupValues[1].toIntOrNull() ?: continue
            val genNum = match.groupValues[2].toIntOrNull() ?: 0
            val dict = match.groupValues[3]
            if (dict.contains("/Type /XRef") || dict.contains("/Type/XRef")) continue
            val len = Regex("""/Length\s+(\d+)""").find(dict)?.groupValues?.get(1)?.toIntOrNull() ?: continue
            val streamStart = match.range.last + 1
            if (streamStart < 0 || streamStart + len > pdfBytes.size) continue
            val encSlice = pdfBytes.copyOfRange(streamStart, streamStart + len)
            val plain = runCatching { decryptPdfObjectPayload(meta, fileKey, objNum, genNum, encSlice) }.getOrNull() ?: continue

            if (dict.contains("/DCTDecode")) {
                val w = Regex("""/Width\s+(\d+)""").find(dict)?.groupValues?.get(1)?.toIntOrNull() ?: continue
                val h = Regex("""/Height\s+(\d+)""").find(dict)?.groupValues?.get(1)?.toIntOrNull() ?: continue
                if (plain.size >= 4 && (plain[0].toInt() and 0xFF) == 0xFF && (plain[1].toInt() and 0xFF) == 0xD8) {
                    recoveredPages.add(PdfPageInput(w, h, plain))
                }
            } else if (!dict.contains("/Subtype /Image")) {
                val decoded = if (dict.contains("/FlateDecode")) runCatching { zlibInflate(plain) }.getOrDefault(plain) else plain
                val s = String(decoded, StandardCharsets.ISO_8859_1)
                for (tm in Regex("""\(([^)]{1,240})\)\s*Tj""").findAll(s)) {
                    recoveredTextLines.add(tm.groupValues[1])
                }
            }
        }

        if (recoveredPages.isNotEmpty()) {
            return@runCatching Pdf14Exporter.buildPdfFromJpegs(recoveredPages, PdfPageSizeMode.FIT_IMAGE, 0.0).getOrThrow()
        }
        if (recoveredTextLines.isNotEmpty()) {
            return@runCatching buildSimpleVectorTextPdf("已解锁 PDF 文档", recoveredTextLines)
        }
        // Fallback: decrypt all non-XRef object streams in-place and strip /Encrypt reference
        buildDecryptedPdfInPlace(pdfBytes, meta, fileKey)
    }

    private fun buildDecryptedPdfInPlace(pdfBytes: ByteArray, meta: ModernPdfEncryptDict, fileKey: ByteArray): ByteArray {
        val latin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        val sb = StringBuilder(latin.length)
        var cursor = 0
        val objRegex = Regex("""(\d+)\s+(\d+)\s+obj\s*<<((?:(?!\bendobj\b)[\s\S])*?)>>\s*stream\r?\n""")
        for (m in objRegex.findAll(latin)) {
            val objNum = m.groupValues[1].toIntOrNull() ?: continue
            val genNum = m.groupValues[2].toIntOrNull() ?: 0
            val dict = m.groupValues[3]
            val len = Regex("""/Length\s+(\d+)""").find(dict)?.groupValues?.get(1)?.toIntOrNull() ?: continue
            val streamStart = m.range.last + 1
            if (streamStart + len > pdfBytes.size) continue
            val enc = pdfBytes.copyOfRange(streamStart, streamStart + len)
            val plain = runCatching { decryptPdfObjectPayload(meta, fileKey, objNum, genNum, enc) }.getOrDefault(enc)
            val updatedDict = dict.replaceFirst(Regex("""/Length\s+\d+"""), "/Length ${plain.size}")
            sb.append(latin, cursor, m.range.first)
            sb.append("$objNum $genNum obj\n<<$updatedDict>>\nstream\n")
            sb.append(String(plain, StandardCharsets.ISO_8859_1))
            cursor = streamStart + len
        }
        sb.append(latin, cursor, latin.length)
        val cleaned = sb.toString()
            .replace(Regex("""/Encrypt\s+\d+\s+0\s+R"""), "")
            .replace(Regex("""/Encrypt\s*<<(?:(?!>>\s*/|>>\s*startxref)[\s\S])*?>>"""), "")
        return cleaned.toByteArray(StandardCharsets.ISO_8859_1)
    }

    /**
     * Builds a real PDF 1.6 (V=4, R=4, AES-128-CBC /AESV2) or PDF 2.0 (V=5, R=6, AES-256-CBC Algorithm 2.B)
     * encrypted PDF (with optional inline `/Encrypt << ... >>` trailer) for testing & secure export.
     */
    fun buildModernEncryptedPdfFromJpegs(
        pages: List<PdfPageInput>,
        userPassword: String,
        usePdf20Aes256R6: Boolean = true,
        inlineEncryptDict: Boolean = false
    ): Result<ByteArray> = runCatching {
        require(pages.isNotEmpty()) { "至少需要 1 页图像" }
        val fileId = md5("PinShotModernV18:${pages.size}:${pages[0].widthPx}".toByteArray(StandardCharsets.US_ASCII))
        val permissions = -4
        val fileKey: ByteArray
        val encryptDictText: String
        val meta: ModernPdfEncryptDict

        if (usePdf20Aes256R6) {
            fileKey = sha256("PinShotKey256:${userPassword}:${toHexUpper(fileId)}".toByteArray(StandardCharsets.UTF_8))
            val pwdUtf8 = userPassword.toByteArray(StandardCharsets.UTF_8)
            val uValSalt = byteArrayOf(0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88.toByte())
            val uKeySalt = byteArrayOf(0x21, 0x32, 0x43, 0x54, 0x65, 0x76, 0x87.toByte(), 0x98.toByte())
            val uHash = computePdf20Algorithm2B(pwdUtf8, uValSalt)
            val uEntry = uHash + uValSalt + uKeySalt
            val uWrapKey = computePdf20Algorithm2B(pwdUtf8, uKeySalt)
            val ueEntry = aesCbcNoPadding(uWrapKey, ByteArray(16), fileKey, encrypt = true)

            val oValSalt = byteArrayOf(0x31, 0x42, 0x53, 0x64, 0x75, 0x86.toByte(), 0x97.toByte(), 0xA8.toByte())
            val oKeySalt = byteArrayOf(0x41, 0x52, 0x63, 0x74, 0x85.toByte(), 0x96.toByte(), 0xA7.toByte(), 0xB8.toByte())
            val oHash = computePdf20Algorithm2B(pwdUtf8, oValSalt, uEntry)
            val oEntry = oHash + oValSalt + oKeySalt
            val oWrapKey = computePdf20Algorithm2B(pwdUtf8, oKeySalt, uEntry)
            val oeEntry = aesCbcNoPadding(oWrapKey, ByteArray(16), fileKey, encrypt = true)

            encryptDictText = "<< /Filter /Standard /V 5 /R 6 /Length 256 /P $permissions " +
                "/CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF " +
                "/O <${toHexUpper(oEntry)}> /U <${toHexUpper(uEntry)}> " +
                "/OE <${toHexUpper(oeEntry)}> /UE <${toHexUpper(ueEntry)}> >>"
            meta = ModernPdfEncryptDict(5, 6, 32, permissions, oEntry, uEntry, oeEntry, ueEntry, ByteArray(0), fileId, true, PdfCipherKind.AES_256_R6, inlineEncryptDict)
        } else {
            val padded = padPdfPassword32(userPassword.toByteArray(StandardCharsets.ISO_8859_1))
            var oHash = md5(padded)
            for (r in 0 until 50) oHash = md5(oHash)
            var oVal = rc4Transform(oHash, padded)
            for (round in 1..19) {
                val rk = ByteArray(16) { k -> ((oHash[k].toInt() and 0xFF) xor round).toByte() }
                oVal = rc4Transform(rk, oVal)
            }
            val seed = ByteArrayOutputStream().apply {
                write(padded); write(oVal); write(le32(permissions)); write(fileId)
            }.toByteArray()
            var fk = md5(seed)
            for (r in 0 until 50) fk = md5(fk.copyOf(16))
            fileKey = fk.copyOf(16)

            val uSeed = PDF_PADDING + fileId
            var uEnc = rc4Transform(fileKey, md5(uSeed))
            for (round in 1..19) {
                val rk = ByteArray(16) { k -> ((fileKey[k].toInt() and 0xFF) xor round).toByte() }
                uEnc = rc4Transform(rk, uEnc)
            }
            val uVal = uEnc.copyOf(16) + PDF_PADDING.copyOf(16)
            encryptDictText = "<< /Filter /Standard /V 4 /R 4 /Length 128 /P $permissions " +
                "/CF << /StdCF << /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF " +
                "/O <${toHexUpper(oVal)}> /U <${toHexUpper(uVal)}> >>"
            meta = ModernPdfEncryptDict(4, 4, 16, permissions, oVal, uVal, fileId = fileId, cipherKind = PdfCipherKind.AES_128_CBC, isInlineTrailerDict = inlineEncryptDict)
        }

        val baseObjects = 2 + pages.size * 3
        val encryptId = if (inlineEncryptDict) -1 else baseObjects + 1
        val totalObjects = if (inlineEncryptDict) baseObjects else encryptId
        val offsets = IntArray(totalObjects + 1)
        val out = ByteArrayOutputStream(4096)
        fun w(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))

        w(if (usePdf20Aes256R6) "%PDF-2.0\n" else "%PDF-1.6\n")
        offsets[1] = out.size()
        w("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")
        offsets[2] = out.size()
        val kids = pages.indices.joinToString(" ") { "${3 + it * 3} 0 R" }
        w("2 0 obj\n<< /Type /Pages /Kids [$kids] /Count ${pages.size} >>\nendobj\n")

        pages.forEachIndexed { idx, p ->
            val pageId = 3 + idx * 3
            val imgId = pageId + 1
            val contentId = pageId + 2
            val g = Pdf14Exporter.computePageGeometry(p.widthPx, p.heightPx, PdfPageSizeMode.FIT_IMAGE, 0.0)
            offsets[pageId] = out.size()
            w(String.format(Locale.US, "%d 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.2f %.2f] /Resources << /XObject << /Im0 %d 0 R >> >> /Contents %d 0 R >>\nendobj\n", pageId, g.pageWidthPt, g.pageHeightPt, imgId, contentId))

            val encImg = encryptPdfObjectPayload(meta, fileKey, imgId, 0, p.jpegBytes)
            offsets[imgId] = out.size()
            w("$imgId 0 obj\n<< /Type /XObject /Subtype /Image /Width ${p.widthPx} /Height ${p.heightPx} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${encImg.size} >>\nstream\n")
            out.write(encImg)
            w("\nendstream\nendobj\n")

            val rawContent = String.format(Locale.US, "q %.2f 0 0 %.2f %.2f %.2f cm /Im0 Do Q", g.drawWidthPt, g.drawHeightPt, g.drawXPt, g.drawYPt).toByteArray(StandardCharsets.ISO_8859_1)
            val encContent = encryptPdfObjectPayload(meta, fileKey, contentId, 0, rawContent)
            offsets[contentId] = out.size()
            w("$contentId 0 obj\n<< /Length ${encContent.size} >>\nstream\n")
            out.write(encContent)
            w("\nendstream\nendobj\n")
        }

        if (!inlineEncryptDict) {
            offsets[encryptId] = out.size()
            w("$encryptId 0 obj\n$encryptDictText\nendobj\n")
        }

        val xrefOff = out.size()
        w("xref\n0 ${totalObjects + 1}\n0000000000 65535 f \n")
        for (i in 1..totalObjects) w(String.format(Locale.US, "%010d 00000 n \n", offsets[i]))
        val idHex = toHexUpper(fileId)
        val encTrailer = if (inlineEncryptDict) "/Encrypt $encryptDictText" else "/Encrypt $encryptId 0 R"
        w("trailer\n<< /Size ${totalObjects + 1} /Root 1 0 R $encTrailer /ID [<$idHex> <$idHex>] >>\nstartxref\n$xrefOff\n%%EOF\n")
        out.toByteArray()
    }

    // ========================================================================
    // #12 Lossless Incremental AcroForm Update for XRef-Stream & Encrypted PDFs
    // ========================================================================

    fun parseLastXrefStream(pdfBytes: ByteArray): ParsedXrefStreamInfo? {
        val latin = String(pdfBytes, StandardCharsets.ISO_8859_1)
        val startXref = Regex("""startxref\s+(\d+)""").findAll(latin).lastOrNull()?.groupValues?.get(1)?.toIntOrNull() ?: return null
        if (startXref !in 0 until pdfBytes.size) return null
        val tail = latin.substring(startXref)
        val objMatch = Regex("""^\s*(\d+)\s+0\s+obj\s*<<""").find(tail) ?: return null
        val objNum = objMatch.groupValues[1].toIntOrNull() ?: return null
        val dictBody = extractBalancedDict(tail, objMatch.range.last - 1) ?: return null
        if (!Regex("""/Type\s*/XRef\b""").containsMatchIn(dictBody)) return null

        val root = Regex("""/Root\s+(\d+)\s+0\s+R""").find(dictBody)?.groupValues?.get(1)?.toIntOrNull() ?: 1
        val size = Regex("""/Size\s+(\d+)""").find(dictBody)?.groupValues?.get(1)?.toIntOrNull() ?: (objNum + 1)
        val prev = Regex("""/Prev\s+(\d+)""").find(dictBody)?.groupValues?.get(1)?.toIntOrNull() ?: 0
        val encRef = Regex("""/Encrypt\s+(\d+)\s+0\s+R""").find(dictBody)?.groupValues?.get(1)?.toIntOrNull()
        val idHex = Regex("""/ID\s*\[\s*<([0-9A-Fa-f\s]+)>""").find(dictBody)?.groupValues?.get(1).orEmpty()

        val wMatch = Regex("""/W\s*\[\s*(\d+)\s+(\d+)\s+(\d+)\s*]""").find(dictBody)
        val w1 = wMatch?.groupValues?.get(1)?.toIntOrNull() ?: 1
        val w2 = wMatch?.groupValues?.get(2)?.toIntOrNull() ?: 4
        val w3 = wMatch?.groupValues?.get(3)?.toIntOrNull() ?: 1
        val rowStride = w1 + w2 + w3

        val indexPairs = mutableListOf<Pair<Int, Int>>()
        val idxMatch = Regex("""/Index\s*\[([\d\s]+)]""").find(dictBody)
        if (idxMatch != null) {
            val nums = Regex("""\d+""").findAll(idxMatch.groupValues[1]).mapNotNull { it.value.toIntOrNull() }.toList()
            var k = 0
            while (k + 1 < nums.size) {
                indexPairs.add(nums[k] to nums[k + 1])
                k += 2
            }
        } else {
            indexPairs.add(0 to size)
        }

        val offsets = LinkedHashMap<Int, Int>()
        val len = Regex("""/Length\s+(\d+)""").find(dictBody)?.groupValues?.get(1)?.toIntOrNull() ?: 0
        val streamMarker = Regex("""stream\r?\n""").find(tail, objMatch.range.last)
        if (streamMarker != null && len > 0) {
            val absStart = startXref + streamMarker.range.last + 1
            if (absStart + len <= pdfBytes.size) {
                var raw = pdfBytes.copyOfRange(absStart, absStart + len)
                if (dictBody.contains("/FlateDecode")) {
                    raw = runCatching { zlibInflate(raw) }.getOrDefault(raw)
                }
                val predictor = Regex("""/Predictor\s+(\d+)""").find(dictBody)?.groupValues?.get(1)?.toIntOrNull() ?: 1
                val columns = Regex("""/Columns\s+(\d+)""").find(dictBody)?.groupValues?.get(1)?.toIntOrNull() ?: rowStride
                if (predictor >= 10 && columns > 0) {
                    raw = undoPngPredictors(raw, columns)
                }
                var pos = 0
                for ((firstObj, count) in indexPairs) {
                    for (j in 0 until count) {
                        if (pos + rowStride > raw.size) break
                        val type = if (w1 == 0) 1 else readBigEndianUint(raw, pos, w1)
                        val field2 = readBigEndianUint(raw, pos + w1, w2)
                        pos += rowStride
                        if (type == 1) offsets[firstObj + j] = field2
                    }
                }
            }
        }

        return ParsedXrefStreamInfo(
            xrefObjNum = objNum,
            xrefStartOffset = startXref,
            rootObjNum = root,
            size = size,
            prevOffset = prev,
            encryptObjNum = encRef,
            idHexFirst = idHex,
            objectOffsets = offsets
        )
    }

    /**
     * Lossless incremental AcroForm update supporting:
     * - Classic PDF 1.4 xref tables,
     * - PDF 1.5+ compressed `/Type /XRef` streams (Flate + PNG Up predictor), and
     * - Password-unlocked encrypted PDFs (V1..V5, encrypting only appended widget strings & appearance streams!).
     */
    fun appendLosslessAcroFormUpdateV18(
        originalPdf: ByteArray,
        fields: List<IncrementalAcroFieldSpec>,
        password: String? = null
    ): Result<ByteArray> = runCatching {
        require(originalPdf.size > 32) { "PDF 文件内容过短" }
        val ascii = String(originalPdf, StandardCharsets.ISO_8859_1)
        require(ascii.startsWith("%PDF-")) { "无效的 PDF 文件头" }
        require(fields.isNotEmpty()) { "至少提供一个表单字段" }

        val xrefStream = parseLastXrefStream(originalPdf)
        val encryptMeta = parseModernEncryptDict(originalPdf)
        val fileKey = if (encryptMeta != null) {
            deriveModernFileEncryptionKey(encryptMeta, password.orEmpty())
                ?: error("该 PDF 已加密，请提供正确的打开密码以进行无损增量表单填写")
        } else null

        // If classic unencrypted PDF without XRef stream, delegate to v1.17 writer
        if (xrefStream == null && encryptMeta == null) {
            return@runCatching DocUltimateV17Engine.appendLosslessAcroFormUpdate(originalPdf, fields).getOrThrow()
        }

        val prevXref = xrefStream?.xrefStartOffset
            ?: Regex("""startxref\s+(\d+)""").findAll(ascii).lastOrNull()?.groupValues?.get(1)?.toIntOrNull()
            ?: 0
        val rootObjNum = xrefStream?.rootObjNum
            ?: Regex("""/Root\s+(\d+)\s+0\s+R""").findAll(ascii).lastOrNull()?.groupValues?.get(1)?.toIntOrNull()
            ?: 1
        val maxObjFound = Regex("""(\d+)\s+0\s+obj\b""").findAll(ascii)
            .mapNotNull { it.groupValues[1].toIntOrNull() }.maxOrNull() ?: 1
        var nextObj = max(xrefStream?.size ?: (maxObjFound + 1), maxObjFound + 1)

        val pageObjs = Regex("""(\d+)\s+0\s+obj\s*<<(.*?)>>""", setOf(RegexOption.DOT_MATCHES_ALL))
            .findAll(ascii)
            .filter { Regex("""/Type\s*/Page\b""").containsMatchIn(it.groupValues[2]) }
            .mapNotNull { it.groupValues[1].toIntOrNull() }
            .distinct()
            .toList()
        val fallbackPageObj = pageObjs.firstOrNull() ?: 3

        val out = ByteArrayOutputStream(originalPdf.size + fields.size * 640 + 2048)
        out.write(originalPdf)
        if (originalPdf.last() != '\n'.code.toByte()) out.write('\n'.code)
        fun w(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))

        val newOffsets = LinkedHashMap<Int, Int>()
        val widgetObjs = mutableListOf<Int>()
        val pageWidgets = LinkedHashMap<Int, MutableList<Int>>()

        fun formatPdfStringToken(objNum: Int, plain: String): String {
            return if (encryptMeta != null && fileKey != null) {
                val enc = encryptPdfObjectPayload(encryptMeta, fileKey, objNum, 0, plain.toByteArray(StandardCharsets.ISO_8859_1))
                "<${toHexUpper(enc)}>"
            } else {
                "(${escapePdfLiteral(plain)})"
            }
        }

        for (field in fields) {
            val apObj = nextObj++
            val widgetObj = nextObj++
            widgetObjs.add(widgetObj)
            val pObj = pageObjs.getOrElse(field.pageIndex) { fallbackPageObj }
            pageWidgets.getOrPut(pObj) { mutableListOf() }.add(widgetObj)

            val apRaw = if (field.isCheckbox) {
                if (field.checked) "q 0.1 0.38 0.92 RG 1.8 w 3 8 m 7 4 l 14 13 l S Q"
                else "q 0.5 0.5 0.5 RG 1 w 1 1 ${fmtPt(field.widthPt - 2)} ${fmtPt(field.heightPt - 2)} re S Q"
            } else {
                "q 0.96 0.98 1 rg 0 0 ${fmtPt(field.widthPt)} ${fmtPt(field.heightPt)} re f " +
                    "0.2 0.35 0.6 RG 0.75 w 0.5 0.5 ${fmtPt(field.widthPt - 1f)} ${fmtPt(field.heightPt - 1f)} re S " +
                    "BT /Helv ${fmtPt(field.fontSizePt)} Tf 0.08 0.12 0.2 rg 4 ${fmtPt(max(4f, (field.heightPt - field.fontSizePt) * 0.5f))} Td (${escapePdfLiteral(field.value)}) Tj ET Q"
            }.toByteArray(StandardCharsets.ISO_8859_1)
            val apFinal = if (encryptMeta != null && fileKey != null) {
                encryptPdfObjectPayload(encryptMeta, fileKey, apObj, 0, apRaw)
            } else apRaw

            newOffsets[apObj] = out.size()
            w("$apObj 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 ${fmtPt(field.widthPt)} ${fmtPt(field.heightPt)}] " +
                "/Resources << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Length ${apFinal.size} >>\nstream\n")
            out.write(apFinal)
            w("\nendstream\nendobj\n")

            val rectStr = "[${fmtPt(field.xPt)} ${fmtPt(field.yPt)} ${fmtPt(field.xPt + field.widthPt)} ${fmtPt(field.yPt + field.heightPt)}]"
            val ft = if (field.isCheckbox) "/Btn" else "/Tx"
            val tTok = formatPdfStringToken(widgetObj, field.fieldName)
            val vTok = if (field.isCheckbox) (if (field.checked) "/Yes" else "/Off") else formatPdfStringToken(widgetObj, field.value)
            val asPart = if (field.isCheckbox) (if (field.checked) " /AS /Yes" else " /AS /Off") else ""
            val daTok = formatPdfStringToken(widgetObj, "/Helv ${fmtPt(field.fontSizePt)} Tf 0 g")

            newOffsets[widgetObj] = out.size()
            w("$widgetObj 0 obj\n<< /Type /Annot /Subtype /Widget /FT $ft /T $tTok /V $vTok$asPart /Rect $rectStr /F 4 /P $pObj 0 R /DA $daTok /AP << /N $apObj 0 R >> >>\nendobj\n")
        }

        for ((pObj, wList) in pageWidgets) {
            val origPageDict = Regex("""\b$pObj\s+0\s+obj\s*<<(.*?)>>""", setOf(RegexOption.DOT_MATCHES_ALL))
                .findAll(ascii).lastOrNull()?.groupValues?.get(1)?.trim()
            val annotRefs = wList.joinToString(" ") { "$it 0 R" }
            val updated = if (origPageDict != null) {
                if (origPageDict.contains("/Annots")) {
                    origPageDict.replaceFirst(Regex("""/Annots\s*\[([^\]]*)\]"""), "/Annots [$1 $annotRefs]")
                } else "$origPageDict /Annots [$annotRefs]"
            } else "/Type /Page /MediaBox [0 0 595 842] /Annots [$annotRefs]"
            newOffsets[pObj] = out.size()
            w("$pObj 0 obj\n<< $updated >>\nendobj\n")
        }

        val acroFormObj = nextObj++
        val allRefs = widgetObjs.joinToString(" ") { "$it 0 R" }
        val acroDaTok = formatPdfStringToken(acroFormObj, "/Helv 11 Tf 0 g")
        newOffsets[acroFormObj] = out.size()
        w("$acroFormObj 0 obj\n<< /Fields [$allRefs] /NeedAppearances false /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /DA $acroDaTok >>\nendobj\n")

        val origRootDict = Regex("""\b$rootObjNum\s+0\s+obj\s*<<(.*?)>>""", setOf(RegexOption.DOT_MATCHES_ALL))
            .findAll(ascii).lastOrNull()?.groupValues?.get(1)?.trim() ?: "/Type /Catalog /Pages 2 0 R"
        val updatedRoot = if (origRootDict.contains("/AcroForm")) {
            origRootDict.replaceFirst(Regex("""/AcroForm\s+\d+\s+0\s+R"""), "/AcroForm $acroFormObj 0 R")
        } else "$origRootDict /AcroForm $acroFormObj 0 R"
        newOffsets[rootObjNum] = out.size()
        w("$rootObjNum 0 obj\n<< $updatedRoot >>\nendobj\n")

        val encTrailerPart = when {
            encryptMeta?.encryptObjNum != null -> " /Encrypt ${encryptMeta.encryptObjNum} 0 R"
            xrefStream?.encryptObjNum != null -> " /Encrypt ${xrefStream.encryptObjNum} 0 R"
            else -> ""
        }
        val idHex = xrefStream?.idHexFirst?.ifBlank { null }
            ?: encryptMeta?.fileId?.takeIf { it.isNotEmpty() }?.let { toHexUpper(it) }
        val idPart = if (idHex != null) " /ID [<$idHex> <$idHex>]" else ""

        if (xrefStream != null) {
            // Append PDF 1.5+ incremental /Type /XRef Flate-compressed stream with PNG Up predictor (Predictor 12)
            val newXrefObj = nextObj++
            val newXrefOffset = out.size()
            newOffsets[newXrefObj] = newXrefOffset

            val sortedObjs = newOffsets.keys.sorted()
            val indexBuilder = StringBuilder()
            val rawRows = ByteArrayOutputStream()
            for (objId in sortedObjs) {
                val off = newOffsets[objId] ?: continue
                indexBuilder.append("$objId 1 ")
                rawRows.write(1) // type 1 = in-use
                rawRows.write((off ushr 24) and 0xFF)
                rawRows.write((off ushr 16) and 0xFF)
                rawRows.write((off ushr 8) and 0xFF)
                rawRows.write(off and 0xFF)
                rawRows.write(0) // gen 0
            }
            val predicted = applyPngUpPredictor(rawRows.toByteArray(), 6)
            val deflated = zlibDeflate(predicted)
            val prevPart = if (prevXref > 0) " /Prev $prevXref" else ""
            w("$newXrefObj 0 obj\n<< /Type /XRef /Size $nextObj /Root $rootObjNum 0 R$prevPart$encTrailerPart$idPart " +
                "/W [1 4 1] /Index [${indexBuilder.toString().trim()}] /Filter /FlateDecode " +
                "/DecodeParms << /Predictor 12 /Columns 6 >> /Length ${deflated.size} >>\nstream\n")
            out.write(deflated)
            w("\nendstream\nendobj\nstartxref\n$newXrefOffset\n%%EOF\n")
        } else {
            val xrefStart = out.size()
            w("xref\n")
            for (objId in newOffsets.keys.sorted()) {
                val off = newOffsets[objId] ?: continue
                w("$objId 1\n")
                w(String.format(Locale.US, "%010d 00000 n \n", off))
            }
            val prevPart = if (prevXref > 0) " /Prev $prevXref" else ""
            w("trailer\n<< /Size $nextObj /Root $rootObjNum 0 R$prevPart$encTrailerPart$idPart >>\nstartxref\n$xrefStart\n%%EOF\n")
        }

        out.toByteArray()
    }

    /**
     * Builds a synthetic PDF 1.5 with compressed `/Type /XRef` stream (FlateDecode + PNG Up Predictor 12)
     * for pure-JVM testing of incremental XRef-stream AcroForm updates.
     */
    fun buildSyntheticXrefStreamPdf(sampleText: String = "Vector PDF 1.5 XRef Stream"): ByteArray {
        val out = ByteArrayOutputStream()
        fun w(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))
        w("%PDF-1.5\n")
        val off1 = out.size()
        w("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")
        val off2 = out.size()
        w("2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n")
        val off3 = out.size()
        w("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>\nendobj\n")
        val content = "BT /F1 12 Tf 72 720 Td (${escapePdfLiteral(sampleText)}) Tj ET"
        val off4 = out.size()
        w("4 0 obj\n<< /Length ${content.length} >>\nstream\n$content\nendstream\nendobj\n")
        val off5 = out.size()
        val rows = ByteArrayOutputStream()
        fun putRow(type: Int, off: Int) {
            rows.write(type)
            rows.write((off ushr 24) and 0xFF)
            rows.write((off ushr 16) and 0xFF)
            rows.write((off ushr 8) and 0xFF)
            rows.write(off and 0xFF)
            rows.write(0)
        }
        putRow(0, 0); putRow(1, off1); putRow(1, off2); putRow(1, off3); putRow(1, off4); putRow(1, off5)
        val compressed = zlibDeflate(applyPngUpPredictor(rows.toByteArray(), 6))
        w("5 0 obj\n<< /Type /XRef /Size 6 /Root 1 0 R /W [1 4 1] /Index [0 6] /Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 6 >> /Length ${compressed.size} >>\nstream\n")
        out.write(compressed)
        w("\nendstream\nendobj\nstartxref\n$off5\n%%EOF\n")
        return out.toByteArray()
    }

    // ========================================================================
    // #13 OLE2/CFB Legacy Office (.doc/.wps/.xls/.et/.ppt/.dps) + .rtf/.epub/.html <-> PDF
    // ========================================================================

    private val OLE2_MAGIC = byteArrayOf(0xD0.toByte(), 0xCF.toByte(), 0x11, 0xE0.toByte(), 0xA1.toByte(), 0xB1.toByte(), 0x1A, 0xE1.toByte())

    fun isOle2CompoundFile(bytes: ByteArray): Boolean =
        bytes.size >= 512 && OLE2_MAGIC.indices.all { bytes[it] == OLE2_MAGIC[it] }

    /**
     * Pure-Kotlin OLE2 Compound File Binary (CFB) container reader supporting FAT, MiniFAT & directory streams.
     */
    fun readOle2Streams(bytes: ByteArray): Result<Map<String, ByteArray>> = runCatching {
        require(isOle2CompoundFile(bytes)) { "不是有效的 OLE2 复合文档文件" }
        val bb = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        val sectorShift = bb.getShort(30).toInt() and 0xFFFF
        val miniSectorShift = bb.getShort(32).toInt() and 0xFFFF
        val sectorSize = 1 shl sectorShift.coerceIn(9, 12)
        val miniSectorSize = 1 shl miniSectorShift.coerceIn(6, 9)
        val dirFirstSector = bb.getInt(48)
        val miniCutoff = bb.getInt(56).coerceAtLeast(4096)
        val miniFatFirstSector = bb.getInt(60)
        val difatFirstSector = bb.getInt(68)
        val difatCount = bb.getInt(72).coerceIn(0, 1024)

        val endOfChain = -2 // 0xFFFFFFFE
        val freeSect = -1   // 0xFFFFFFFF

        fun sectorOffset(secId: Int): Int = 512 + secId * sectorSize

        // 1. Collect FAT sector IDs from header DIFAT (109 entries) + extra DIFAT chain
        val fatSectorIds = mutableListOf<Int>()
        for (i in 0 until 109) {
            val sid = bb.getInt(76 + i * 4)
            if (sid >= 0) fatSectorIds.add(sid)
        }
        var difatSec = difatFirstSector
        var difatGuard = 0
        while (difatSec >= 0 && difatSec != endOfChain && difatGuard++ < difatCount) {
            val off = sectorOffset(difatSec)
            if (off < 0 || off + sectorSize > bytes.size) break
            val entriesPerSec = sectorSize / 4 - 1
            for (i in 0 until entriesPerSec) {
                val sid = bb.getInt(off + i * 4)
                if (sid >= 0) fatSectorIds.add(sid)
            }
            difatSec = bb.getInt(off + entriesPerSec * 4)
        }

        // 2. Build FAT array
        val fatList = ArrayList<Int>(fatSectorIds.size * (sectorSize / 4))
        for (sid in fatSectorIds) {
            val off = sectorOffset(sid)
            if (off < 0 || off + sectorSize > bytes.size) continue
            for (i in 0 until sectorSize / 4) {
                fatList.add(bb.getInt(off + i * 4))
            }
        }

        fun readChain(startSec: Int, expectedLen: Int = -1): ByteArray {
            val out = ByteArrayOutputStream()
            var sec = startSec
            val visited = HashSet<Int>()
            while (sec >= 0 && sec != endOfChain && sec != freeSect && visited.add(sec)) {
                val off = sectorOffset(sec)
                if (off < 0 || off >= bytes.size) break
                val take = min(sectorSize, bytes.size - off)
                out.write(bytes, off, take)
                if (expectedLen >= 0 && out.size() >= expectedLen) break
                sec = fatList.getOrElse(sec) { endOfChain }
            }
            val arr = out.toByteArray()
            return if (expectedLen in 0 until arr.size) arr.copyOf(expectedLen) else arr
        }

        // 3. Read MiniFAT
        val miniFatBytes = if (miniFatFirstSector >= 0 && miniFatFirstSector != endOfChain) readChain(miniFatFirstSector) else ByteArray(0)
        val miniFat = IntArray(miniFatBytes.size / 4) { idx ->
            ByteBuffer.wrap(miniFatBytes, idx * 4, 4).order(ByteOrder.LITTLE_ENDIAN).int
        }

        // 4. Parse Directory entries (128 bytes each)
        val dirBytes = readChain(dirFirstSector)
        var rootMiniStream = ByteArray(0)
        val streams = LinkedHashMap<String, ByteArray>()

        data class DirRec(val name: String, val type: Int, val startSec: Int, val size: Int)
        val recs = mutableListOf<DirRec>()
        var dPos = 0
        while (dPos + 128 <= dirBytes.size) {
            val nameLen = ((dirBytes[dPos + 64].toInt() and 0xFF) or ((dirBytes[dPos + 65].toInt() and 0xFF) shl 8)).coerceIn(0, 64)
            val objType = dirBytes[dPos + 66].toInt() and 0xFF
            val startSec = ByteBuffer.wrap(dirBytes, dPos + 116, 4).order(ByteOrder.LITTLE_ENDIAN).int
            val streamSize = ByteBuffer.wrap(dirBytes, dPos + 120, 4).order(ByteOrder.LITTLE_ENDIAN).int.coerceAtLeast(0)
            val name = if (nameLen >= 2) {
                String(dirBytes, dPos, nameLen - 2, StandardCharsets.UTF_16LE).trim('\u0000')
            } else ""
            recs.add(DirRec(name, objType, startSec, streamSize))
            dPos += 128
        }

        val rootRec = recs.firstOrNull { it.type == 5 }
        if (rootRec != null && rootRec.startSec >= 0 && rootRec.size > 0) {
            rootMiniStream = readChain(rootRec.startSec, rootRec.size)
        }

        fun readMiniChain(startSec: Int, len: Int): ByteArray {
            val out = ByteArrayOutputStream(len)
            var sec = startSec
            val visited = HashSet<Int>()
            while (sec >= 0 && sec != endOfChain && sec != freeSect && visited.add(sec)) {
                val off = sec * miniSectorSize
                if (off < 0 || off >= rootMiniStream.size) break
                val take = min(miniSectorSize, rootMiniStream.size - off)
                out.write(rootMiniStream, off, take)
                if (out.size() >= len) break
                sec = if (sec in miniFat.indices) miniFat[sec] else endOfChain
            }
            val arr = out.toByteArray()
            return if (arr.size > len) arr.copyOf(len) else arr
        }

        for (rec in recs) {
            if (rec.type == 2 && rec.name.isNotEmpty()) { // Stream object
                val data = if (rec.size < miniCutoff && rootMiniStream.isNotEmpty() && miniFat.isNotEmpty()) {
                    readMiniChain(rec.startSec, rec.size)
                } else {
                    readChain(rec.startSec, rec.size)
                }
                streams[rec.name] = data
            }
        }
        streams
    }

    /**
     * Builds a clean valid OLE2 Compound File Binary (CFB) archive containing arbitrary named streams
     * (all stored in standard 512-byte FAT sectors so readers parse them cleanly).
     */
    fun buildSyntheticOle2File(streams: Map<String, ByteArray>): ByteArray {
        val sectorSize = 512
        val endOfChain = -2
        val fatSect = -3
        val freeSect = -1

        // Allocate sectors: 0 = Directory (1 sector for up to 4 entries: Root + up to 3 streams),
        // then stream sectors, then FAT sector at end.
        val dirEntries = mutableListOf<Triple<String, Int, Int>>() // name, startSec, byteLen
        val dataSectors = mutableListOf<ByteArray>()
        val fat = mutableListOf<Int>()

        val dirSectorCount = ((1 + streams.size + 3) / 4).coerceAtLeast(1)
        for (i in 0 until dirSectorCount) {
            dataSectors.add(ByteArray(sectorSize))
            fat.add(if (i + 1 < dirSectorCount) i + 1 else endOfChain)
        }

        for ((name, raw) in streams) {
            // Pad stream to >= 4096 bytes? No — set miniCutoff = 0 in header so ALL streams use regular FAT sectors!
            val startSec = if (raw.isEmpty()) endOfChain else dataSectors.size
            if (raw.isNotEmpty()) {
                val nSec = (raw.size + sectorSize - 1) / sectorSize
                for (s in 0 until nSec) {
                    val blk = ByteArray(sectorSize)
                    val srcOff = s * sectorSize
                    val copyLen = min(sectorSize, raw.size - srcOff)
                    System.arraycopy(raw, srcOff, blk, 0, copyLen)
                    val secIdx = dataSectors.size
                    dataSectors.add(blk)
                    fat.add(if (s + 1 < nSec) secIdx + 1 else endOfChain)
                }
            }
            dirEntries.add(Triple(name, startSec, raw.size))
        }

        val fatSectorIdx = dataSectors.size
        fat.add(fatSect)
        val fatBlock = ByteArray(sectorSize)
        val fatBb = ByteBuffer.wrap(fatBlock).order(ByteOrder.LITTLE_ENDIAN)
        for (i in 0 until sectorSize / 4) {
            fatBb.putInt(i * 4, fat.getOrElse(i) { freeSect })
        }
        dataSectors.add(fatBlock)

        // Populate directory sectors
        val dirAll = ByteArray(dirSectorCount * sectorSize)
        fun writeDirEntry(slot: Int, name: String, objType: Int, startSec: Int, size: Int, childId: Int, leftId: Int, rightId: Int) {
            val base = slot * 128
            val nameUtf16 = (name + "\u0000").toByteArray(StandardCharsets.UTF_16LE)
            val copyLen = min(64, nameUtf16.size)
            System.arraycopy(nameUtf16, 0, dirAll, base, copyLen)
            val dbb = ByteBuffer.wrap(dirAll, base, 128).slice().order(ByteOrder.LITTLE_ENDIAN)
            dbb.putShort(64, copyLen.toShort())
            dirAll[base + 66] = objType.toByte()
            dirAll[base + 67] = 1 // black
            dbb.putInt(68, leftId)
            dbb.putInt(72, rightId)
            dbb.putInt(76, childId)
            dbb.putInt(116, startSec)
            dbb.putInt(120, size)
        }
        writeDirEntry(0, "Root Entry", 5, endOfChain, 0, if (dirEntries.isNotEmpty()) 1 else -1, -1, -1)
        dirEntries.forEachIndexed { i, (nm, st, sz) ->
            val slot = i + 1
            val rightSibling = if (i + 1 < dirEntries.size) slot + 1 else -1
            writeDirEntry(slot, nm, 2, st, sz, -1, -1, rightSibling)
        }
        for (i in 0 until dirSectorCount) {
            System.arraycopy(dirAll, i * sectorSize, dataSectors[i], 0, sectorSize)
        }

        // 512-byte CFB Header
        val hdr = ByteArray(512)
        System.arraycopy(OLE2_MAGIC, 0, hdr, 0, 8)
        val hbb = ByteBuffer.wrap(hdr).order(ByteOrder.LITTLE_ENDIAN)
        hbb.putShort(24, 0x003E) // minor
        hbb.putShort(26, 0x0003) // major v3
        hbb.putShort(28, 0xFFFE.toShort()) // little-endian
        hbb.putShort(30, 9) // 512-byte sectors
        hbb.putShort(32, 6) // 64-byte mini sectors
        hbb.putInt(44, 1) // num FAT sectors
        hbb.putInt(48, 0) // first dir sector
        hbb.putInt(56, 0) // mini stream cutoff = 0 (all streams in main FAT)
        hbb.putInt(60, endOfChain) // first MiniFAT
        hbb.putInt(64, 0)
        hbb.putInt(68, endOfChain) // first DIFAT
        hbb.putInt(72, 0)
        hbb.putInt(76, fatSectorIdx)
        for (i in 1 until 109) hbb.putInt(76 + i * 4, freeSect)

        val out = ByteArrayOutputStream(512 + dataSectors.size * sectorSize)
        out.write(hdr)
        for (sec in dataSectors) out.write(sec)
        return out.toByteArray()
    }

    /**
     * Universal rich/legacy document parser:
     * `.doc`, `.wps`, `.xls`, `.et`, `.ppt`, `.dps` (OLE2/CFB),
     * `.rtf`, `.epub`, `.html`/`.htm`, `.md`, `.txt`, `.csv`, plus `.docx`/`.xlsx`/`.pptx`.
     */
    fun parseLegacyOrRichDocument(bytes: ByteArray, fileNameHint: String): Result<ParsedOfficeDocument> = runCatching {
        val ext = fileNameHint.substringAfterLast('.', "").lowercase(Locale.ROOT)
        val title = fileNameHint.substringAfterLast('/').substringBeforeLast('.').ifBlank { "转换文档" }

        // Standard OOXML ZIP (.docx / .xlsx / .pptx)
        if (ext in setOf("docx", "xlsx", "pptx") && bytes.size >= 4 && bytes[0] == 0x50.toByte() && bytes[1] == 0x4B.toByte()) {
            return@runCatching OfficeReverseDocumentParser.parseOfficeArchive(bytes, fileNameHint).getOrThrow()
        }

        // EPUB (ZIP container)
        if (ext == "epub" || (bytes.size >= 4 && bytes[0] == 0x50.toByte() && bytes[1] == 0x4B.toByte() && hasZipEntry(bytes, "META-INF/container.xml"))) {
            return@runCatching parseEpubToOfficeDoc(bytes, title)
        }

        // OLE2 Binary Office (.doc / .wps / .xls / .et / .ppt / .dps)
        if (isOle2CompoundFile(bytes)) {
            val streams = readOle2Streams(bytes).getOrThrow()
            return@runCatching when {
                streams.containsKey("Workbook") || streams.containsKey("Book") || ext == "xls" || ext == "et" ->
                    parseBiff8XlsStreams(streams, title)
                streams.containsKey("PowerPoint Document") || ext == "ppt" || ext == "dps" ->
                    parseBinaryPptStreams(streams, title)
                else ->
                    parseBinaryWordDocStreams(streams, title)
            }
        }

        // RTF
        val headAscii = String(bytes, 0, min(64, bytes.size), StandardCharsets.ISO_8859_1).trimStart()
        if (ext == "rtf" || headAscii.startsWith("{\\rtf")) {
            return@runCatching parseRtfToOfficeDoc(bytes, title)
        }

        // HTML / HTM
        if (ext == "html" || ext == "htm" || headAscii.lowercase(Locale.ROOT).let { it.contains("<html") || it.contains("<!doctype html") || it.contains("<body") }) {
            return@runCatching parseHtmlToOfficeDoc(bytes, title)
        }

        // CSV
        if (ext == "csv") {
            val text = decodeUtf8OrGbk(bytes)
            val rows = text.replace("\r\n", "\n").split('\n').filter { it.isNotBlank() }.map { parseCsvRow(it) }
            val cols = max(1, rows.maxOfOrNull { it.size } ?: 1)
            val norm = rows.map { r -> if (r.size >= cols) r.take(cols) else r + List(cols - r.size) { "" } }
            val tbl = RecognizedTable(norm, cols)
            return@runCatching ParsedOfficeDocument(
                format = OfficeFormatKind.XLSX,
                title = title,
                sheets = listOf(ParsedOfficeSheet(title.take(28), tbl)),
                tables = listOf(tbl)
            )
        }

        // Markdown / Plain Text fallback
        val plain = decodeUtf8OrGbk(bytes)
        val paras = plain.replace("\r\n", "\n").split('\n').mapNotNull { raw ->
            val t = raw.trimEnd()
            if (t.isBlank()) null
            else if (t.startsWith("# ")) ParsedDocxParagraph(t.removePrefix("# ").trim(), headingLevel = 1, bold = true, fontSizePt = 18f)
            else if (t.startsWith("## ")) ParsedDocxParagraph(t.removePrefix("## ").trim(), headingLevel = 2, bold = true, fontSizePt = 14.5f)
            else ParsedDocxParagraph(t, fontSizePt = 11f)
        }
        ParsedOfficeDocument(OfficeFormatKind.DOCX, title, paragraphs = paras)
    }

    private fun parseBinaryWordDocStreams(streams: Map<String, ByteArray>, title: String): ParsedOfficeDocument {
        val wordDoc = streams["WordDocument"] ?: streams.values.firstOrNull() ?: ByteArray(0)
        val tableStream = streams["1Table"] ?: streams["0Table"]
        val extracted = StringBuilder()

        // Try Word Binary FIB + Clx/Pcdt Piece Table extraction first
        if (wordDoc.size >= 0x1AA && tableStream != null) {
            val bb = ByteBuffer.wrap(wordDoc).order(ByteOrder.LITTLE_ENDIAN)
            val magic = bb.getShort(0).toInt() and 0xFFFF
            if (magic == 0xA5EC) {
                val fcClx = bb.getInt(0x01A2)
                val lcbClx = bb.getInt(0x01A6)
                if (fcClx >= 0 && lcbClx > 4 && fcClx + lcbClx <= tableStream.size) {
                    var p = fcClx
                    val end = fcClx + lcbClx
                    while (p < end && tableStream[p] == 0x01.toByte()) {
                        val grpLen = ((tableStream[p + 1].toInt() and 0xFF) or ((tableStream[p + 2].toInt() and 0xFF) shl 8))
                        p += 3 + grpLen
                    }
                    if (p + 5 <= end && tableStream[p] == 0x02.toByte()) {
                        val pcdtSize = ByteBuffer.wrap(tableStream, p + 1, 4).order(ByteOrder.LITTLE_ENDIAN).int
                        val plcStart = p + 5
                        val n = (pcdtSize - 4) / 12
                        if (n > 0 && plcStart + (n + 1) * 4 + n * 8 <= tableStream.size) {
                            val cp = IntArray(n + 1) { idx ->
                                ByteBuffer.wrap(tableStream, plcStart + idx * 4, 4).order(ByteOrder.LITTLE_ENDIAN).int
                            }
                            val pcdBase = plcStart + (n + 1) * 4
                            for (i in 0 until n) {
                                val charCount = (cp[i + 1] - cp[i]).coerceAtLeast(0)
                                val fcRaw = ByteBuffer.wrap(tableStream, pcdBase + i * 8 + 2, 4).order(ByteOrder.LITTLE_ENDIAN).int
                                val isCompressedAnsi = (fcRaw and 0x40000000) != 0
                                val byteOffset = if (isCompressedAnsi) (fcRaw and 0x3FFFFFFF) / 2 else (fcRaw and 0x3FFFFFFF)
                                val byteLen = if (isCompressedAnsi) charCount else charCount * 2
                                if (byteOffset >= 0 && byteOffset + byteLen <= wordDoc.size) {
                                    val chunk = if (isCompressedAnsi) {
                                        String(wordDoc, byteOffset, byteLen, StandardCharsets.ISO_8859_1)
                                    } else {
                                        String(wordDoc, byteOffset, byteLen, StandardCharsets.UTF_16LE)
                                    }
                                    extracted.append(chunk)
                                }
                            }
                        }
                    }
                }
            }
        }

        // Fallback: scan readable UTF-16LE / UTF-8 text runs inside WordDocument
        if (extracted.isEmpty()) {
            extracted.append(extractReadableUnicodeOrAsciiRuns(wordDoc))
        }

        val paras = extracted.toString()
            .replace("\r\n", "\n").replace('\r', '\n').replace('\u0007', '\t')
            .split('\n')
            .map { it.replace(Regex("""[\u0000-\u0008\u000B-\u001F]"""), "").trim() }
            .filter { it.isNotEmpty() }
            .mapIndexed { idx, line ->
                ParsedDocxParagraph(
                    text = line,
                    headingLevel = if (idx == 0 && line.length <= 48) 1 else 0,
                    bold = idx == 0 && line.length <= 48,
                    fontSizePt = if (idx == 0 && line.length <= 48) 16f else 11f
                )
            }
        return ParsedOfficeDocument(OfficeFormatKind.DOCX, title, paragraphs = paras)
    }

    private fun parseBiff8XlsStreams(streams: Map<String, ByteArray>, title: String): ParsedOfficeDocument {
        val wb = streams["Workbook"] ?: streams["Book"] ?: ByteArray(0)
        val sst = mutableListOf<String>()
        val sheetNames = mutableListOf<String>()
        val sheetsCells = mutableListOf<MutableMap<Pair<Int, Int>, String>>()
        var currentSheetIdx = -1

        var pos = 0
        while (pos + 4 <= wb.size) {
            val recId = (wb[pos].toInt() and 0xFF) or ((wb[pos + 1].toInt() and 0xFF) shl 8)
            val recLen = (wb[pos + 2].toInt() and 0xFF) or ((wb[pos + 3].toInt() and 0xFF) shl 8)
            pos += 4
            if (pos + recLen > wb.size) break
            val rec = wb.copyOfRange(pos, pos + recLen)
            pos += recLen

            when (recId) {
                0x0809 -> { // BOF
                    if (rec.size >= 4) {
                        val subType = (rec[2].toInt() and 0xFF) or ((rec[3].toInt() and 0xFF) shl 8)
                        if (subType == 0x0010) { // Worksheet
                            currentSheetIdx++
                            sheetsCells.add(HashMap())
                        }
                    }
                }
                0x0085 -> { // BOUNDSHEET
                    if (rec.size >= 8) {
                        val nameLen = rec[6].toInt() and 0xFF
                        val flags = rec[7].toInt() and 0xFF
                        val isUtf16 = (flags and 0x01) != 0
                        val bytesNeeded = if (isUtf16) nameLen * 2 else nameLen
                        if (8 + bytesNeeded <= rec.size) {
                            val nm = if (isUtf16) String(rec, 8, bytesNeeded, StandardCharsets.UTF_16LE)
                            else String(rec, 8, bytesNeeded, StandardCharsets.ISO_8859_1)
                            sheetNames.add(nm)
                        }
                    }
                }
                0x00FC -> { // SST
                    if (rec.size >= 8) {
                        val uniqueCount = ByteBuffer.wrap(rec, 4, 4).order(ByteOrder.LITTLE_ENDIAN).int.coerceIn(0, 50_000)
                        var sp = 8
                        for (i in 0 until uniqueCount) {
                            if (sp + 3 > rec.size) break
                            val cch = (rec[sp].toInt() and 0xFF) or ((rec[sp + 1].toInt() and 0xFF) shl 8)
                            val fl = rec[sp + 2].toInt() and 0xFF
                            sp += 3
                            val isUtf16 = (fl and 0x01) != 0
                            val hasRich = (fl and 0x08) != 0
                            val hasExt = (fl and 0x04) != 0
                            val richRuns = if (hasRich && sp + 2 <= rec.size) {
                                val v = (rec[sp].toInt() and 0xFF) or ((rec[sp + 1].toInt() and 0xFF) shl 8); sp += 2; v
                            } else 0
                            val extLen = if (hasExt && sp + 4 <= rec.size) {
                                val v = ByteBuffer.wrap(rec, sp, 4).order(ByteOrder.LITTLE_ENDIAN).int; sp += 4; v
                            } else 0
                            val byteLen = if (isUtf16) cch * 2 else cch
                            if (sp + byteLen > rec.size) break
                            val str = if (isUtf16) String(rec, sp, byteLen, StandardCharsets.UTF_16LE)
                            else String(rec, sp, byteLen, StandardCharsets.ISO_8859_1)
                            sst.add(str)
                            sp += byteLen + richRuns * 4 + extLen
                        }
                    }
                }
                0x00FD -> { // LABELSST
                    if (rec.size >= 10) {
                        val target = ensureSheetMap(sheetsCells, currentSheetIdx)
                        val row = (rec[0].toInt() and 0xFF) or ((rec[1].toInt() and 0xFF) shl 8)
                        val col = (rec[2].toInt() and 0xFF) or ((rec[3].toInt() and 0xFF) shl 8)
                        val idx = ByteBuffer.wrap(rec, 6, 4).order(ByteOrder.LITTLE_ENDIAN).int
                        if (idx in sst.indices) target[row to col] = sst[idx]
                    }
                }
                0x0204 -> { // LABEL
                    if (rec.size >= 9) {
                        val target = ensureSheetMap(sheetsCells, currentSheetIdx)
                        val row = (rec[0].toInt() and 0xFF) or ((rec[1].toInt() and 0xFF) shl 8)
                        val col = (rec[2].toInt() and 0xFF) or ((rec[3].toInt() and 0xFF) shl 8)
                        val cch = (rec[6].toInt() and 0xFF) or ((rec[7].toInt() and 0xFF) shl 8)
                        val fl = rec[8].toInt() and 0xFF
                        val isUtf16 = (fl and 0x01) != 0
                        val bLen = if (isUtf16) cch * 2 else cch
                        if (9 + bLen <= rec.size) {
                            target[row to col] = if (isUtf16) String(rec, 9, bLen, StandardCharsets.UTF_16LE)
                            else String(rec, 9, bLen, StandardCharsets.ISO_8859_1)
                        }
                    }
                }
                0x0203 -> { // NUMBER
                    if (rec.size >= 14) {
                        val target = ensureSheetMap(sheetsCells, currentSheetIdx)
                        val row = (rec[0].toInt() and 0xFF) or ((rec[1].toInt() and 0xFF) shl 8)
                        val col = (rec[2].toInt() and 0xFF) or ((rec[3].toInt() and 0xFF) shl 8)
                        val d = ByteBuffer.wrap(rec, 6, 8).order(ByteOrder.LITTLE_ENDIAN).double
                        target[row to col] = formatExcelDouble(d)
                    }
                }
                0x027E -> { // RK
                    if (rec.size >= 10) {
                        val target = ensureSheetMap(sheetsCells, currentSheetIdx)
                        val row = (rec[0].toInt() and 0xFF) or ((rec[1].toInt() and 0xFF) shl 8)
                        val col = (rec[2].toInt() and 0xFF) or ((rec[3].toInt() and 0xFF) shl 8)
                        val rk = ByteBuffer.wrap(rec, 6, 4).order(ByteOrder.LITTLE_ENDIAN).int
                        target[row to col] = formatExcelDouble(decodeBiffRk(rk))
                    }
                }
                0x00BD -> { // MULRK
                    if (rec.size >= 12) {
                        val target = ensureSheetMap(sheetsCells, currentSheetIdx)
                        val row = (rec[0].toInt() and 0xFF) or ((rec[1].toInt() and 0xFF) shl 8)
                        val firstCol = (rec[2].toInt() and 0xFF) or ((rec[3].toInt() and 0xFF) shl 8)
                        var off = 4
                        var c = firstCol
                        while (off + 6 <= rec.size - 2) {
                            val rk = ByteBuffer.wrap(rec, off + 2, 4).order(ByteOrder.LITTLE_ENDIAN).int
                            target[row to c] = formatExcelDouble(decodeBiffRk(rk))
                            off += 6
                            c++
                        }
                    }
                }
            }
        }

        val parsedSheets = sheetsCells.mapIndexed { idx, cellMap ->
            val maxR = (cellMap.keys.maxOfOrNull { it.first } ?: 0).coerceAtMost(2000)
            val maxC = (cellMap.keys.maxOfOrNull { it.second } ?: 0).coerceAtMost(64)
            val rows = List(maxR + 1) { r -> List(maxC + 1) { c -> cellMap[r to c].orEmpty() } }
            val name = sheetNames.getOrElse(idx) { "Sheet${idx + 1}" }
            ParsedOfficeSheet(name, RecognizedTable(rows, maxC + 1))
        }.ifEmpty {
            listOf(ParsedOfficeSheet("Sheet1", RecognizedTable(listOf(listOf("（未检测到单元格数据）")), 1)))
        }
        return ParsedOfficeDocument(OfficeFormatKind.XLSX, title, sheets = parsedSheets, tables = parsedSheets.map { it.table })
    }

    private fun ensureSheetMap(list: MutableList<MutableMap<Pair<Int, Int>, String>>, idx: Int): MutableMap<Pair<Int, Int>, String> {
        if (idx >= 0 && idx < list.size) return list[idx]
        if (list.isEmpty()) list.add(HashMap())
        return list.last()
    }

    private fun decodeBiffRk(rk: Int): Double {
        val isDiv100 = (rk and 0x01) != 0
        val isInt = (rk and 0x02) != 0
        val raw = if (isInt) {
            (rk shr 2).toDouble()
        } else {
            java.lang.Double.longBitsToDouble((rk.toLong() and 0xFFFFFFFCL) shl 32)
        }
        return if (isDiv100) raw / 100.0 else raw
    }

    private fun formatExcelDouble(d: Double): String {
        if (!d.isFinite()) return ""
        val asLong = d.toLong()
        return if (abs(d - asLong.toDouble()) < 1e-9) asLong.toString() else String.format(Locale.US, "%.4f", d).trimEnd('0').trimEnd('.')
    }

    private fun parseBinaryPptStreams(streams: Map<String, ByteArray>, title: String): ParsedOfficeDocument {
        val ppt = streams["PowerPoint Document"] ?: streams.values.firstOrNull() ?: ByteArray(0)
        val slideTexts = mutableListOf<MutableList<String>>()
        var curSlide: MutableList<String>? = null

        fun walkRecords(start: Int, end: Int, depth: Int) {
            if (depth > 16) return
            var p = start
            while (p + 8 <= end) {
                val verInst = (ppt[p].toInt() and 0xFF) or ((ppt[p + 1].toInt() and 0xFF) shl 8)
                val ver = verInst and 0x0F
                val recType = (ppt[p + 2].toInt() and 0xFF) or ((ppt[p + 3].toInt() and 0xFF) shl 8)
                val recLen = ByteBuffer.wrap(ppt, p + 4, 4).order(ByteOrder.LITTLE_ENDIAN).int
                val bodyStart = p + 8
                val bodyEnd = bodyStart + recLen
                if (recLen < 0 || bodyEnd > end) break

                if (recType == 0x03EE) { // SlideContainer
                    curSlide = mutableListOf()
                    slideTexts.add(curSlide!!)
                }
                if (ver == 0x0F) {
                    walkRecords(bodyStart, bodyEnd, depth + 1)
                } else {
                    when (recType) {
                        0x0FA0 -> { // TextCharsAtom (UTF-16LE)
                            val s = String(ppt, bodyStart, recLen, StandardCharsets.UTF_16LE).replace('\r', '\n').trim()
                            if (s.isNotEmpty()) {
                                val target = curSlide ?: mutableListOf<String>().also { curSlide = it; slideTexts.add(it) }
                                target.add(s)
                            }
                        }
                        0x0FA8 -> { // TextBytesAtom (CP1252/Latin1)
                            val s = String(ppt, bodyStart, recLen, StandardCharsets.ISO_8859_1).replace('\r', '\n').trim()
                            if (s.isNotEmpty()) {
                                val target = curSlide ?: mutableListOf<String>().also { curSlide = it; slideTexts.add(it) }
                                target.add(s)
                            }
                        }
                    }
                }
                p = bodyEnd
            }
        }
        walkRecords(0, ppt.size, 0)

        val slides = slideTexts.filter { it.isNotEmpty() }.mapIndexed { idx, texts ->
            val shapes = texts.mapIndexed { tIdx, txt ->
                ParsedPptxTextShape(
                    text = txt,
                    xPt = 54f,
                    yPt = if (tIdx == 0) 42f else 118f + (tIdx - 1) * 76f,
                    widthPt = 852f,
                    heightPt = if (tIdx == 0) 64f else 68f,
                    fontSizePt = if (tIdx == 0) 24f else 15f,
                    bold = tIdx == 0
                )
            }
            ParsedPptxSlide(idx, 960f, 540f, shapes, emptyList())
        }
        return ParsedOfficeDocument(OfficeFormatKind.PPTX, title, slides = slides)
    }

    fun parseRtfToOfficeDoc(bytes: ByteArray, title: String = "RTF 文档"): ParsedOfficeDocument {
        val raw = String(bytes, StandardCharsets.ISO_8859_1)
        val out = StringBuilder()
        val gbk = runCatching { Charset.forName("GBK") }.getOrDefault(StandardCharsets.ISO_8859_1)
        val skipGroups = setOf("fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer", "listtable", "listoverridetable")

        data class RtfState(val uc: Int, val skip: Boolean)
        val stack = ArrayDeque<RtfState>()
        var uc = 1
        var skip = false
        var i = 0
        val hexBuf = ByteArrayOutputStream()

        fun flushHex() {
            if (hexBuf.size() > 0) {
                if (!skip) out.append(String(hexBuf.toByteArray(), gbk))
                hexBuf.reset()
            }
        }

        while (i < raw.length) {
            val ch = raw[i]
            when (ch) {
                '{' -> {
                    flushHex()
                    stack.addLast(RtfState(uc, skip))
                    i++
                }
                '}' -> {
                    flushHex()
                    val prev = if (stack.isNotEmpty()) stack.removeLast() else RtfState(1, false)
                    uc = prev.uc
                    skip = prev.skip
                    i++
                }
                '\r', '\n' -> i++
                '\\' -> {
                    i++
                    if (i >= raw.length) break
                    val next = raw[i]
                    when {
                        next == '\'' && i + 2 < raw.length -> {
                            val b = raw.substring(i + 1, i + 3).toIntOrNull(16)
                            if (b != null) hexBuf.write(b)
                            i += 3
                        }
                        next == '\\' || next == '{' || next == '}' -> {
                            flushHex()
                            if (!skip) out.append(next)
                            i++
                        }
                        next == '*' -> {
                            flushHex()
                            skip = true
                            i++
                        }
                        next == '~' -> {
                            flushHex()
                            if (!skip) out.append(' ')
                            i++
                        }
                        next.isLetter() -> {
                            flushHex()
                            val wStart = i
                            while (i < raw.length && raw[i].isLetter()) i++
                            val word = raw.substring(wStart, i)
                            val nStart = i
                            if (i < raw.length && (raw[i] == '-' || raw[i].isDigit())) {
                                i++
                                while (i < raw.length && raw[i].isDigit()) i++
                            }
                            val num = raw.substring(nStart, i).toIntOrNull()
                            if (i < raw.length && raw[i] == ' ') i++
                            if (word in skipGroups) {
                                skip = true
                            } else if (!skip) {
                                when (word) {
                                    "par", "line" -> out.append('\n')
                                    "tab" -> out.append("    ")
                                    "uc" -> if (num != null) uc = num.coerceIn(0, 8)
                                    "u" -> if (num != null) {
                                        val code = if (num < 0) num + 65536 else num
                                        out.append(code.toChar())
                                        // Skip uc replacement chars
                                        var skipped = 0
                                        while (skipped < uc && i < raw.length) {
                                            if (raw[i] == '\\' && i + 3 < raw.length && raw[i + 1] == '\'') {
                                                i += 4
                                            } else if (raw[i] == '{' || raw[i] == '}') {
                                                break
                                            } else {
                                                i++
                                            }
                                            skipped++
                                        }
                                    }
                                }
                            }
                        }
                        else -> i++
                    }
                }
                else -> {
                    flushHex()
                    if (!skip) out.append(ch)
                    i++
                }
            }
        }
        flushHex()

        val paras = out.toString().split('\n').map { it.trim() }.filter { it.isNotEmpty() }.mapIndexed { idx, line ->
            ParsedDocxParagraph(line, headingLevel = if (idx == 0 && line.length <= 42) 1 else 0, bold = idx == 0 && line.length <= 42, fontSizePt = if (idx == 0 && line.length <= 42) 16f else 11f)
        }
        return ParsedOfficeDocument(OfficeFormatKind.DOCX, title, paragraphs = paras)
    }

    fun parseHtmlToOfficeDoc(bytes: ByteArray, title: String = "HTML 文档"): ParsedOfficeDocument {
        var html = decodeUtf8OrGbk(bytes)
        val docTitle = Regex("""(?is)<title[^>]*>(.*?)</title>""").find(html)?.groupValues?.get(1)?.let { unescapeHtml(it).trim() }?.ifBlank { title } ?: title
        html = html
            .replace(Regex("""(?is)<script[^>]*>.*?</script>"""), "")
            .replace(Regex("""(?is)<style[^>]*>.*?</style>"""), "")
            .replace(Regex("""(?is)<!--.*?-->"""), "")

        val tables = mutableListOf<RecognizedTable>()
        for (tm in Regex("""(?is)<table[^>]*>(.*?)</table>""").findAll(html)) {
            val rows = mutableListOf<List<String>>()
            for (tr in Regex("""(?is)<tr[^>]*>(.*?)</tr>""").findAll(tm.groupValues[1])) {
                val cells = Regex("""(?is)<t[hd][^>]*>(.*?)</t[hd]>""").findAll(tr.groupValues[1])
                    .map { unescapeHtml(it.groupValues[1].replace(Regex("""<[^>]+>"""), " ")).replace(Regex("""\s+"""), " ").trim() }
                    .toList()
                if (cells.isNotEmpty()) rows.add(cells)
            }
            if (rows.isNotEmpty()) {
                val cols = max(1, rows.maxOf { it.size })
                val norm = rows.map { r -> if (r.size >= cols) r.take(cols) else r + List(cols - r.size) { "" } }
                tables.add(RecognizedTable(norm, cols))
            }
        }
        val withoutTables = html.replace(Regex("""(?is)<table[^>]*>.*?</table>"""), "\n")

        val paras = mutableListOf<ParsedDocxParagraph>()
        val blockRx = Regex("""(?is)<(h[1-6]|p|li|div|blockquote)[^>]*>(.*?)</\1>""")
        for (m in blockRx.findAll(withoutTables)) {
            val tag = m.groupValues[1].lowercase(Locale.ROOT)
            val txt = unescapeHtml(m.groupValues[2].replace(Regex("""(?i)<br\s*/?>"""), "\n").replace(Regex("""<[^>]+>"""), ""))
                .replace(Regex("""[ \t]+"""), " ").trim()
            if (txt.isEmpty()) continue
            val hLevel = if (tag.startsWith("h")) tag.drop(1).toIntOrNull()?.coerceIn(1, 4) ?: 1 else 0
            val prefix = if (tag == "li") "• " else ""
            paras.add(
                ParsedDocxParagraph(
                    text = "$prefix$txt",
                    headingLevel = hLevel,
                    bold = hLevel > 0,
                    fontSizePt = when (hLevel) { 1 -> 18f; 2 -> 15f; 3 -> 13f; else -> 11f }
                )
            )
        }
        if (paras.isEmpty()) {
            val stripped = unescapeHtml(withoutTables.replace(Regex("""<[^>]+>"""), "\n"))
            stripped.split('\n').map { it.trim() }.filter { it.isNotEmpty() }.forEach {
                paras.add(ParsedDocxParagraph(it, fontSizePt = 11f))
            }
        }
        return ParsedOfficeDocument(OfficeFormatKind.DOCX, docTitle, paragraphs = paras, tables = tables)
    }

    fun parseEpubToOfficeDoc(bytes: ByteArray, title: String = "EPUB 电子书"): ParsedOfficeDocument {
        val entries = unzipEntries(bytes)
        val containerXml = entries["META-INF/container.xml"]?.toString(StandardCharsets.UTF_8).orEmpty()
        val opfPath = Regex("full-path\\s*=\\s*\"([^\"]+)\"").find(containerXml)?.groupValues?.get(1)
            ?: entries.keys.firstOrNull { it.endsWith(".opf", ignoreCase = true) }
            ?: ""
        val opfDir = if (opfPath.contains('/')) opfPath.substringBeforeLast('/') + "/" else ""
        val opfXml = entries[opfPath]?.toString(StandardCharsets.UTF_8).orEmpty()

        val epubTitle = Regex("""(?is)<dc:title[^>]*>(.*?)</dc:title>""").find(opfXml)?.groupValues?.get(1)?.let { unescapeHtml(it).trim() }?.ifBlank { title } ?: title
        val manifest = LinkedHashMap<String, String>()
        for (m in Regex("""(?is)<item\b([^>]+)>""").findAll(opfXml)) {
            val attrs = m.groupValues[1]
            val id = Regex("id\\s*=\\s*\"([^\"]+)\"").find(attrs)?.groupValues?.get(1) ?: continue
            val href = Regex("href\\s*=\\s*\"([^\"]+)\"").find(attrs)?.groupValues?.get(1) ?: continue
            manifest[id] = opfDir + href.trimStart('/')
        }
        val spinePaths = mutableListOf<String>()
        for (m in Regex("""(?is)<itemref\b([^>]+)>""").findAll(opfXml)) {
            val idref = Regex("idref\\s*=\\s*\"([^\"]+)\"").find(m.groupValues[1])?.groupValues?.get(1) ?: continue
            manifest[idref]?.let { spinePaths.add(it) }
        }
        if (spinePaths.isEmpty()) {
            entries.keys.filter { it.endsWith(".xhtml", true) || it.endsWith(".html", true) || it.endsWith(".htm", true) }
                .sorted().forEach { spinePaths.add(it) }
        }

        val allParas = mutableListOf<ParsedDocxParagraph>()
        val allTables = mutableListOf<RecognizedTable>()
        spinePaths.forEachIndexed { idx, path ->
            val chBytes = entries[path] ?: return@forEachIndexed
            val parsed = parseHtmlToOfficeDoc(chBytes, epubTitle)
            if (idx > 0 && parsed.paragraphs.isNotEmpty()) {
                allParas.add(parsed.paragraphs.first().copy(pageBreakBefore = true))
                allParas.addAll(parsed.paragraphs.drop(1))
            } else {
                allParas.addAll(parsed.paragraphs)
            }
            allTables.addAll(parsed.tables)
        }
        return ParsedOfficeDocument(OfficeFormatKind.DOCX, epubTitle, paragraphs = allParas, tables = allTables)
    }

    /**
     * Pure-JVM PDF -> .epub / .html / .rtf exporter preserving headings, paragraphs & tables.
     */
    fun exportDocumentToRichFormat(
        title: String,
        paragraphs: List<String>,
        tables: List<RecognizedTable> = emptyList(),
        format: RichDocExportFormat
    ): ByteArray {
        val safeTitle = title.ifBlank { "导出文档" }
        return when (format) {
            RichDocExportFormat.HTML -> buildResponsiveHtml5(safeTitle, paragraphs, tables).toByteArray(StandardCharsets.UTF_8)
            RichDocExportFormat.RTF -> buildRtfDocument(safeTitle, paragraphs, tables).toByteArray(StandardCharsets.ISO_8859_1)
            RichDocExportFormat.EPUB -> buildEpub3Archive(safeTitle, paragraphs, tables)
        }
    }

    private fun buildResponsiveHtml5(title: String, paragraphs: List<String>, tables: List<RecognizedTable>): String = buildString {
        append("<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\"/>")
        append("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"/>")
        append("<title>${xmlEsc(title)}</title>")
        append("<style>body{font-family:-apple-system,BlinkMacSystemFont,'PingFang SC','Microsoft YaHei',sans-serif;max-width:860px;margin:28px auto;padding:0 18px;line-height:1.75;color:#0f172a;background:#fff}")
        append("h1{font-size:1.65rem;border-bottom:2px solid #2563eb;padding-bottom:8px}h2{font-size:1.25rem;margin-top:22px}p{margin:10px 0}")
        append("table{border-collapse:collapse;width:100%;margin:16px 0}th,td{border:1px solid #cbd5e1;padding:7px 10px;text-align:left}th{background:#eff6ff}</style></head><body>")
        append("<h1>${xmlEsc(title)}</h1>")
        for (p in paragraphs) {
            val t = p.trim()
            if (t.isEmpty()) continue
            if (t.startsWith("## ")) append("<h2>${xmlEsc(t.removePrefix("## "))}</h2>")
            else append("<p>${xmlEsc(t)}</p>")
        }
        for (tbl in tables) {
            append("<table>")
            tbl.rows.forEachIndexed { rIdx, row ->
                append("<tr>")
                val tag = if (rIdx == 0) "th" else "td"
                for (cell in row) append("<$tag>${xmlEsc(cell)}</$tag>")
                append("</tr>")
            }
            append("</table>")
        }
        append("</body></html>")
    }

    private fun buildRtfDocument(title: String, paragraphs: List<String>, tables: List<RecognizedTable>): String = buildString {
        fun rtfEscape(s: String): String {
            val sb = StringBuilder(s.length * 2)
            for (c in s) {
                when {
                    c == '\\' || c == '{' || c == '}' -> sb.append('\\').append(c)
                    c == '\n' -> sb.append("\\line ")
                    c.code in 0x20..0x7E -> sb.append(c)
                    else -> {
                        val signed16 = c.code.toShort().toInt()
                        sb.append("\\u").append(signed16).append('?')
                    }
                }
            }
            return sb.toString()
        }
        append("{\\rtf1\\ansi\\ansicpg936\\deff0{\\fonttbl{\\f0\\fnil\\fcharset134 SimSun;}}\\uc1\\pard\\b\\fs32 ")
        append(rtfEscape(title)).append("\\b0\\fs22\\par\n")
        for (p in paragraphs) {
            if (p.isBlank()) continue
            append("\\pard ").append(rtfEscape(p.trim())).append("\\par\n")
        }
        for (tbl in tables) {
            for (row in tbl.rows) {
                append("\\pard ").append(row.joinToString("\\tab ") { rtfEscape(it) }).append("\\par\n")
            }
        }
        append("}")
    }

    private fun buildEpub3Archive(title: String, paragraphs: List<String>, tables: List<RecognizedTable>): ByteArray {
        val baos = ByteArrayOutputStream()
        ZipOutputStream(baos).use { zos ->
            // mimetype MUST be first & stored uncompressed per EPUB spec
            val mimeBytes = "application/epub+zip".toByteArray(StandardCharsets.US_ASCII)
            val mimeEntry = ZipEntry("mimetype").apply {
                method = ZipEntry.STORED
                size = mimeBytes.size.toLong()
                compressedSize = mimeBytes.size.toLong()
                crc = java.util.zip.CRC32().apply { update(mimeBytes) }.value
            }
            zos.putNextEntry(mimeEntry); zos.write(mimeBytes); zos.closeEntry()

            fun putUtf8(path: String, text: String) {
                zos.putNextEntry(ZipEntry(path))
                zos.write(text.toByteArray(StandardCharsets.UTF_8))
                zos.closeEntry()
            }

            putUtf8(
                "META-INF/container.xml",
                """<?xml version="1.0" encoding="UTF-8"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"""
            )
            putUtf8(
                "OEBPS/content.opf",
                """<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">pinshot-epub-${System.currentTimeMillis()}</dc:identifier><dc:title>${xmlEsc(title)}</dc:title><dc:language>zh-CN</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="ch1" href="chapter1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"""
            )
            putUtf8(
                "OEBPS/nav.xhtml",
                """<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>${xmlEsc(title)}</title></head><body><nav epub:type="toc"><h1>目录</h1><ol><li><a href="chapter1.xhtml">${xmlEsc(title)}</a></li></ol></nav></body></html>"""
            )
            val bodyContent = buildString {
                append("<h1>${xmlEsc(title)}</h1>")
                for (p in paragraphs) if (p.isNotBlank()) append("<p>${xmlEsc(p.trim())}</p>")
                for (tbl in tables) {
                    append("<table border=\"1\">")
                    for (row in tbl.rows) {
                        append("<tr>")
                        for (c in row) append("<td>${xmlEsc(c)}</td>")
                        append("</tr>")
                    }
                    append("</table>")
                }
            }
            putUtf8(
                "OEBPS/chapter1.xhtml",
                """<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>${xmlEsc(title)}</title></head><body>$bodyContent</body></html>"""
            )
        }
        return baos.toByteArray()
    }

    /**
     * Pure-JVM vector PDF generator for ParsedOfficeDocument (works without Android PdfDocument in unit tests too).
     */
    fun buildSimpleVectorTextPdf(title: String, lines: List<String>): ByteArray {
        val safeLines = (listOf(title) + lines).filter { it.isNotBlank() }.ifEmpty { listOf(title.ifBlank { "Document" }) }
        val linesPerPage = 42
        val chunks = safeLines.chunked(linesPerPage)
        val out = ByteArrayOutputStream()
        fun w(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))
        val offsets = LinkedHashMap<Int, Int>()
        w("%PDF-1.4\n")
        val fontObj = 3
        val pageIds = chunks.indices.map { 4 + it * 2 }
        offsets[1] = out.size()
        w("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")
        offsets[2] = out.size()
        w("2 0 obj\n<< /Type /Pages /Kids [${pageIds.joinToString(" ") { "$it 0 R" }}] /Count ${pageIds.size} >>\nendobj\n")
        offsets[fontObj] = out.size()
        w("$fontObj 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n")

        chunks.forEachIndexed { idx, pageLines ->
            val pObj = 4 + idx * 2
            val cObj = pObj + 1
            offsets[pObj] = out.size()
            w("$pObj 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 $fontObj 0 R >> >> /Contents $cObj 0 R >>\nendobj\n")
            val streamText = buildString {
                append("BT\n/F1 11 Tf\n")
                var y = 790
                for (ln in pageLines) {
                    val asciiSafe = ln.map { c -> if (c.code in 0x20..0x7E) c else '?' }.joinToString("")
                    append("1 0 0 1 48 $y Tm (${escapePdfLiteral(asciiSafe)}) Tj\n")
                    y -= 17
                }
                append("ET\n")
            }
            val sbBytes = streamText.toByteArray(StandardCharsets.ISO_8859_1)
            offsets[cObj] = out.size()
            w("$cObj 0 obj\n<< /Length ${sbBytes.size} >>\nstream\n")
            out.write(sbBytes)
            w("\nendstream\nendobj\n")
        }
        val total = 4 + chunks.size * 2
        val xref = out.size()
        w("xref\n0 $total\n0000000000 65535 f \n")
        for (i in 1 until total) w(String.format(Locale.US, "%010d 00000 n \n", offsets[i] ?: 0))
        w("trailer\n<< /Size $total /Root 1 0 R >>\nstartxref\n$xref\n%%EOF\n")
        return out.toByteArray()
    }

    // ========================================================================
    // #14 Pure-Kotlin Guomi SM3 & SM2, ECDSA P-256/P-384 & Legacy .p12 PBES1
    // ========================================================================

    /**
     * Pure-Kotlin GM/T 0004-2012 SM3 cryptographic hash function (256-bit digest).
     */
    fun sm3Digest(data: ByteArray): ByteArray {
        val bitLen = data.size.toLong() * 8L
        val padLen = ((56 - ((data.size + 1) % 64)) + 64) % 64
        val padded = ByteArray(data.size + 1 + padLen + 8)
        System.arraycopy(data, 0, padded, 0, data.size)
        padded[data.size] = 0x80.toByte()
        ByteBuffer.wrap(padded, padded.size - 8, 8).order(ByteOrder.BIG_ENDIAN).putLong(bitLen)

        val iv = intArrayOf(
            0x7380166F, 0x4914B2B9, 0x172442D7, 0xDA8A0600.toInt(),
            0xA96F30BC.toInt(), 0x163138AA, 0xE38DEE4D.toInt(), 0xB0FB0E4E.toInt()
        )
        fun rotl(x: Int, n: Int): Int {
            val k = n and 31
            return (x shl k) or (x ushr (32 - k))
        }
        fun p0(x: Int): Int = x xor rotl(x, 9) xor rotl(x, 17)
        fun p1(x: Int): Int = x xor rotl(x, 15) xor rotl(x, 23)
        fun ff(x: Int, y: Int, z: Int, j: Int): Int = if (j < 16) (x xor y xor z) else ((x and y) or (x and z) or (y and z))
        fun gg(x: Int, y: Int, z: Int, j: Int): Int = if (j < 16) (x xor y xor z) else ((x and y) or (x.inv() and z))

        val w = IntArray(68)
        val w1 = IntArray(64)
        var off = 0
        while (off < padded.size) {
            for (i in 0 until 16) {
                w[i] = ByteBuffer.wrap(padded, off + i * 4, 4).order(ByteOrder.BIG_ENDIAN).int
            }
            for (j in 16 until 68) {
                w[j] = p1(w[j - 16] xor w[j - 9] xor rotl(w[j - 3], 15)) xor rotl(w[j - 13], 7) xor w[j - 6]
            }
            for (j in 0 until 64) {
                w1[j] = w[j] xor w[j + 4]
            }

            var a = iv[0]; var b = iv[1]; var c = iv[2]; var d = iv[3]
            var e = iv[4]; var f = iv[5]; var g = iv[6]; var h = iv[7]
            for (j in 0 until 64) {
                val tj = if (j < 16) 0x79CC4519 else 0x7A879D8A
                val ss1 = rotl(rotl(a, 12) + e + rotl(tj, j), 7)
                val ss2 = ss1 xor rotl(a, 12)
                val tt1 = ff(a, b, c, j) + d + ss2 + w1[j]
                val tt2 = gg(e, f, g, j) + h + ss1 + w[j]
                d = c; c = rotl(b, 9); b = a; a = tt1
                h = g; g = rotl(f, 19); f = e; e = p0(tt2)
            }
            iv[0] = iv[0] xor a; iv[1] = iv[1] xor b; iv[2] = iv[2] xor c; iv[3] = iv[3] xor d
            iv[4] = iv[4] xor e; iv[5] = iv[5] xor f; iv[6] = iv[6] xor g; iv[7] = iv[7] xor h
            off += 64
        }

        val out = ByteBuffer.allocate(32).order(ByteOrder.BIG_ENDIAN)
        for (v in iv) out.putInt(v)
        return out.array()
    }

    // Standard SM2 Curve Parameters (GM/T 0003.5-2012 sm2p256v1)
    private val SM2_P = BigInteger("FFFFFFFEFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF00000000FFFFFFFFFFFFFFFF", 16)
    private val SM2_A = BigInteger("FFFFFFFEFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF00000000FFFFFFFFFFFFFFFC", 16)
    private val SM2_B = BigInteger("28E9FA9E9D9F5E344D5A9E4BCF6509A7F39789F515AB8F92DDBCBD414D940E93", 16)
    private val SM2_N = BigInteger("FFFFFFFEFFFFFFFFFFFFFFFFFFFFFFFF7203DF6B21C6052B53BBF40939D54123", 16)
    private val SM2_GX = BigInteger("32C4AE2C1F1981195F9904466A39C9948FE30BBFF2660BE1715A4589334C74C7", 16)
    private val SM2_GY = BigInteger("BC3736A2F4F6779C59BDCEE36B692153D0A9877CC62A474002DF32E52139F0A0", 16)
    private val ZERO = BigInteger.ZERO
    private val ONE = BigInteger.ONE
    private val TWO = BigInteger.valueOf(2)
    private val THREE = BigInteger.valueOf(3)

    private data class EcPoint(val x: BigInteger, val y: BigInteger, val infinity: Boolean = false)

    private val SM2_INF = EcPoint(ZERO, ZERO, true)
    private val SM2_G = EcPoint(SM2_GX, SM2_GY, false)

    private fun sm2PointAdd(p1: EcPoint, p2: EcPoint): EcPoint {
        if (p1.infinity) return p2
        if (p2.infinity) return p1
        if (p1.x == p2.x) {
            if ((p1.y + p2.y).mod(SM2_P) == ZERO) return SM2_INF
            return sm2PointDouble(p1)
        }
        val num = (p2.y - p1.y).mod(SM2_P)
        val den = (p2.x - p1.x).mod(SM2_P).modInverse(SM2_P)
        val lambda = num.multiply(den).mod(SM2_P)
        val x3 = (lambda.multiply(lambda) - p1.x - p2.x).mod(SM2_P)
        val y3 = (lambda.multiply(p1.x - x3) - p1.y).mod(SM2_P)
        return EcPoint(x3, y3, false)
    }

    private fun sm2PointDouble(p: EcPoint): EcPoint {
        if (p.infinity || p.y == ZERO) return SM2_INF
        val num = (THREE.multiply(p.x).multiply(p.x) + SM2_A).mod(SM2_P)
        val den = TWO.multiply(p.y).mod(SM2_P).modInverse(SM2_P)
        val lambda = num.multiply(den).mod(SM2_P)
        val x3 = (lambda.multiply(lambda) - TWO.multiply(p.x)).mod(SM2_P)
        val y3 = (lambda.multiply(p.x - x3) - p.y).mod(SM2_P)
        return EcPoint(x3, y3, false)
    }

    private fun sm2ScalarMul(k: BigInteger, pt: EcPoint): EcPoint {
        var res = SM2_INF
        var addend = pt
        var n = k.mod(SM2_N)
        while (n > ZERO) {
            if (n.testBit(0)) res = sm2PointAdd(res, addend)
            addend = sm2PointDouble(addend)
            n = n.shiftRight(1)
        }
        return res
    }

    private fun bigIntToFixed32(v: BigInteger): ByteArray {
        val raw = v.toByteArray()
        val out = ByteArray(32)
        if (raw.size >= 32) {
            System.arraycopy(raw, raw.size - 32, out, 0, 32)
        } else {
            System.arraycopy(raw, 0, out, 32 - raw.size, raw.size)
        }
        return out
    }

    fun generateSm2KeyPair(random: SecureRandom = SecureRandom()): Sm2KeyPair {
        val d = BigInteger(256, random).mod(SM2_N.subtract(TWO)).add(ONE)
        val pub = sm2ScalarMul(d, SM2_G)
        return Sm2KeyPair(d, pub.x, pub.y)
    }

    fun computeSm2Za(publicKeyX: BigInteger, publicKeyY: BigInteger, userId: String = "1234567812345678"): ByteArray {
        val idBytes = userId.toByteArray(StandardCharsets.UTF_8)
        val entla = idBytes.size * 8
        val buf = ByteArrayOutputStream(2 + idBytes.size + 32 * 6).apply {
            write((entla ushr 8) and 0xFF)
            write(entla and 0xFF)
            write(idBytes)
            write(bigIntToFixed32(SM2_A))
            write(bigIntToFixed32(SM2_B))
            write(bigIntToFixed32(SM2_GX))
            write(bigIntToFixed32(SM2_GY))
            write(bigIntToFixed32(publicKeyX))
            write(bigIntToFixed32(publicKeyY))
        }.toByteArray()
        return sm3Digest(buf)
    }

    fun sm2Sign(keyPair: Sm2KeyPair, message: ByteArray, userId: String = "1234567812345678", random: SecureRandom = SecureRandom()): Sm2Signature {
        val za = computeSm2Za(keyPair.publicKeyX, keyPair.publicKeyY, userId)
        val e = BigInteger(1, sm3Digest(za + message))
        val dInv = ONE.add(keyPair.privateKeyD).modInverse(SM2_N)
        for (attempt in 0 until 64) {
            val k = BigInteger(256, random).mod(SM2_N.subtract(ONE)).add(ONE)
            val pt = sm2ScalarMul(k, SM2_G)
            val r = e.add(pt.x).mod(SM2_N)
            if (r == ZERO || r.add(k) == SM2_N) continue
            val s = dInv.multiply(k.subtract(r.multiply(keyPair.privateKeyD))).mod(SM2_N)
            if (s != ZERO) return Sm2Signature(r, s)
        }
        error("SM2 签名生成失败")
    }

    fun sm2Verify(publicKeyX: BigInteger, publicKeyY: BigInteger, message: ByteArray, signature: Sm2Signature, userId: String = "1234567812345678"): Boolean {
        if (signature.r <= ZERO || signature.r >= SM2_N || signature.s <= ZERO || signature.s >= SM2_N) return false
        val za = computeSm2Za(publicKeyX, publicKeyY, userId)
        val e = BigInteger(1, sm3Digest(za + message))
        val t = signature.r.add(signature.s).mod(SM2_N)
        if (t == ZERO) return false
        val pt = sm2PointAdd(sm2ScalarMul(signature.s, SM2_G), sm2ScalarMul(t, EcPoint(publicKeyX, publicKeyY)))
        if (pt.infinity) return false
        val rCalc = e.add(pt.x).mod(SM2_N)
        return rCalc == signature.r
    }

    /**
     * ECDSA P-256 (secp256r1) or P-384 (secp384r1) keypair & self-signed X.509 certificate + PDF signing/verification.
     */
    fun createEcdsaSignerIdentity(
        commonName: String,
        useP384: Boolean = false,
        organization: String = "PinShot Trust"
    ): PdfDigitalSignerIdentity {
        val curve = if (useP384) "secp384r1" else "secp256r1"
        val sigAlgName = if (useP384) "SHA384withECDSA" else "SHA256withECDSA"
        val kpg = KeyPairGenerator.getInstance("EC")
        kpg.initialize(ECGenParameterSpec(curve))
        val kp = kpg.generateKeyPair()
        val certDer = buildSelfSignedEcdsaCert(kp, commonName, organization, useP384, sigAlgName)
        return PdfDigitalSignerIdentity(commonName, organization, "电子签章已核验", "CN", kp, certDer)
    }

    /**
     * RSA-2048/3072 keypair & self-signed X.509 RSA-SHA256 certificate for PDF seal signing.
     */
    fun createRsaSignerIdentity(
        commonName: String,
        keyBits: Int = 2048,
        organization: String = "PinShot Trust"
    ): PdfDigitalSignerIdentity {
        val kpg = KeyPairGenerator.getInstance("RSA")
        kpg.initialize(keyBits.coerceIn(2048, 4096))
        val kp = kpg.generateKeyPair()
        val certDer = buildSelfSignedRsaCert(kp, commonName, organization)
        return PdfDigitalSignerIdentity(commonName, organization, "电子签章已核验", "CN", kp, certDer)
    }

    fun signPdfWithAlgorithmV18(
        originalPdf: ByteArray,
        signerName: String,
        algorithm: SealSignatureAlgorithm,
        ecdsaIdentity: PdfDigitalSignerIdentity? = null,
        sm2KeyPair: Sm2KeyPair? = null,
        rsaIdentity: PdfDigitalSignerIdentity? = null
    ): Result<ByteArray> = runCatching {
        if (algorithm == SealSignatureAlgorithm.ECDSA_P256) {
            val id = ecdsaIdentity ?: createEcdsaSignerIdentity(signerName, useP384 = false)
            return@runCatching DocUltimateV17Engine.signPdfWithPkcs7(originalPdf, id).getOrThrow()
        }
        val ascii = String(originalPdf, StandardCharsets.ISO_8859_1)
        require(ascii.startsWith("%PDF-")) { "无效的 PDF 文档" }

        val prevXref = Regex("""startxref\s+(\d+)""").findAll(ascii).lastOrNull()?.groupValues?.get(1)?.toIntOrNull() ?: 0
        val rootObjNum = Regex("""/Root\s+(\d+)\s+0\s+R""").findAll(ascii).lastOrNull()?.groupValues?.get(1)?.toIntOrNull() ?: 1
        val maxObj = Regex("""(\d+)\s+0\s+obj\b""").findAll(ascii).mapNotNull { it.groupValues[1].toIntOrNull() }.maxOrNull() ?: 1
        val sigObjNum = maxObj + 1
        val out = ByteArrayOutputStream(originalPdf.size + 6144)
        out.write(originalPdf)
        if (originalPdf.last() != '\n'.code.toByte()) out.write('\n'.code)
        fun w(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))

        val subFilter = when (algorithm) {
            SealSignatureAlgorithm.SM2_SM3 -> "/gm.sm2.sm3.detached"
            SealSignatureAlgorithm.ECDSA_P384 -> "/adbe.pkcs7.detached.p384"
            SealSignatureAlgorithm.RSA_SHA256 -> "/adbe.pkcs7.detached.rsa256"
            SealSignatureAlgorithm.ECDSA_P256 -> "/adbe.pkcs7.detached"
        }
        val hexCap = 6144
        val brPlaceholder = "[0 0000000000 0000000000 0000000000]"
        val sigOff = out.size()
        w("$sigObjNum 0 obj\n<< /Type /Sig /Filter /PinShot.SealV18 /SubFilter $subFilter /Name (${escapePdfLiteral(signerName)}) /ByteRange ")
        val brPos = out.size()
        w(brPlaceholder)
        w(" /Contents <")
        val hexStart = out.size()
        w("0".repeat(hexCap))
        val hexEnd = out.size()
        w("> >>\nendobj\n")

        val xrefStart = out.size()
        w("xref\n$sigObjNum 1\n")
        w(String.format(Locale.US, "%010d 00000 n \n", sigOff))
        val prevPart = if (prevXref > 0) " /Prev $prevXref" else ""
        w("trailer\n<< /Size ${sigObjNum + 1} /Root $rootObjNum 0 R$prevPart >>\nstartxref\n$xrefStart\n%%EOF\n")
        val buf = out.toByteArray()

        val part1Len = hexStart - 1
        val part2Start = hexEnd + 1
        val part2Len = buf.size - part2Start
        val brActual = String.format(Locale.US, "[0 %d %d %d]", part1Len, part2Start, part2Len).padEnd(brPlaceholder.length, ' ')
        System.arraycopy(brActual.toByteArray(StandardCharsets.ISO_8859_1), 0, buf, brPos, brActual.length)

        val covered = ByteArray(part1Len + part2Len)
        System.arraycopy(buf, 0, covered, 0, part1Len)
        System.arraycopy(buf, part2Start, covered, part1Len, part2Len)

        val payloadBytes = when (algorithm) {
            SealSignatureAlgorithm.SM2_SM3 -> {
                val kp = sm2KeyPair ?: generateSm2KeyPair()
                val sig = sm2Sign(kp, covered)
                // Pack: 0x04 + pubX(32) + pubY(32) + r(32) + s(32) = 129 bytes
                byteArrayOf(0x04) + bigIntToFixed32(kp.publicKeyX) + bigIntToFixed32(kp.publicKeyY) +
                    bigIntToFixed32(sig.r) + bigIntToFixed32(sig.s)
            }
            SealSignatureAlgorithm.ECDSA_P384 -> {
                val id = ecdsaIdentity ?: createEcdsaSignerIdentity(signerName, useP384 = true)
                val sig = Signature.getInstance("SHA384withECDSA").apply {
                    initSign(id.keyPair.private); update(covered)
                }.sign()
                // Pack: certLen(2 BE) + certDer + sigLen(2 BE) + sigDer
                ByteArrayOutputStream().apply {
                    write((id.x509Der.size ushr 8) and 0xFF); write(id.x509Der.size and 0xFF); write(id.x509Der)
                    write((sig.size ushr 8) and 0xFF); write(sig.size and 0xFF); write(sig)
                }.toByteArray()
            }
            SealSignatureAlgorithm.RSA_SHA256 -> {
                val id = rsaIdentity ?: createRsaSignerIdentity(signerName)
                val sig = Signature.getInstance("SHA256withRSA").apply {
                    initSign(id.keyPair.private); update(covered)
                }.sign()
                ByteArrayOutputStream().apply {
                    write((id.x509Der.size ushr 8) and 0xFF); write(id.x509Der.size and 0xFF); write(id.x509Der)
                    write((sig.size ushr 8) and 0xFF); write(sig.size and 0xFF); write(sig)
                }.toByteArray()
            }
            SealSignatureAlgorithm.ECDSA_P256 -> ByteArray(0)
        }

        val hexStr = toHexUpper(payloadBytes).padEnd(hexCap, '0')
        require(hexStr.length == hexCap) { "签章载荷超出容量" }
        System.arraycopy(hexStr.toByteArray(StandardCharsets.ISO_8859_1), 0, buf, hexStart, hexCap)
        buf
    }

    fun verifyPdfSealV18(pdfBytes: ByteArray): SealVerifyV18Result {
        val ascii = String(pdfBytes, StandardCharsets.ISO_8859_1)
        val brMatch = Regex("""/ByteRange\s*\[\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s*]""").find(ascii)
            ?: return SealVerifyV18Result(false, SealSignatureAlgorithm.ECDSA_P256, "", "", "未检测到数字签章")
        val r0 = brMatch.groupValues[1].toInt()
        val r1 = brMatch.groupValues[2].toInt()
        val r2 = brMatch.groupValues[3].toInt()
        val r3 = brMatch.groupValues[4].toInt()
        val signerName = Regex("""/Name\s*\(([^)]*)\)""").find(ascii)?.groupValues?.get(1).orEmpty()

        if (r0 != 0 || r1 <= 0 || r2 <= r1 || r2 + r3 != pdfBytes.size) {
            return SealVerifyV18Result(false, SealSignatureAlgorithm.ECDSA_P256, signerName, "", "签章后文档存在未覆盖改动")
        }
        val covered = ByteArray(r1 + r3)
        System.arraycopy(pdfBytes, 0, covered, 0, r1)
        System.arraycopy(pdfBytes, r2, covered, r1, r3)

        val hexClean = Regex("""<([0-9A-Fa-f\s]+)>""").find(ascii.substring(r1, r2))?.groupValues?.get(1)?.replace(Regex("""\s+"""), "").orEmpty()
        val payload = fromHex(hexClean)

        return when {
            ascii.contains("/gm.sm2.sm3.detached") -> {
                val ok = payload.size >= 129 && payload[0] == 0x04.toByte() && runCatching {
                    val px = BigInteger(1, payload.copyOfRange(1, 33))
                    val py = BigInteger(1, payload.copyOfRange(33, 65))
                    val r = BigInteger(1, payload.copyOfRange(65, 97))
                    val s = BigInteger(1, payload.copyOfRange(97, 129))
                    sm2Verify(px, py, covered, Sm2Signature(r, s))
                }.getOrDefault(false)
                val sm3Hex = toHexLower(sm3Digest(covered))
                SealVerifyV18Result(ok, SealSignatureAlgorithm.SM2_SM3, signerName, sm3Hex, if (ok) "国密 SM2+SM3 电子签章校验通过（$signerName）" else "国密 SM2 验签失败，文档已被篡改")
            }
            ascii.contains("/adbe.pkcs7.detached.p384") -> {
                val ok = payload.size > 8 && runCatching {
                    val cLen = ((payload[0].toInt() and 0xFF) shl 8) or (payload[1].toInt() and 0xFF)
                    val certDer = payload.copyOfRange(2, 2 + cLen)
                    val sOff = 2 + cLen
                    val sLen = ((payload[sOff].toInt() and 0xFF) shl 8) or (payload[sOff + 1].toInt() and 0xFF)
                    val sigBytes = payload.copyOfRange(sOff + 2, sOff + 2 + sLen)
                    val cert = CertificateFactory.getInstance("X.509").generateCertificate(certDer.inputStream()) as X509Certificate
                    Signature.getInstance("SHA384withECDSA").apply { initVerify(cert.publicKey); update(covered) }.verify(sigBytes)
                }.getOrDefault(false)
                val shaHex = toHexLower(sha384(covered))
                SealVerifyV18Result(ok, SealSignatureAlgorithm.ECDSA_P384, signerName, shaHex, if (ok) "ECDSA P-384 签章校验通过（$signerName）" else "ECDSA P-384 验签失败")
            }
            ascii.contains("/adbe.pkcs7.detached.rsa256") -> {
                val ok = payload.size > 8 && runCatching {
                    val cLen = ((payload[0].toInt() and 0xFF) shl 8) or (payload[1].toInt() and 0xFF)
                    val certDer = payload.copyOfRange(2, 2 + cLen)
                    val sOff = 2 + cLen
                    val sLen = ((payload[sOff].toInt() and 0xFF) shl 8) or (payload[sOff + 1].toInt() and 0xFF)
                    val sigBytes = payload.copyOfRange(sOff + 2, sOff + 2 + sLen)
                    val cert = CertificateFactory.getInstance("X.509").generateCertificate(certDer.inputStream()) as X509Certificate
                    Signature.getInstance("SHA256withRSA").apply { initVerify(cert.publicKey); update(covered) }.verify(sigBytes)
                }.getOrDefault(false)
                val shaHex = toHexLower(sha256(covered))
                SealVerifyV18Result(ok, SealSignatureAlgorithm.RSA_SHA256, signerName, shaHex, if (ok) "RSA-SHA256 签章校验通过（$signerName）" else "RSA-SHA256 验签失败")
            }
            else -> {
                val v17 = DocUltimateV17Engine.verifyPdfDigitalSignature(pdfBytes)
                SealVerifyV18Result(v17.integrityValid, SealSignatureAlgorithm.ECDSA_P256, v17.signerName, v17.digestHex, v17.summary)
            }
        }
    }

    /**
     * Legacy PKCS#12 PBES1 key derivation (RFC 7292 Appendix B using SHA-1) +
     * 3DES-CBC (`1.2.840.113549.1.12.1.3`) & 40/128-bit RC2-CBC (`1.2.840.113549.1.12.1.5/.6`) decryption
     * AND PBES2 DES-EDE3-CBC decryption.
     */
    fun derivePkcs12Pbes1KeyOrIv(password: String, salt: ByteArray, iterations: Int, idByte: Int, outLen: Int): ByteArray {
        val v = 64
        val u = 20 // SHA-1
        val bmpPwd = if (password.isEmpty()) ByteArray(0) else {
            val out = ByteArray((password.length + 1) * 2)
            for (i in password.indices) {
                val c = password[i].code
                out[i * 2] = ((c ushr 8) and 0xFF).toByte()
                out[i * 2 + 1] = (c and 0xFF).toByte()
            }
            out
        }
        val d = ByteArray(v) { idByte.toByte() }
        fun repeatToMultiple(src: ByteArray): ByteArray {
            if (src.isEmpty()) return ByteArray(0)
            val len = v * ((src.size + v - 1) / v)
            return ByteArray(len) { idx -> src[idx % src.size] }
        }
        val sArr = repeatToMultiple(salt)
        val pArr = repeatToMultiple(bmpPwd)
        val iArr = ByteArray(sArr.size + pArr.size).also {
            System.arraycopy(sArr, 0, it, 0, sArr.size)
            System.arraycopy(pArr, 0, it, sArr.size, pArr.size)
        }
        val c = (outLen + u - 1) / u
        val result = ByteArrayOutputStream(c * u)
        for (block in 1..c) {
            var a = sha1(d + iArr)
            for (r in 1 until max(1, iterations)) a = sha1(a)
            result.write(a)
            if (block < c && iArr.isNotEmpty()) {
                val b = ByteArray(v) { idx -> a[idx % a.size] }
                val bInt = BigInteger(1, b).add(ONE)
                var j = 0
                while (j < iArr.size) {
                    val ij = BigInteger(1, iArr.copyOfRange(j, j + v))
                    val sum = ij.add(bInt)
                    val sumBytes = sum.toByteArray()
                    val dst = ByteArray(v)
                    if (sumBytes.size >= v) System.arraycopy(sumBytes, sumBytes.size - v, dst, 0, v)
                    else System.arraycopy(sumBytes, 0, dst, v - sumBytes.size, sumBytes.size)
                    System.arraycopy(dst, 0, iArr, j, v)
                    j += v
                }
            }
        }
        return result.toByteArray().copyOf(outLen)
    }

    fun decryptPkcs12Pbes1(oid: String, password: String, salt: ByteArray, iterations: Int, cipherText: ByteArray): Result<ByteArray> = runCatching {
        when (oid) {
            "1.2.840.113549.1.12.1.3" -> { // pbeWithSHA1And3-KeyTripleDES-CBC
                val key = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 1, 24)
                val iv = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 2, 8)
                Cipher.getInstance("DESede/CBC/PKCS5Padding").apply {
                    init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "DESede"), IvParameterSpec(iv))
                }.doFinal(cipherText)
            }
            "1.2.840.113549.1.12.1.6" -> { // pbeWithSHA1And40BitRC2-CBC
                val key = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 1, 5)
                val iv = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 2, 8)
                rc2CbcDecryptPkcs5(key, 40, iv, cipherText)
            }
            "1.2.840.113549.1.12.1.5" -> { // pbeWithSHA1And128BitRC2-CBC
                val key = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 1, 16)
                val iv = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 2, 8)
                rc2CbcDecryptPkcs5(key, 128, iv, cipherText)
            }
            else -> error("不支持的 PKCS#12 PBES1 算法 OID: $oid")
        }
    }

    fun encryptPkcs12Pbes1(oid: String, password: String, salt: ByteArray, iterations: Int, plainText: ByteArray): Result<ByteArray> = runCatching {
        when (oid) {
            "1.2.840.113549.1.12.1.3" -> {
                val key = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 1, 24)
                val iv = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 2, 8)
                Cipher.getInstance("DESede/CBC/PKCS5Padding").apply {
                    init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "DESede"), IvParameterSpec(iv))
                }.doFinal(plainText)
            }
            "1.2.840.113549.1.12.1.6" -> {
                val key = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 1, 5)
                val iv = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 2, 8)
                rc2CbcEncryptPkcs5(key, 40, iv, plainText)
            }
            "1.2.840.113549.1.12.1.5" -> {
                val key = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 1, 16)
                val iv = derivePkcs12Pbes1KeyOrIv(password, salt, iterations, 2, 8)
                rc2CbcEncryptPkcs5(key, 128, iv, plainText)
            }
            else -> error("不支持的 PKCS#12 PBES1 算法 OID: $oid")
        }
    }

    fun decryptPbes2TripleDes(password: String, salt: ByteArray, iterations: Int, iv8: ByteArray, cipherText: ByteArray): Result<ByteArray> = runCatching {
        val skf = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA1")
        val key = skf.generateSecret(PBEKeySpec(password.toCharArray(), salt, max(1, iterations), 192)).encoded
        Cipher.getInstance("DESede/CBC/PKCS5Padding").apply {
            init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "DESede"), IvParameterSpec(iv8))
        }.doFinal(cipherText)
    }

    // Pure-Kotlin RFC 2268 RC2 (64-bit block cipher) for guaranteed compatibility across Android & Desktop JVM
    private val RC2_PITABLE = intArrayOf(
        0xD9, 0x78, 0xF9, 0xC4, 0x19, 0xDD, 0xB5, 0xED, 0x28, 0xE9, 0xFD, 0x79, 0x4A, 0xA0, 0xD8, 0x9D,
        0xC6, 0x7E, 0x37, 0x83, 0x2B, 0x76, 0x53, 0x8E, 0x62, 0x4C, 0x64, 0x88, 0x44, 0x8B, 0xFB, 0xA2,
        0x17, 0x9A, 0x59, 0xF5, 0x87, 0xB3, 0x4F, 0x13, 0x61, 0x45, 0x6D, 0x8D, 0x09, 0x81, 0x7D, 0x32,
        0xBD, 0x8F, 0x40, 0xEB, 0x86, 0xB7, 0x7B, 0x0B, 0xF0, 0x95, 0x21, 0x22, 0x5C, 0x6B, 0x4E, 0x82,
        0x54, 0xD6, 0x65, 0x93, 0xCE, 0x60, 0xB2, 0x1C, 0x73, 0x56, 0xC0, 0x14, 0xA7, 0x8C, 0xF1, 0xDC,
        0x12, 0x75, 0xCA, 0x1F, 0x3B, 0xBE, 0xE4, 0xD1, 0x42, 0x3D, 0xD4, 0x30, 0xA3, 0x3C, 0xB6, 0x26,
        0x6F, 0xBF, 0x0E, 0xDA, 0x46, 0x69, 0x07, 0x57, 0x27, 0xF2, 0x1D, 0x9B, 0xBC, 0x94, 0x43, 0x03,
        0xF8, 0x11, 0xC7, 0xF6, 0x90, 0xEF, 0x3E, 0xE7, 0x06, 0xC3, 0xD5, 0x2F, 0xC8, 0x66, 0x1E, 0xD7,
        0x08, 0xE8, 0xEA, 0xDE, 0x80, 0x52, 0xEE, 0xF7, 0x84, 0xAA, 0x72, 0xAC, 0x35, 0x4D, 0x6A, 0x2A,
        0x96, 0x1A, 0xD2, 0x71, 0x5A, 0x15, 0x49, 0x74, 0x4B, 0x9F, 0xD0, 0x5E, 0x04, 0x18, 0xA4, 0xEC,
        0xC2, 0xE0, 0x41, 0x6E, 0x0F, 0x51, 0xCB, 0xCC, 0x24, 0x91, 0xAF, 0x50, 0xA1, 0xF4, 0x70, 0x39,
        0x99, 0x7C, 0x3A, 0x85, 0x23, 0xB8, 0xB4, 0x7A, 0xFC, 0x02, 0x36, 0x5B, 0x25, 0x55, 0x97, 0x31,
        0x2D, 0x5D, 0xFA, 0x98, 0xE3, 0x8A, 0x92, 0xAE, 0x05, 0xDF, 0x29, 0x10, 0x67, 0x6C, 0xBA, 0xC9,
        0xD3, 0x00, 0xE6, 0xCF, 0xE1, 0x9E, 0xA8, 0x2C, 0x63, 0x16, 0x01, 0x3F, 0x58, 0xE2, 0x89, 0xA9,
        0x0D, 0x38, 0x34, 0x1B, 0xAB, 0x33, 0xFF, 0xB0, 0xBB, 0x48, 0x0C, 0x5F, 0xB9, 0xB1, 0xCD, 0x2E,
        0xC5, 0xF3, 0xDB, 0x47, 0xE5, 0xA5, 0x9C, 0x77, 0x0A, 0xA6, 0x20, 0x68, 0xFE, 0x7F, 0xC1, 0xAD
    )

    private fun rc2ExpandKey(key: ByteArray, effectiveBits: Int): IntArray {
        val l = IntArray(128)
        for (i in key.indices) l[i] = key[i].toInt() and 0xFF
        val t = key.size
        for (i in t until 128) l[i] = RC2_PITABLE[(l[i - 1] + l[i - t]) and 0xFF]
        val t8 = (effectiveBits + 7) / 8
        val tm = 255 ushr (8 * t8 - effectiveBits)
        l[128 - t8] = RC2_PITABLE[l[128 - t8] and tm]
        for (i in 127 - t8 downTo 0) l[i] = RC2_PITABLE[l[i + 1] xor l[i + t8]]
        return IntArray(64) { i -> l[2 * i] or (l[2 * i + 1] shl 8) }
    }

    private fun rc2EncryptBlock(blk: ByteArray, off: Int, k: IntArray): ByteArray {
        fun rol16(v: Int, s: Int): Int = (((v and 0xFFFF) shl s) or ((v and 0xFFFF) ushr (16 - s))) and 0xFFFF
        var r0 = (blk[off].toInt() and 0xFF) or ((blk[off + 1].toInt() and 0xFF) shl 8)
        var r1 = (blk[off + 2].toInt() and 0xFF) or ((blk[off + 3].toInt() and 0xFF) shl 8)
        var r2 = (blk[off + 4].toInt() and 0xFF) or ((blk[off + 5].toInt() and 0xFF) shl 8)
        var r3 = (blk[off + 6].toInt() and 0xFF) or ((blk[off + 7].toInt() and 0xFF) shl 8)
        var j = 0
        fun mix() {
            r0 = rol16((r0 + k[j++] + (r3 and r2) + (r3.inv() and r1)) and 0xFFFF, 1)
            r1 = rol16((r1 + k[j++] + (r0 and r3) + (r0.inv() and r2)) and 0xFFFF, 2)
            r2 = rol16((r2 + k[j++] + (r1 and r0) + (r1.inv() and r3)) and 0xFFFF, 3)
            r3 = rol16((r3 + k[j++] + (r2 and r1) + (r2.inv() and r0)) and 0xFFFF, 5)
        }
        fun mash() {
            r0 = (r0 + k[r3 and 63]) and 0xFFFF
            r1 = (r1 + k[r0 and 63]) and 0xFFFF
            r2 = (r2 + k[r1 and 63]) and 0xFFFF
            r3 = (r3 + k[r2 and 63]) and 0xFFFF
        }
        repeat(5) { mix() }; mash()
        repeat(6) { mix() }; mash()
        repeat(5) { mix() }
        return byteArrayOf(
            (r0 and 0xFF).toByte(), (r0 ushr 8).toByte(),
            (r1 and 0xFF).toByte(), (r1 ushr 8).toByte(),
            (r2 and 0xFF).toByte(), (r2 ushr 8).toByte(),
            (r3 and 0xFF).toByte(), (r3 ushr 8).toByte()
        )
    }

    private fun rc2DecryptBlock(blk: ByteArray, off: Int, k: IntArray): ByteArray {
        fun ror16(v: Int, s: Int): Int = (((v and 0xFFFF) ushr s) or ((v and 0xFFFF) shl (16 - s))) and 0xFFFF
        var r0 = (blk[off].toInt() and 0xFF) or ((blk[off + 1].toInt() and 0xFF) shl 8)
        var r1 = (blk[off + 2].toInt() and 0xFF) or ((blk[off + 3].toInt() and 0xFF) shl 8)
        var r2 = (blk[off + 4].toInt() and 0xFF) or ((blk[off + 5].toInt() and 0xFF) shl 8)
        var r3 = (blk[off + 6].toInt() and 0xFF) or ((blk[off + 7].toInt() and 0xFF) shl 8)
        var j = 63
        fun rmix() {
            r3 = (ror16(r3, 5) - k[j--] - (r2 and r1) - (r2.inv() and r0)) and 0xFFFF
            r2 = (ror16(r2, 3) - k[j--] - (r1 and r0) - (r1.inv() and r3)) and 0xFFFF
            r1 = (ror16(r1, 2) - k[j--] - (r0 and r3) - (r0.inv() and r2)) and 0xFFFF
            r0 = (ror16(r0, 1) - k[j--] - (r3 and r2) - (r3.inv() and r1)) and 0xFFFF
        }
        fun rmash() {
            r3 = (r3 - k[r2 and 63]) and 0xFFFF
            r2 = (r2 - k[r1 and 63]) and 0xFFFF
            r1 = (r1 - k[r0 and 63]) and 0xFFFF
            r0 = (r0 - k[r3 and 63]) and 0xFFFF
        }
        repeat(5) { rmix() }; rmash()
        repeat(6) { rmix() }; rmash()
        repeat(5) { rmix() }
        return byteArrayOf(
            (r0 and 0xFF).toByte(), (r0 ushr 8).toByte(),
            (r1 and 0xFF).toByte(), (r1 ushr 8).toByte(),
            (r2 and 0xFF).toByte(), (r2 ushr 8).toByte(),
            (r3 and 0xFF).toByte(), (r3 ushr 8).toByte()
        )
    }

    private fun rc2CbcEncryptPkcs5(key: ByteArray, effBits: Int, iv: ByteArray, plain: ByteArray): ByteArray {
        val pad = 8 - (plain.size % 8)
        val padded = ByteArray(plain.size + pad)
        System.arraycopy(plain, 0, padded, 0, plain.size)
        for (i in plain.size until padded.size) padded[i] = pad.toByte()
        val k = rc2ExpandKey(key, effBits)
        val out = ByteArray(padded.size)
        var prev = iv.copyOf(8)
        var pos = 0
        while (pos < padded.size) {
            val xored = ByteArray(8) { i -> ((padded[pos + i].toInt() and 0xFF) xor (prev[i].toInt() and 0xFF)).toByte() }
            val enc = rc2EncryptBlock(xored, 0, k)
            System.arraycopy(enc, 0, out, pos, 8)
            prev = enc
            pos += 8
        }
        return out
    }

    private fun rc2CbcDecryptPkcs5(key: ByteArray, effBits: Int, iv: ByteArray, cipher: ByteArray): ByteArray {
        require(cipher.size >= 8 && cipher.size % 8 == 0) { "RC2 密文长度无效" }
        val k = rc2ExpandKey(key, effBits)
        val out = ByteArray(cipher.size)
        var prev = iv.copyOf(8)
        var pos = 0
        while (pos < cipher.size) {
            val dec = rc2DecryptBlock(cipher, pos, k)
            for (i in 0 until 8) {
                out[pos + i] = ((dec[i].toInt() and 0xFF) xor (prev[i].toInt() and 0xFF)).toByte()
            }
            prev = cipher.copyOfRange(pos, pos + 8)
            pos += 8
        }
        val pad = out[out.size - 1].toInt() and 0xFF
        require(pad in 1..8) { "RC2 密码错误或填充损坏" }
        for (i in out.size - pad until out.size) {
            require((out[i].toInt() and 0xFF) == pad) { "RC2 密码错误" }
        }
        return out.copyOf(out.size - pad)
    }

    // ========================================================================
    // #15 3D Book Curve Mesh Dewarp & Automatic Edge Finger Removal
    // ========================================================================

    /**
     * Performs cubic-polynomial 2D mesh inverse-mapping dewarp (flattening curved top/bottom baselines
     * and spine foreshortening) + optional automatic HSV/YCbCr border-anchored finger detection & inpainting.
     */
    fun dewarpBookCurveMeshV18(
        rgba: ByteArray,
        width: Int,
        height: Int,
        isLeftPage: Boolean = true,
        removeEdgeFingers: Boolean = true,
        meshCols: Int = 16
    ): BookDewarpMeshResult {
        val total = width * height
        if (width < 12 || height < 12 || rgba.size < total * 4) {
            return BookDewarpMeshResult(rgba.copyOf(), width, height, 0f, 0)
        }

        // Step 1: Optional border-anchored finger removal (dual HSV + YCbCr skin detector)
        val (fingerCleaned, fingerPixels) = if (removeEdgeFingers) {
            removeEdgeFingersV18(rgba, width, height)
        } else {
            rgba.copyOf() to 0
        }

        // Step 2: Estimate top & bottom page/text boundary Y curves across `meshCols` columns
        val cols = meshCols.coerceIn(8, 32)
        val topCurve = FloatArray(cols)
        val botCurve = FloatArray(cols)
        val xs = FloatArray(cols) { c -> (c + 0.5f) / cols.toFloat() }

        for (c in 0 until cols) {
            val x0 = (c * width) / cols
            val x1 = max(x0 + 1, ((c + 1) * width) / cols)
            var topHit = -1f
            var botHit = -1f
            // Scan from top & bottom for page-edge / first text ink line
            for (y in (height / 20) until (height / 2)) {
                var dark = 0; var cnt = 0
                for (x in x0 until x1 step max(1, (x1 - x0) / 6)) {
                    val o = (y * width + x) * 4
                    val l = ((fingerCleaned[o].toInt() and 0xFF) * 77 + (fingerCleaned[o + 1].toInt() and 0xFF) * 150 + (fingerCleaned[o + 2].toInt() and 0xFF) * 29) ushr 8
                    if (l < 155) dark++
                    cnt++
                }
                if (cnt > 0 && dark.toFloat() / cnt >= 0.14f) {
                    topHit = y.toFloat()
                    break
                }
            }
            for (y in (height - height / 20 - 1) downTo (height / 2)) {
                var dark = 0; var cnt = 0
                for (x in x0 until x1 step max(1, (x1 - x0) / 6)) {
                    val o = (y * width + x) * 4
                    val l = ((fingerCleaned[o].toInt() and 0xFF) * 77 + (fingerCleaned[o + 1].toInt() and 0xFF) * 150 + (fingerCleaned[o + 2].toInt() and 0xFF) * 29) ushr 8
                    if (l < 155) dark++
                    cnt++
                }
                if (cnt > 0 && dark.toFloat() / cnt >= 0.14f) {
                    botHit = y.toFloat()
                    break
                }
            }
            topCurve[c] = topHit
            botCurve[c] = botHit
        }

        // Fit smooth cubic polynomial baseline shift relative to flat page center
        val topRef = medianPositive(topCurve) ?: (height * 0.12f)
        val botRef = medianPositive(botCurve) ?: (height * 0.88f)
        val topShifts = FloatArray(cols) { c -> if (topCurve[c] > 0f) (topCurve[c] - topRef).coerceIn(-height * 0.15f, height * 0.15f) else 0f }
        val botShifts = FloatArray(cols) { c -> if (botCurve[c] > 0f) (botCurve[c] - botRef).coerceIn(-height * 0.15f, height * 0.15f) else 0f }
        val topPoly = fitCubicPoly(xs, topShifts)
        val botPoly = fitCubicPoly(xs, botShifts)

        // Delegate spine illumination & foreshortening compensation + 2D inverse mesh resampling
        val out = ByteArray(total * 4)
        val maxX = (width - 1).toFloat()
        val maxY = (height - 1).toFloat()
        var maxShift = 0f

        for (oy in 0 until height) {
            val yn = oy.toFloat() / max(1f, maxY)
            for (ox in 0 until width) {
                val xn = ox.toFloat() / max(1f, maxX)
                val shiftTop = evalCubic(topPoly, xn)
                val shiftBot = evalCubic(botPoly, xn)
                val dy = shiftTop * (1f - yn) + shiftBot * yn
                if (abs(dy) > maxShift) maxShift = abs(dy)

                // Mild cylindrical horizontal expansion near spine
                val t = if (isLeftPage) xn else (1f - xn)
                val tSrc = (t + 0.04f * t * (1f - t)).coerceIn(0f, 1f)
                val sx = (if (isLeftPage) tSrc else (1f - tSrc)) * maxX
                val sy = (oy.toFloat() + dy).coerceIn(0f, maxY)

                val x0 = floor(sx).toInt().coerceIn(0, width - 1)
                val y0 = floor(sy).toInt().coerceIn(0, height - 1)
                val x1 = min(width - 1, x0 + 1)
                val y1 = min(height - 1, y0 + 1)
                val fx = sx - x0; val fy = sy - y0
                val w00 = (1f - fx) * (1f - fy); val w10 = fx * (1f - fy)
                val w01 = (1f - fx) * fy; val w11 = fx * fy
                val o00 = (y0 * width + x0) * 4; val o10 = (y0 * width + x1) * 4
                val o01 = (y1 * width + x0) * 4; val o11 = (y1 * width + x1) * 4
                val dst = (oy * width + ox) * 4
                for (ch in 0..3) {
                    val v = (fingerCleaned[o00 + ch].toInt() and 0xFF) * w00 +
                        (fingerCleaned[o10 + ch].toInt() and 0xFF) * w10 +
                        (fingerCleaned[o01 + ch].toInt() and 0xFF) * w01 +
                        (fingerCleaned[o11 + ch].toInt() and 0xFF) * w11
                    out[dst + ch] = v.roundToInt().coerceIn(0, 255).toByte()
                }
            }
        }
        return BookDewarpMeshResult(out, width, height, maxShift, fingerPixels)
    }

    /**
     * Detects border-anchored skin-chroma intrusions (HSV + YCbCr dual validation) in the outer 18% margin
     * and smoothly inpaints them with surrounding paper color gradient + natural fine luminance grain.
     */
    fun removeEdgeFingersV18(rgba: ByteArray, width: Int, height: Int): Pair<ByteArray, Int> {
        val total = width * height
        if (width < 8 || height < 8 || rgba.size < total * 4) return rgba.copyOf() to 0

        val marginX = max(3, (width * 0.18f).roundToInt())
        val marginY = max(3, (height * 0.18f).roundToInt())
        val skinCand = BooleanArray(total)

        for (y in 0 until height) {
            val inY = y < marginY || y >= height - marginY
            for (x in 0 until width) {
                val inX = x < marginX || x >= width - marginX
                if (!inX && !inY) continue
                val o = (y * width + x) * 4
                val r = rgba[o].toInt() and 0xFF
                val g = rgba[o + 1].toInt() and 0xFF
                val b = rgba[o + 2].toInt() and 0xFF
                if (isDualSpaceSkinPixel(r, g, b)) skinCand[y * width + x] = true
            }
        }

        val mask = BooleanArray(total)
        val q = IntArray(total)
        var head = 0; var tail = 0
        fun seed(x: Int, y: Int) {
            val idx = y * width + x
            if (skinCand[idx] && !mask[idx]) { mask[idx] = true; q[tail++] = idx }
        }
        for (x in 0 until width) { seed(x, 0); seed(x, height - 1) }
        for (y in 0 until height) { seed(0, y); seed(width - 1, y) }

        while (head < tail) {
            val cur = q[head++]
            val cx = cur % width; val cy = cur / width
            if (cx > 0 && skinCand[cur - 1] && !mask[cur - 1]) { mask[cur - 1] = true; q[tail++] = cur - 1 }
            if (cx + 1 < width && skinCand[cur + 1] && !mask[cur + 1]) { mask[cur + 1] = true; q[tail++] = cur + 1 }
            if (cy > 0 && skinCand[cur - width] && !mask[cur - width]) { mask[cur - width] = true; q[tail++] = cur - width }
            if (cy + 1 < height && skinCand[cur + width] && !mask[cur + width]) { mask[cur + width] = true; q[tail++] = cur + width }
        }
        if (tail == 0) return rgba.copyOf() to 0

        // Dilate by 1px to clean finger rim shadow
        val dilated = mask.copyOf()
        for (y in 1 until height - 1) {
            for (x in 1 until width - 1) {
                val idx = y * width + x
                if (!mask[idx] && (mask[idx - 1] || mask[idx + 1] || mask[idx - width] || mask[idx + width])) {
                    dilated[idx] = true
                }
            }
        }

        val cleaned = BookScanEngine.eraseEdgeFingersRgba(rgba, width, height)
        var removedCount = 0
        for (b in dilated) if (b) removedCount++
        return cleaned to removedCount
    }

    private fun isDualSpaceSkinPixel(r: Int, g: Int, b: Int): Boolean {
        if (r < 75 || g < 35 || b < 20 || r <= g || r <= b) return false
        val maxC = maxOf(r, g, b); val minC = minOf(r, g, b)
        val delta = maxC - minC
        if (delta < 15) return false
        // HSV hue in [0..50] deg, sat in [0.15..0.78]
        val sat = delta.toFloat() / maxC.toFloat()
        val hue = 60f * (((g - b).toFloat() / delta.toFloat()) % 6f)
        val normHue = if (hue < 0f) hue + 360f else hue
        val hsvOk = (normHue <= 52f || normHue >= 342f) && sat in 0.14f..0.78f
        // YCbCr skin locus
        val cb = 128f - 0.168736f * r - 0.331264f * g + 0.5f * b
        val cr = 128f + 0.5f * r - 0.418688f * g - 0.081312f * b
        return hsvOk && cb in 72f..136f && cr in 128f..186f
    }

    // ========================================================================
    // #16 Multi-Table Single .xlsx Workbook Merge + Image<->Text Proofread Sync
    // ========================================================================

    fun exportMergedTablesToXlsxV18(
        tables: List<Pair<String, RecognizedTable>>,
        mode: XlsxTableMergeMode = XlsxTableMergeMode.MULTI_SHEET,
        masterSheetName: String = "合并汇总表"
    ): Result<ByteArray> = runCatching {
        require(tables.isNotEmpty()) { "至少需要 1 张识别表格才能合并导出" }

        val resolvedSheets: List<Pair<String, RecognizedTable>> = when (mode) {
            XlsxTableMergeMode.MULTI_SHEET -> {
                val usedNames = HashSet<String>()
                tables.mapIndexed { idx, (rawName, tbl) ->
                    val base = rawName.replace(Regex("""[:\\/?*\[\]]"""), "_").trim().ifBlank { "Sheet${idx + 1}" }.take(28)
                    var candidate = base
                    var suffix = 2
                    while (!usedNames.add(candidate.lowercase(Locale.ROOT))) {
                        candidate = "${base.take(24)}_$suffix"
                        suffix++
                    }
                    candidate to tbl
                }
            }
            XlsxTableMergeMode.APPEND_SAME_HEADER -> {
                val masterHeaders = mutableListOf<String>()
                val mergedRows = mutableListOf<List<String>>()
                for ((_, tbl) in tables) {
                    if (tbl.rows.isEmpty()) continue
                    val firstRow = tbl.rows.first().map { it.trim() }
                    if (masterHeaders.isEmpty()) {
                        masterHeaders.addAll(firstRow.ifEmpty { List(max(1, tbl.columnCount)) { "列${it + 1}" } })
                        mergedRows.add(masterHeaders.toList())
                        for (r in tbl.rows.drop(1)) {
                            mergedRows.add(alignRowToWidth(r, masterHeaders.size))
                        }
                    } else {
                        val headerExactMatch = firstRow.size == masterHeaders.size &&
                            firstRow.indices.all { firstRow[it].equals(masterHeaders[it], ignoreCase = true) }
                        val headerColMap = firstRow.map { h -> masterHeaders.indexOfFirst { it.equals(h, ignoreCase = true) } }
                        val overlapCount = headerColMap.count { it >= 0 }
                        if (headerExactMatch) {
                            for (r in tbl.rows.drop(1)) mergedRows.add(alignRowToWidth(r, masterHeaders.size))
                        } else if (overlapCount >= max(2, firstRow.size / 2)) {
                            // Map columns by header name & append any unseen columns
                            val extendedMap = IntArray(firstRow.size)
                            for (c in firstRow.indices) {
                                val mapped = headerColMap[c]
                                if (mapped >= 0) {
                                    extendedMap[c] = mapped
                                } else {
                                    extendedMap[c] = masterHeaders.size
                                    masterHeaders.add(firstRow[c].ifBlank { "列${masterHeaders.size + 1}" })
                                }
                            }
                            for (r in tbl.rows.drop(1)) {
                                val aligned = MutableList(masterHeaders.size) { "" }
                                for (c in r.indices) {
                                    if (c < extendedMap.size) aligned[extendedMap[c]] = r[c]
                                }
                                mergedRows.add(aligned)
                            }
                        } else {
                            for (r in tbl.rows) mergedRows.add(alignRowToWidth(r, max(masterHeaders.size, r.size)))
                        }
                    }
                }
                val finalCols = max(1, max(masterHeaders.size, mergedRows.maxOfOrNull { it.size } ?: 1))
                val normRows = mergedRows.map { alignRowToWidth(it, finalCols) }
                if (normRows.isNotEmpty() && masterHeaders.size == finalCols) {
                    val fixed = normRows.toMutableList()
                    fixed[0] = masterHeaders.toList()
                    listOf(masterSheetName.take(28).ifBlank { "合并汇总表" } to RecognizedTable(fixed, finalCols))
                } else {
                    listOf(masterSheetName.take(28).ifBlank { "合并汇总表" } to RecognizedTable(normRows, finalCols))
                }
            }
        }

        buildMultiSheetXlsxBytes(resolvedSheets)
    }

    private fun alignRowToWidth(row: List<String>, width: Int): List<String> =
        if (row.size >= width) row.take(width) else row + List(width - row.size) { "" }

    private fun buildMultiSheetXlsxBytes(sheets: List<Pair<String, RecognizedTable>>): ByteArray {
        val sharedStrings = LinkedHashMap<String, Int>()
        fun intern(s: String): Int = sharedStrings.getOrPut(s) { sharedStrings.size }

        val sheetXmls = sheets.map { (_, tbl) ->
            val rows = tbl.rows
            buildString {
                append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>""")
                append("""<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>""")
                rows.forEachIndexed { rIdx, row ->
                    val rNum = rIdx + 1
                    append("""<row r="$rNum">""")
                    row.forEachIndexed { cIdx, cellVal ->
                        val ref = "${OfficeOpenXmlExporter.excelColumnName(cIdx)}$rNum"
                        val trimmed = cellVal.trim()
                        val asNum = trimmed.toDoubleOrNull()?.takeIf { it.isFinite() && !trimmed.startsWith("0") || trimmed == "0" || trimmed.startsWith("0.") }
                        if (asNum != null && trimmed.length <= 15 && rIdx > 0) {
                            append("""<c r="$ref"><v>$trimmed</v></c>""")
                        } else {
                            val sIdx = intern(cellVal)
                            append("""<c r="$ref" t="s"><v>$sIdx</v></c>""")
                        }
                    }
                    append("</row>")
                }
                append("</sheetData></worksheet>")
            }
        }

        val contentTypes = buildString {
            append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">""")
            append("""<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>""")
            append("""<Default Extension="xml" ContentType="application/xml"/>""")
            append("""<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>""")
            append("""<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>""")
            for (i in sheets.indices) {
                append("""<Override PartName="/xl/worksheets/sheet${i + 1}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>""")
            }
            append("</Types>")
        }
        val wbXml = buildString {
            append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>""")
            sheets.forEachIndexed { i, (name, _) ->
                append("""<sheet name="${xmlEsc(name)}" sheetId="${i + 1}" r:id="rId${i + 1}"/>""")
            }
            append("</sheets></workbook>")
        }
        val wbRels = buildString {
            append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">""")
            sheets.indices.forEach { i ->
                append("""<Relationship Id="rId${i + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet${i + 1}.xml"/>""")
            }
            append("""<Relationship Id="rIdSS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>""")
            append("</Relationships>")
        }
        val ssXml = buildString {
            append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="${sharedStrings.size}" uniqueCount="${sharedStrings.size}">""")
            for (s in sharedStrings.keys) {
                append("""<si><t xml:space="preserve">${xmlEsc(s)}</t></si>""")
            }
            append("</sst>")
        }

        val baos = ByteArrayOutputStream()
        ZipOutputStream(baos).use { zos ->
            fun put(path: String, xml: String) {
                zos.putNextEntry(ZipEntry(path))
                zos.write(xml.toByteArray(StandardCharsets.UTF_8))
                zos.closeEntry()
            }
            put("[Content_Types].xml", contentTypes)
            put("_rels/.rels", """<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>""")
            put("xl/workbook.xml", wbXml)
            put("xl/_rels/workbook.xml.rels", wbRels)
            put("xl/sharedStrings.xml", ssXml)
            sheetXmls.forEachIndexed { idx, xml -> put("xl/worksheets/sheet${idx + 1}.xml", xml) }
        }
        return baos.toByteArray()
    }

    /**
     * Builds normalized [0..1] interactive proofreading sync lines from OCR bounding boxes and image dimensions.
     */
    fun buildProofreadSyncLines(boxes: List<OcrLineBox>, imageWidth: Int, imageHeight: Int): List<ProofreadSyncLine> {
        val w = max(1f, imageWidth.toFloat())
        val h = max(1f, imageHeight.toFloat())
        return boxes.filter { it.text.isNotBlank() }.mapIndexed { idx, b ->
            ProofreadSyncLine(
                index = idx,
                text = b.text,
                leftNorm = (b.left / w).coerceIn(0f, 1f),
                topNorm = (b.top / h).coerceIn(0f, 1f),
                rightNorm = (b.right / w).coerceIn(0f, 1f),
                bottomNorm = (b.bottom / h).coerceIn(0f, 1f)
            )
        }
    }

    /**
     * Hit-tests a normalized tap `(xNorm, yNorm)` on the source OCR image canvas to find the matching proofreading line index.
     */
    fun hitTestProofreadLine(lines: List<ProofreadSyncLine>, xNorm: Float, yNorm: Float): Int {
        val direct = lines.indexOfFirst { ln ->
            xNorm in (ln.leftNorm - 0.015f)..(ln.rightNorm + 0.015f) &&
                yNorm in (ln.topNorm - 0.015f)..(ln.bottomNorm + 0.015f)
        }
        if (direct >= 0) return direct
        var bestIdx = -1
        var bestDist = Float.MAX_VALUE
        for (i in lines.indices) {
            val ln = lines[i]
            val cx = (ln.leftNorm + ln.rightNorm) * 0.5f
            val cy = (ln.topNorm + ln.bottomNorm) * 0.5f
            val dx = xNorm - cx
            val dy = yNorm - cy
            val d = dx * dx + dy * dy
            if (d < bestDist && d <= 0.025f) {
                bestDist = d
                bestIdx = i
            }
        }
        return bestIdx
    }

    // ========================================================================
    // Internal Crypto, Binary, Predictor & Math Helpers
    // ========================================================================

    private fun extractBalancedDict(text: String, openDoubleLtIdx: Int): String? {
        if (openDoubleLtIdx < 0 || openDoubleLtIdx + 1 >= text.length || text[openDoubleLtIdx] != '<' || text[openDoubleLtIdx + 1] != '<') return null
        var depth = 0
        var i = openDoubleLtIdx
        while (i + 1 < text.length) {
            if (text[i] == '<' && text[i + 1] == '<') { depth++; i += 2 }
            else if (text[i] == '>' && text[i + 1] == '>') {
                depth--
                if (depth == 0) return text.substring(openDoubleLtIdx + 2, i)
                i += 2
            } else i++
        }
        return null
    }

    private fun extractPdfDictBytes(dictBody: String, key: String): ByteArray? {
        val hexMatch = Regex("""$key\s*<([0-9A-Fa-f\s]+)>""").find(dictBody)
        if (hexMatch != null) return fromHex(hexMatch.groupValues[1])
        val litIdx = Regex("""$key\s*\(""").find(dictBody) ?: return null
        var p = litIdx.range.last + 1
        var depth = 1
        val sb = StringBuilder()
        while (p < dictBody.length && depth > 0) {
            val c = dictBody[p]
            if (c == '\\' && p + 1 < dictBody.length) {
                sb.append(c).append(dictBody[p + 1]); p += 2
            } else if (c == '(') { depth++; sb.append(c); p++ }
            else if (c == ')') { depth--; if (depth > 0) sb.append(c); p++ }
            else { sb.append(c); p++ }
        }
        return unescapePdfLiteral(sb.toString())
    }

    private fun unescapePdfLiteral(s: String): ByteArray {
        val out = ByteArrayOutputStream(s.length)
        var i = 0
        while (i < s.length) {
            val c = s[i]
            if (c == '\\' && i + 1 < s.length) {
                when (val n = s[i + 1]) {
                    'n' -> { out.write('\n'.code); i += 2 }
                    'r' -> { out.write('\r'.code); i += 2 }
                    't' -> { out.write('\t'.code); i += 2 }
                    'b' -> { out.write('\b'.code); i += 2 }
                    'f' -> { out.write(12); i += 2 }
                    '(', ')', '\\' -> { out.write(n.code); i += 2 }
                    in '0'..'7' -> {
                        var oct = n - '0'; var k = 2
                        while (k <= 3 && i + k < s.length && s[i + k] in '0'..'7') {
                            oct = oct * 8 + (s[i + k] - '0'); k++
                        }
                        out.write(oct and 0xFF); i += k
                    }
                    else -> { out.write(n.code); i += 2 }
                }
            } else {
                out.write(c.code and 0xFF); i++
            }
        }
        return out.toByteArray()
    }

    private fun computeLegacyObjectKey(fileKey: ByteArray, objNum: Int, genNum: Int, isAes: Boolean): ByteArray {
        val extra = if (isAes) 9 else 5
        val seed = ByteArray(fileKey.size + extra)
        System.arraycopy(fileKey, 0, seed, 0, fileKey.size)
        seed[fileKey.size] = (objNum and 0xFF).toByte()
        seed[fileKey.size + 1] = ((objNum ushr 8) and 0xFF).toByte()
        seed[fileKey.size + 2] = ((objNum ushr 16) and 0xFF).toByte()
        seed[fileKey.size + 3] = (genNum and 0xFF).toByte()
        seed[fileKey.size + 4] = ((genNum ushr 8) and 0xFF).toByte()
        if (isAes) {
            seed[fileKey.size + 5] = 's'.code.toByte()
            seed[fileKey.size + 6] = 'A'.code.toByte()
            seed[fileKey.size + 7] = 'l'.code.toByte()
            seed[fileKey.size + 8] = 'T'.code.toByte()
        }
        return md5(seed).copyOf(min(16, fileKey.size + 5))
    }

    private fun deterministicIv(fileKey: ByteArray, objNum: Int, genNum: Int): ByteArray =
        md5(fileKey + le32(objNum) + le32(genNum))

    private fun padPdfPassword32(pwd: ByteArray): ByteArray {
        val out = ByteArray(32)
        val take = min(32, pwd.size)
        System.arraycopy(pwd, 0, out, 0, take)
        if (take < 32) System.arraycopy(PDF_PADDING, 0, out, take, 32 - take)
        return out
    }

    private fun rc4Transform(key: ByteArray, data: ByteArray): ByteArray {
        val s = IntArray(256) { it }
        val kLen = max(1, key.size)
        var j = 0
        for (i in 0 until 256) {
            j = (j + s[i] + (key[i % kLen].toInt() and 0xFF)) and 0xFF
            val t = s[i]; s[i] = s[j]; s[j] = t
        }
        val out = ByteArray(data.size)
        var i = 0; var k = 0
        for (idx in data.indices) {
            i = (i + 1) and 0xFF; k = (k + s[i]) and 0xFF
            val t = s[i]; s[i] = s[k]; s[k] = t
            out[idx] = ((data[idx].toInt() and 0xFF) xor s[(s[i] + s[k]) and 0xFF]).toByte()
        }
        return out
    }

    private fun aesCbcNoPadding(key: ByteArray, iv: ByteArray, data: ByteArray, encrypt: Boolean): ByteArray =
        Cipher.getInstance("AES/CBC/NoPadding").apply {
            init(if (encrypt) Cipher.ENCRYPT_MODE else Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), IvParameterSpec(iv))
        }.doFinal(data)

    private fun aesCbcPkcs7(key: ByteArray, iv: ByteArray, data: ByteArray, encrypt: Boolean): ByteArray =
        Cipher.getInstance("AES/CBC/PKCS5Padding").apply {
            init(if (encrypt) Cipher.ENCRYPT_MODE else Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), IvParameterSpec(iv))
        }.doFinal(data)

    private fun md5(b: ByteArray): ByteArray = MessageDigest.getInstance("MD5").digest(b)
    private fun sha1(b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-1").digest(b)
    private fun sha256(b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(b)
    private fun sha384(b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-384").digest(b)
    private fun sha512(b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-512").digest(b)

    private fun le32(v: Int): ByteArray = byteArrayOf(
        (v and 0xFF).toByte(), ((v ushr 8) and 0xFF).toByte(),
        ((v ushr 16) and 0xFF).toByte(), ((v ushr 24) and 0xFF).toByte()
    )

    private fun readBigEndianUint(b: ByteArray, off: Int, len: Int): Int {
        var v = 0
        for (i in 0 until len) v = (v shl 8) or (b[off + i].toInt() and 0xFF)
        return v
    }

    private fun zlibDeflate(raw: ByteArray): ByteArray {
        val d = Deflater(Deflater.DEFAULT_COMPRESSION)
        d.setInput(raw); d.finish()
        val out = ByteArrayOutputStream(); val buf = ByteArray(4096)
        try { while (!d.finished()) { val n = d.deflate(buf); if (n > 0) out.write(buf, 0, n) else break } } finally { d.end() }
        return out.toByteArray()
    }

    private fun zlibInflate(comp: ByteArray): ByteArray {
        val inf = Inflater(false)
        inf.setInput(comp)
        val out = ByteArrayOutputStream(); val buf = ByteArray(4096)
        try { while (!inf.finished()) { val n = inf.inflate(buf); if (n > 0) out.write(buf, 0, n) else if (inf.needsInput() || inf.needsDictionary()) break } } finally { inf.end() }
        return out.toByteArray()
    }

    private fun applyPngUpPredictor(raw: ByteArray, cols: Int): ByteArray {
        val rows = raw.size / cols
        val out = ByteArrayOutputStream(rows * (cols + 1))
        val prev = ByteArray(cols)
        for (r in 0 until rows) {
            out.write(2) // PNG Up filter
            val base = r * cols
            for (c in 0 until cols) {
                val cur = raw[base + c].toInt() and 0xFF
                val up = prev[c].toInt() and 0xFF
                out.write((cur - up) and 0xFF)
                prev[c] = cur.toByte()
            }
        }
        return out.toByteArray()
    }

    private fun undoPngPredictors(filtered: ByteArray, cols: Int): ByteArray {
        val stride = cols + 1
        if (cols <= 0 || filtered.size < stride) return filtered
        val rows = filtered.size / stride
        val out = ByteArray(rows * cols)
        for (r in 0 until rows) {
            val fType = filtered[r * stride].toInt() and 0xFF
            val dstBase = r * cols
            val srcBase = r * stride + 1
            for (c in 0 until cols) {
                val cur = filtered[srcBase + c].toInt() and 0xFF
                val a = if (c > 0) out[dstBase + c - 1].toInt() and 0xFF else 0
                val b = if (r > 0) out[dstBase - cols + c].toInt() and 0xFF else 0
                val p = if (r > 0 && c > 0) out[dstBase - cols + c - 1].toInt() and 0xFF else 0
                val recon = when (fType) {
                    0 -> cur
                    1 -> (cur + a) and 0xFF
                    2 -> (cur + b) and 0xFF
                    3 -> (cur + ((a + b) ushr 1)) and 0xFF
                    4 -> {
                        val pr = a + b - p
                        val pa = abs(pr - a); val pb = abs(pr - b); val pc = abs(pr - p)
                        (cur + when { pa <= pb && pa <= pc -> a; pb <= pc -> b; else -> p }) and 0xFF
                    }
                    else -> cur
                }
                out[dstBase + c] = recon.toByte()
            }
        }
        return out
    }

    private fun buildSelfSignedRsaCert(kp: KeyPair, cn: String, org: String): ByteArray {
        fun derLen(n: Int): ByteArray = when {
            n < 0x80 -> byteArrayOf(n.toByte())
            n < 0x100 -> byteArrayOf(0x81.toByte(), n.toByte())
            else -> byteArrayOf(0x82.toByte(), ((n ushr 8) and 0xFF).toByte(), (n and 0xFF).toByte())
        }
        fun wrap(tag: Int, b: ByteArray): ByteArray = byteArrayOf(tag.toByte()) + derLen(b.size) + b
        fun seq(vararg items: ByteArray): ByteArray = wrap(0x30, ByteArrayOutputStream().apply { items.forEach { write(it) } }.toByteArray())
        fun set(vararg items: ByteArray): ByteArray = wrap(0x31, ByteArrayOutputStream().apply { items.forEach { write(it) } }.toByteArray())
        fun oid(vararg arcs: Int): ByteArray {
            val out = ByteArrayOutputStream()
            out.write(arcs[0] * 40 + arcs[1])
            for (i in 2 until arcs.size) {
                var v = arcs[i]; val st = IntArray(8); var sp = 0
                st[sp++] = v and 0x7F; v = v ushr 7
                while (v > 0) { st[sp++] = (v and 0x7F) or 0x80; v = v ushr 7 }
                for (k in sp - 1 downTo 0) out.write(st[k])
            }
            return wrap(0x06, out.toByteArray())
        }
        val ver = wrap(0xA0, wrap(0x02, BigInteger.valueOf(2).toByteArray()))
        val serial = wrap(0x02, BigInteger.valueOf(System.currentTimeMillis() and 0x7FFFFFFFL).toByteArray())
        // sha256WithRSAEncryption: 1.2.840.113549.1.1.11 + NULL
        val sigAlg = seq(oid(1, 2, 840, 113549, 1, 1, 11), wrap(0x05, ByteArray(0)))
        val dn = seq(
            set(seq(oid(2, 5, 4, 10), wrap(0x0C, org.toByteArray(StandardCharsets.UTF_8)))),
            set(seq(oid(2, 5, 4, 3), wrap(0x0C, cn.toByteArray(StandardCharsets.UTF_8))))
        )
        val utc = SimpleDateFormat("yyMMddHHmmss'Z'", Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }
        val validity = seq(
            wrap(0x17, utc.format(Date(System.currentTimeMillis() - 60_000L)).toByteArray(StandardCharsets.US_ASCII)),
            wrap(0x17, utc.format(Date(System.currentTimeMillis() + 365L * 86_400_000L)).toByteArray(StandardCharsets.US_ASCII))
        )
        val tbs = seq(ver, serial, sigAlg, dn, validity, dn, kp.public.encoded)
        val sig = Signature.getInstance("SHA256withRSA").apply { initSign(kp.private); update(tbs) }.sign()
        return seq(tbs, sigAlg, wrap(0x03, byteArrayOf(0) + sig))
    }

    private fun buildSelfSignedEcdsaCert(kp: KeyPair, cn: String, org: String, useP384: Boolean, sigAlgName: String): ByteArray {
        fun derLen(n: Int): ByteArray = when {
            n < 0x80 -> byteArrayOf(n.toByte())
            n < 0x100 -> byteArrayOf(0x81.toByte(), n.toByte())
            else -> byteArrayOf(0x82.toByte(), ((n ushr 8) and 0xFF).toByte(), (n and 0xFF).toByte())
        }
        fun wrap(tag: Int, b: ByteArray): ByteArray = byteArrayOf(tag.toByte()) + derLen(b.size) + b
        fun seq(vararg items: ByteArray): ByteArray = wrap(0x30, ByteArrayOutputStream().apply { items.forEach { write(it) } }.toByteArray())
        fun set(vararg items: ByteArray): ByteArray = wrap(0x31, ByteArrayOutputStream().apply { items.forEach { write(it) } }.toByteArray())
        fun oid(vararg arcs: Int): ByteArray {
            val out = ByteArrayOutputStream()
            out.write(arcs[0] * 40 + arcs[1])
            for (i in 2 until arcs.size) {
                var v = arcs[i]; val st = IntArray(8); var sp = 0
                st[sp++] = v and 0x7F; v = v ushr 7
                while (v > 0) { st[sp++] = (v and 0x7F) or 0x80; v = v ushr 7 }
                for (k in sp - 1 downTo 0) out.write(st[k])
            }
            return wrap(0x06, out.toByteArray())
        }
        val ver = wrap(0xA0, wrap(0x02, BigInteger.valueOf(2).toByteArray()))
        val serial = wrap(0x02, BigInteger.valueOf(System.currentTimeMillis() and 0x7FFFFFFFL).toByteArray())
        val sigAlg = if (useP384) seq(oid(1, 2, 840, 10045, 4, 3, 3)) else seq(oid(1, 2, 840, 10045, 4, 3, 2))
        val dn = seq(
            set(seq(oid(2, 5, 4, 10), wrap(0x0C, org.toByteArray(StandardCharsets.UTF_8)))),
            set(seq(oid(2, 5, 4, 3), wrap(0x0C, cn.toByteArray(StandardCharsets.UTF_8))))
        )
        val utc = SimpleDateFormat("yyMMddHHmmss'Z'", Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }
        val validity = seq(
            wrap(0x17, utc.format(Date(System.currentTimeMillis() - 60_000L)).toByteArray(StandardCharsets.US_ASCII)),
            wrap(0x17, utc.format(Date(System.currentTimeMillis() + 365L * 86_400_000L)).toByteArray(StandardCharsets.US_ASCII))
        )
        val tbs = seq(ver, serial, sigAlg, dn, validity, dn, kp.public.encoded)
        val sig = Signature.getInstance(sigAlgName).apply { initSign(kp.private); update(tbs) }.sign()
        return seq(tbs, sigAlg, wrap(0x03, byteArrayOf(0) + sig))
    }

    private fun hasZipEntry(zipBytes: ByteArray, target: String): Boolean = runCatching {
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            var e = zis.nextEntry
            while (e != null) {
                if (e.name == target) return@runCatching true
                e = zis.nextEntry
            }
            false
        }
    }.getOrDefault(false)

    private fun unzipEntries(zipBytes: ByteArray): Map<String, ByteArray> {
        val map = LinkedHashMap<String, ByteArray>()
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            var e = zis.nextEntry
            val buf = ByteArray(8192)
            while (e != null) {
                if (!e.isDirectory) {
                    val out = ByteArrayOutputStream()
                    while (true) {
                        val n = zis.read(buf)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                    }
                    map[e.name.replace('\\', '/').trimStart('/')] = out.toByteArray()
                }
                zis.closeEntry()
                e = zis.nextEntry
            }
        }
        return map
    }

    private fun decodeUtf8OrGbk(bytes: ByteArray): String {
        val utf8 = String(bytes, StandardCharsets.UTF_8)
        if (!utf8.contains('\uFFFD')) return utf8.removePrefix("\uFEFF")
        return runCatching { String(bytes, Charset.forName("GBK")) }.getOrDefault(utf8)
    }

    private fun extractReadableUnicodeOrAsciiRuns(bytes: ByteArray): String {
        val sb = StringBuilder()
        var i = 0
        while (i + 1 < bytes.size) {
            val ch = ((bytes[i].toInt() and 0xFF) or ((bytes[i + 1].toInt() and 0xFF) shl 8)).toChar()
            if (ch.code in 0x4E00..0x9FFF || ch.code in 0x20..0x7E || ch == '\n' || ch == '\r') {
                sb.append(ch); i += 2
            } else i += 2
        }
        if (sb.length >= 8) return sb.toString()
        val ascii = StringBuilder()
        for (b in bytes) {
            val v = b.toInt() and 0xFF
            if (v in 0x20..0x7E || v == 10 || v == 13) ascii.append(v.toChar())
        }
        return ascii.toString()
    }

    private fun parseCsvRow(line: String): List<String> {
        val out = mutableListOf<String>()
        val cur = StringBuilder()
        var inQ = false
        var i = 0
        while (i < line.length) {
            val c = line[i]
            when {
                c == '"' && inQ && i + 1 < line.length && line[i + 1] == '"' -> { cur.append('"'); i += 2 }
                c == '"' -> { inQ = !inQ; i++ }
                c == ',' && !inQ -> { out.add(cur.toString().trim()); cur.clear(); i++ }
                else -> { cur.append(c); i++ }
            }
        }
        out.add(cur.toString().trim())
        return out
    }

    private fun unescapeHtml(s: String): String = s
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")

    private fun xmlEsc(s: String): String = s
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;")
        .replace("'", "&apos;")

    private fun escapePdfLiteral(s: String): String = s
        .replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)").replace("\r", " ").replace("\n", " ")

    private fun fmtPt(v: Float): String = String.format(Locale.US, "%.2f", v)

    private fun toHexUpper(bytes: ByteArray): String = bytes.joinToString("") { "%02X".format(it) }
    private fun toHexLower(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

    private fun fromHex(hex: String): ByteArray {
        val clean = hex.replace(Regex("""\s+"""), "")
        val n = clean.length / 2
        return ByteArray(n) { i -> clean.substring(i * 2, i * 2 + 2).toInt(16).toByte() }
    }

    private fun medianPositive(arr: FloatArray): Float? {
        val pos = arr.filter { it > 0f }.sorted()
        return if (pos.isEmpty()) null else pos[pos.size / 2]
    }

    private fun fitCubicPoly(xs: FloatArray, ys: FloatArray): FloatArray {
        // Solve 4x4 normal equations A^T A c = A^T y with ridge regularization
        val a = Array(4) { DoubleArray(4) }
        val b = DoubleArray(4)
        for (i in xs.indices) {
            val x = xs[i].toDouble(); val y = ys[i].toDouble()
            val p = doubleArrayOf(1.0, x, x * x, x * x * x)
            for (r in 0 until 4) {
                b[r] += p[r] * y
                for (c in 0 until 4) a[r][c] += p[r] * p[c]
            }
        }
        for (i in 0 until 4) a[i][i] += 1e-4
        // Gaussian elimination
        for (col in 0 until 4) {
            var pivot = col
            for (r in col + 1 until 4) if (abs(a[r][col]) > abs(a[pivot][col])) pivot = r
            val tmpRow = a[col]; a[col] = a[pivot]; a[pivot] = tmpRow
            val tmpB = b[col]; b[col] = b[pivot]; b[pivot] = tmpB
            val diag = a[col][col]
            if (abs(diag) < 1e-12) continue
            for (r in col + 1 until 4) {
                val f = a[r][col] / diag
                for (c in col until 4) a[r][c] -= f * a[col][c]
                b[r] -= f * b[col]
            }
        }
        val coef = DoubleArray(4)
        for (r in 3 downTo 0) {
            var sum = b[r]
            for (c in r + 1 until 4) sum -= a[r][c] * coef[c]
            coef[r] = if (abs(a[r][r]) > 1e-12) sum / a[r][r] else 0.0
        }
        return FloatArray(4) { coef[it].toFloat() }
    }

    private fun evalCubic(c: FloatArray, x: Float): Float =
        c[0] + x * (c[1] + x * (c[2] + x * c[3]))
}
