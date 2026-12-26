package cn.fwpt.pinshot.mobile.core

import java.io.ByteArrayOutputStream
import java.math.BigInteger
import java.nio.charset.StandardCharsets
import java.security.KeyFactory
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.Signature
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// ============================================================================
// 1. Lossless PDF Incremental Update AcroForm Models
// ============================================================================

data class IncrementalAcroFieldSpec(
    val fieldName: String,
    val value: String,
    val pageIndex: Int = 0,
    val xPt: Float = 72f,
    val yPt: Float = 680f,
    val widthPt: Float = 180f,
    val heightPt: Float = 24f,
    val isCheckbox: Boolean = false,
    val checked: Boolean = false,
    val fontSizePt: Float = 11f
)

// ============================================================================
// 2. X.509 / PKCS#7 Digital PDF Signature Models
// ============================================================================

data class PdfDigitalSignerIdentity(
    val commonName: String,
    val organization: String = "PinShot Trust",
    val reason: String = "文档已审核并完成数字签章",
    val location: String = "China",
    val keyPair: KeyPair,
    val x509Der: ByteArray
)

data class PdfSignatureVerifyResult(
    val hasSignature: Boolean,
    val integrityValid: Boolean,
    val cryptoVerified: Boolean,
    val signerName: String,
    val reason: String,
    val signingTime: String,
    val byteRange: List<Int>,
    val digestHex: String,
    val summary: String
)

// ============================================================================
// 3. Borderless Three-Line Table, Continuation Table & Handwritten Formula Models
// ============================================================================

data class PositionedTextBox(
    val text: String,
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
    val pageIndex: Int = 0
) {
    val centerX: Float get() = (left + right) * 0.5f
    val centerY: Float get() = (top + bottom) * 0.5f
    val width: Float get() = max(0.0001f, right - left)
    val height: Float get() = max(0.0001f, bottom - top)
}

data class BorderlessTableResult(
    val isThreeLineAcademic: Boolean,
    val columnCount: Int,
    val columnCenters: List<Float>,
    val headers: List<String>,
    val rows: List<List<String>>,
    val pageIndex: Int = 0
)

data class FormulaTopologyResult(
    val latex: String,
    val mathMl: String,
    val detectedStructures: List<String>
)

// ============================================================================
// 4. PDF -> Word Header/Footer, Blackboard -> PPTX & Book Reorder Models
// ============================================================================

data class RunningHeaderFooterSplit(
    val detectedHeader: String,
    val detectedFooter: String,
    val cleanedPageBodies: List<List<String>>
)

enum class BoardCaptureMode(val label: String) {
    AUTO("智能识别"),
    DARK_BLACKBOARD("黑板/绿板反色提纯"),
    PROJECTOR_SLIDE("投影幕布去眩光提纯")
}

data class PurifiedBoardSlide(
    val title: String,
    val bullets: List<String>,
    val detectedMode: BoardCaptureMode,
    val purifiedRgba: RgbaImageBuffer
)

data class BookPageReorderEntry(
    val originalIndex: Int,
    val detectedPageNumber: Int?,
    val isRoman: Boolean = false,
    val rawMarker: String = ""
)

data class BookReorderResult(
    val orderedOriginalIndices: List<Int>,
    val entries: List<BookPageReorderEntry>,
    val missingPageNumbers: List<Int>,
    val swappedCount: Int
)

// ============================================================================
// Unified Document Ultimate v1.17 Engine
// ============================================================================

object DocUltimateV17Engine {

    // ------------------------------------------------------------------------
    // 1. Lossless PDF Incremental Update AcroForm Writer (Preserves Vector Text)
    // ------------------------------------------------------------------------

    fun appendLosslessAcroFormUpdate(
        originalPdf: ByteArray,
        fields: List<IncrementalAcroFieldSpec>
    ): Result<ByteArray> = runCatching {
        require(originalPdf.size > 32) { "PDF 文件内容过短" }
        val ascii = String(originalPdf, StandardCharsets.ISO_8859_1)
        require(ascii.startsWith("%PDF-")) { "无效的 PDF 文件头" }
        require(fields.isNotEmpty()) { "至少提供一个表单字段" }

        val prevXref = extractLastStartXref(ascii)
        val rootObjNum = extractTrailerRef(ascii, "/Root") ?: 1
        val origSize = extractTrailerInt(ascii, "/Size") ?: (findMaxObjectNumber(ascii) + 1)
        val pageObjNums = findPageObjectNumbers(ascii)
        val targetPageObj = pageObjNums.firstOrNull() ?: 3

        val out = ByteArrayOutputStream(originalPdf.size + fields.size * 512 + 1024)
        out.write(originalPdf)
        if (originalPdf.last() != '\n'.code.toByte()) out.write('\n'.code)

        var nextObj = max(origSize, findMaxObjectNumber(ascii) + 1)
        val newXrefEntries = LinkedHashMap<Int, Int>() // objNum -> byte offset

        val widgetObjNums = mutableListOf<Int>()
        val pageWidgets = LinkedHashMap<Int, MutableList<Int>>()

        for (field in fields) {
            val apObj = nextObj++
            val widgetObj = nextObj++
            widgetObjNums.add(widgetObj)
            val pObj = pageObjNums.getOrElse(field.pageIndex) { targetPageObj }
            pageWidgets.getOrPut(pObj) { mutableListOf() }.add(widgetObj)

            // Vector Appearance Stream (/AP /N)
            val apStreamBody = if (field.isCheckbox) {
                val mark = if (field.checked) "q 0.1 0.38 0.92 RG 1.8 w 3 8 m 7 4 l 14 13 l S Q" else "q 0.5 0.5 0.5 RG 1 w 1 1 ${field.widthPt - 2} ${field.heightPt - 2} re S Q"
                mark
            } else {
                val safeText = escapePdfLiteral(field.value)
                "q 0.96 0.98 1 rg 0 0 ${fmtPt(field.widthPt)} ${fmtPt(field.heightPt)} re f " +
                    "0.2 0.35 0.6 RG 0.75 w 0.5 0.5 ${fmtPt(field.widthPt - 1f)} ${fmtPt(field.heightPt - 1f)} re S " +
                    "BT /Helv ${fmtPt(field.fontSizePt)} Tf 0.08 0.12 0.2 rg 4 ${fmtPt(max(4f, (field.heightPt - field.fontSizePt) * 0.5f))} Td ($safeText) Tj ET Q"
            }
            val apStreamBytes = apStreamBody.toByteArray(StandardCharsets.ISO_8859_1)
            newXrefEntries[apObj] = out.size()
            writeAscii(
                out,
                "$apObj 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 ${fmtPt(field.widthPt)} ${fmtPt(field.heightPt)}] " +
                    "/Resources << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> " +
                    "/Length ${apStreamBytes.size} >>\nstream\n"
            )
            out.write(apStreamBytes)
            writeAscii(out, "\nendstream\nendobj\n")

            val rectStr = "[${fmtPt(field.xPt)} ${fmtPt(field.yPt)} ${fmtPt(field.xPt + field.widthPt)} ${fmtPt(field.yPt + field.heightPt)}]"
            val ft = if (field.isCheckbox) "/Btn" else "/Tx"
            val valStr = if (field.isCheckbox) (if (field.checked) "/Yes" else "/Off") else "(${escapePdfLiteral(field.value)})"
            val asStr = if (field.isCheckbox) (if (field.checked) " /AS /Yes" else " /AS /Off") else ""

            newXrefEntries[widgetObj] = out.size()
            writeAscii(
                out,
                "$widgetObj 0 obj\n<< /Type /Annot /Subtype /Widget /FT $ft " +
                    "/T (${escapePdfLiteral(field.fieldName)}) /V $valStr$asStr /Rect $rectStr " +
                    "/F 4 /P $pObj 0 R /DA (/Helv ${fmtPt(field.fontSizePt)} Tf 0 g) " +
                    "/AP << /N $apObj 0 R >> >>\nendobj\n"
            )
        }

        // Update each target Page dictionary incrementally while keeping its existing /Contents vector stream intact
        for ((pObj, wList) in pageWidgets) {
            val origPageDict = extractObjectDictBody(ascii, pObj)
            val annotRefs = wList.joinToString(" ") { "$it 0 R" }
            val updatedDict = if (origPageDict != null) {
                if (origPageDict.contains("/Annots")) {
                    origPageDict.replaceFirst(Regex("""/Annots\s*\[([^\]]*)\]"""), "/Annots [$1 $annotRefs]")
                } else {
                    "$origPageDict /Annots [$annotRefs]"
                }
            } else {
                "/Type /Page /MediaBox [0 0 595 842] /Annots [$annotRefs]"
            }
            newXrefEntries[pObj] = out.size()
            writeAscii(out, "$pObj 0 obj\n<< $updatedDict >>\nendobj\n")
        }

        // Update Catalog /Root incrementally with /AcroForm
        val acroFormObj = nextObj++
        val allFieldRefs = widgetObjNums.joinToString(" ") { "$it 0 R" }
        newXrefEntries[acroFormObj] = out.size()
        writeAscii(
            out,
            "$acroFormObj 0 obj\n<< /Fields [$allFieldRefs] /NeedAppearances false " +
                "/DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> " +
                "/DA (/Helv 11 Tf 0 g) >>\nendobj\n"
        )

        val origRootDict = extractObjectDictBody(ascii, rootObjNum) ?: "/Type /Catalog /Pages 2 0 R"
        val updatedRootDict = if (origRootDict.contains("/AcroForm")) {
            origRootDict.replaceFirst(Regex("""/AcroForm\s+\d+\s+0\s+R"""), "/AcroForm $acroFormObj 0 R")
        } else {
            "$origRootDict /AcroForm $acroFormObj 0 R"
        }
        newXrefEntries[rootObjNum] = out.size()
        writeAscii(out, "$rootObjNum 0 obj\n<< $updatedRootDict >>\nendobj\n")

        // Write incremental xref table & trailer with /Prev
        writeIncrementalXrefAndTrailer(out, newXrefEntries, nextObj, rootObjNum, prevXref)
        out.toByteArray()
    }

    // ------------------------------------------------------------------------
    // 2. X.509 / PKCS#7 /ByteRange Digital PDF Signer & Verifier
    // ------------------------------------------------------------------------

    fun createSelfSignedSignerIdentity(
        commonName: String,
        organization: String = "PinShot Digital Sign",
        reason: String = "已确认文档内容完整并签署",
        location: String = "CN"
    ): PdfDigitalSignerIdentity {
        val kpg = KeyPairGenerator.getInstance("EC")
        kpg.initialize(ECGenParameterSpec("secp256r1"))
        val kp = kpg.generateKeyPair()
        val certDer = buildSelfSignedX509Der(kp, commonName, organization)
        return PdfDigitalSignerIdentity(
            commonName = commonName,
            organization = organization,
            reason = reason,
            location = location,
            keyPair = kp,
            x509Der = certDer
        )
    }

    fun signPdfWithPkcs7(
        originalPdf: ByteArray,
        signer: PdfDigitalSignerIdentity
    ): Result<ByteArray> = runCatching {
        val ascii = String(originalPdf, StandardCharsets.ISO_8859_1)
        require(ascii.startsWith("%PDF-")) { "无效的 PDF 文档" }

        val prevXref = extractLastStartXref(ascii)
        val rootObjNum = extractTrailerRef(ascii, "/Root") ?: 1
        val origSize = extractTrailerInt(ascii, "/Size") ?: (findMaxObjectNumber(ascii) + 1)
        val pageObjNum = findPageObjectNumbers(ascii).firstOrNull() ?: 3
        var nextObj = max(origSize, findMaxObjectNumber(ascii) + 1)

        val sigObjNum = nextObj++
        val widgetObjNum = nextObj++

        val out = ByteArrayOutputStream(originalPdf.size + 8192)
        out.write(originalPdf)
        if (originalPdf.last() != '\n'.code.toByte()) out.write('\n'.code)

        val df = SimpleDateFormat("yyyyMMddHHmmss", Locale.US).apply {
            timeZone = TimeZone.getTimeZone("UTC")
        }
        val signTime = "D:${df.format(Date())}Z"

        // Reserve fixed-width /ByteRange and /Contents <0000...> hex placeholder
        val hexCap = 4096 // 2048 bytes of PKCS#7 DER
        val byteRangePlaceholder = "[0 0000000000 0000000000 0000000000]"
        val newXref = LinkedHashMap<Int, Int>()
        newXref[sigObjNum] = out.size()

        val sigHeader = "$sigObjNum 0 obj\n<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached " +
            "/Name (${escapePdfLiteral(signer.commonName)}) " +
            "/Reason (${escapePdfLiteral(signer.reason)}) " +
            "/Location (${escapePdfLiteral(signer.location)}) " +
            "/M ($signTime) /ByteRange "
        writeAscii(out, sigHeader)
        val brPos = out.size()
        writeAscii(out, byteRangePlaceholder)
        writeAscii(out, " /Contents <")
        val hexStart = out.size()
        writeAscii(out, "0".repeat(hexCap))
        val hexEnd = out.size()
        writeAscii(out, "> >>\nendobj\n")

        newXref[widgetObjNum] = out.size()
        writeAscii(
            out,
            "$widgetObjNum 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Sig " +
                "/T (PinShotDigitalSig) /V $sigObjNum 0 R /Rect [0 0 0 0] /F 132 /P $pageObjNum 0 R >>\nendobj\n"
        )

        val origRootDict = extractObjectDictBody(ascii, rootObjNum) ?: "/Type /Catalog /Pages 2 0 R"
        val updatedRoot = if (origRootDict.contains("/AcroForm")) {
            origRootDict
        } else {
            "$origRootDict /AcroForm << /Fields [$widgetObjNum 0 R] /SigFlags 3 >>"
        }
        newXref[rootObjNum] = out.size()
        writeAscii(out, "$rootObjNum 0 obj\n<< $updatedRoot >>\nendobj\n")

        writeIncrementalXrefAndTrailer(out, newXref, nextObj, rootObjNum, prevXref)
        val buf = out.toByteArray()

        // Patch exact /ByteRange [0, offsetBeforeLessThan, offsetAfterGreaterThan, remainingLen]
        val part1Len = hexStart - 1 // up to '<'
        val part2Start = hexEnd + 1 // right after '>'
        val part2Len = buf.size - part2Start
        val brActual = String.format(Locale.US, "[0 %d %d %d]", part1Len, part2Start, part2Len)
            .padEnd(byteRangePlaceholder.length, ' ')
        val brBytes = brActual.toByteArray(StandardCharsets.ISO_8859_1)
        System.arraycopy(brBytes, 0, buf, brPos, brBytes.size)

        // Compute covered bytes & generate ASN.1 DER PKCS#7 SignedData detached signature
        val covered = ByteArray(part1Len + part2Len)
        System.arraycopy(buf, 0, covered, 0, part1Len)
        System.arraycopy(buf, part2Start, covered, part1Len, part2Len)
        val pkcs7Der = buildPkcs7DetachedSignedData(covered, signer)
        val hexSig = pkcs7Der.joinToString("") { "%02X".format(it) }
        require(hexSig.length <= hexCap) { "PKCS#7 签名数据超出预留容量" }
        val hexBytes = hexSig.padEnd(hexCap, '0').toByteArray(StandardCharsets.ISO_8859_1)
        System.arraycopy(hexBytes, 0, buf, hexStart, hexCap)
        buf
    }

    fun verifyPdfDigitalSignature(pdfBytes: ByteArray): PdfSignatureVerifyResult {
        val ascii = String(pdfBytes, StandardCharsets.ISO_8859_1)
        val brMatch = Regex("""/ByteRange\s*\[\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s*]""").find(ascii)
            ?: return PdfSignatureVerifyResult(
                hasSignature = false,
                integrityValid = false,
                cryptoVerified = false,
                signerName = "",
                reason = "",
                signingTime = "",
                byteRange = emptyList(),
                digestHex = "",
                summary = "文档未包含数字签名"
            )
        val r0 = brMatch.groupValues[1].toInt()
        val r1 = brMatch.groupValues[2].toInt()
        val r2 = brMatch.groupValues[3].toInt()
        val r3 = brMatch.groupValues[4].toInt()
        val ranges = listOf(r0, r1, r2, r3)
        if (r0 != 0 || r1 <= 0 || r2 <= r1 || r2 + r3 > pdfBytes.size) {
            return PdfSignatureVerifyResult(true, false, false, "", "", "", ranges, "", "签名 ByteRange 区间异常")
        }

        val coversEnd = (r2 + r3 == pdfBytes.size)
        val contentSlice = ascii.substring(r1, r2)
        val hexMatch = Regex("""<([0-9A-Fa-f\s]+)>""").find(contentSlice)
            ?: return PdfSignatureVerifyResult(true, false, false, "", "", "", ranges, "", "未找到 PKCS#7 签名十六进制载荷")
        val hexClean = hexMatch.groupValues[1].replace(Regex("""\s+"""), "")
        val pkcs7Bytes = hexToBytes(hexClean)

        val covered = ByteArray(r1 + r3)
        System.arraycopy(pdfBytes, 0, covered, 0, r1)
        System.arraycopy(pdfBytes, r2, covered, r1, r3)
        val sha256 = MessageDigest.getInstance("SHA-256").digest(covered)
        val digestHex = sha256.joinToString("") { "%02x".format(it) }

        val nameMeta = Regex("""/Name\s*\(([^)]*)\)""").find(ascii)?.groupValues?.get(1).orEmpty()
        val reasonMeta = Regex("""/Reason\s*\(([^)]*)\)""").find(ascii)?.groupValues?.get(1).orEmpty()
        val timeMeta = Regex("""/M\s*\(([^)]*)\)""").find(ascii)?.groupValues?.get(1).orEmpty()

        val parsedCms = runCatching { parseAndVerifyPkcs7SignedData(pkcs7Bytes, covered) }.getOrNull()
        val cryptoOk = parsedCms?.first == true
        val certCn = parsedCms?.second?.ifBlank { nameMeta } ?: nameMeta
        val integrityOk = coversEnd && cryptoOk
        val summary = when {
            integrityOk -> "数字签名校验通过（签署人：$certCn，文档未被篡改）"
            !coversEnd -> "签名后存在追加未覆盖字节，文档可能已被修改"
            else -> "数字签名摘要或证书验签失败，文档内容已被篡改"
        }
        return PdfSignatureVerifyResult(
            hasSignature = true,
            integrityValid = integrityOk,
            cryptoVerified = cryptoOk,
            signerName = certCn,
            reason = reasonMeta,
            signingTime = timeMeta,
            byteRange = ranges,
            digestHex = digestHex,
            summary = summary
        )
    }

    // Minimal ASN.1 DER builder for self-signed X.509v3 ECDSA-SHA256 cert & PKCS#7 SignedData
    private fun derLength(len: Int): ByteArray = when {
        len < 0x80 -> byteArrayOf(len.toByte())
        len < 0x100 -> byteArrayOf(0x81.toByte(), len.toByte())
        else -> byteArrayOf(0x82.toByte(), ((len ushr 8) and 0xFF).toByte(), (len and 0xFF).toByte())
    }

    private fun derWrap(tag: Int, content: ByteArray): ByteArray {
        val l = derLength(content.size)
        val out = ByteArray(1 + l.size + content.size)
        out[0] = tag.toByte()
        System.arraycopy(l, 0, out, 1, l.size)
        System.arraycopy(content, 0, out, 1 + l.size, content.size)
        return out
    }

    private fun derSeq(vararg items: ByteArray): ByteArray {
        val out = ByteArrayOutputStream()
        for (it in items) out.write(it)
        return derWrap(0x30, out.toByteArray())
    }

    private fun derSet(vararg items: ByteArray): ByteArray {
        val out = ByteArrayOutputStream()
        for (it in items) out.write(it)
        return derWrap(0x31, out.toByteArray())
    }

    private fun derInt(v: BigInteger): ByteArray = derWrap(0x02, v.toByteArray())

    private fun derOid(vararg arcs: Int): ByteArray {
        val out = ByteArrayOutputStream()
        out.write(arcs[0] * 40 + arcs[1])
        for (i in 2 until arcs.size) {
            var v = arcs[i]
            val stack = IntArray(8)
            var sp = 0
            stack[sp++] = v and 0x7F
            v = v ushr 7
            while (v > 0) {
                stack[sp++] = (v and 0x7F) or 0x80
                v = v ushr 7
            }
            for (k in sp - 1 downTo 0) out.write(stack[k])
        }
        return derWrap(0x06, out.toByteArray())
    }

    private fun derUtf8(s: String): ByteArray = derWrap(0x0C, s.toByteArray(StandardCharsets.UTF_8))

    private fun derBitString(bytes: ByteArray): ByteArray {
        val b = ByteArray(bytes.size + 1)
        b[0] = 0
        System.arraycopy(bytes, 0, b, 1, bytes.size)
        return derWrap(0x03, b)
    }

    private fun buildDistinguishedName(cn: String, org: String): ByteArray {
        val cnAttr = derSet(derSeq(derOid(2, 5, 4, 3), derUtf8(cn)))
        val orgAttr = derSet(derSeq(derOid(2, 5, 4, 10), derUtf8(org)))
        return derSeq(orgAttr, cnAttr)
    }

    private fun buildSelfSignedX509Der(kp: KeyPair, cn: String, org: String): ByteArray {
        val version = derWrap(0xA0, derInt(BigInteger.valueOf(2))) // v3
        val serial = derInt(BigInteger.valueOf(System.currentTimeMillis() and 0x7FFFFFFFL))
        val sigAlg = derSeq(derOid(1, 2, 840, 10045, 4, 3, 2)) // ecdsa-with-SHA256
        val name = buildDistinguishedName(cn, org)
        val utcFmt = SimpleDateFormat("yyMMddHHmmss'Z'", Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }
        val notBefore = derWrap(0x17, utcFmt.format(Date(System.currentTimeMillis() - 60_000L)).toByteArray(StandardCharsets.US_ASCII))
        val notAfter = derWrap(0x17, utcFmt.format(Date(System.currentTimeMillis() + 365L * 86_400_000L)).toByteArray(StandardCharsets.US_ASCII))
        val validity = derSeq(notBefore, notAfter)
        val spki = kp.public.encoded // Already DER SubjectPublicKeyInfo
        val tbs = derSeq(version, serial, sigAlg, name, validity, name, spki)

        val sigBytes = Signature.getInstance("SHA256withECDSA").apply {
            initSign(kp.private)
            update(tbs)
        }.sign()
        return derSeq(tbs, sigAlg, derBitString(sigBytes))
    }

    private fun buildPkcs7DetachedSignedData(coveredBytes: ByteArray, signer: PdfDigitalSignerIdentity): ByteArray {
        val sigBytes = Signature.getInstance("SHA256withECDSA").apply {
            initSign(signer.keyPair.private)
            update(coveredBytes)
        }.sign()

        val oidSignedData = derOid(1, 2, 840, 113549, 1, 7, 2)
        val oidData = derOid(1, 2, 840, 113549, 1, 7, 1)
        val sha256Alg = derSeq(derOid(2, 16, 840, 1, 101, 3, 4, 2, 1), derWrap(0x05, ByteArray(0)))
        val sigAlg = derSeq(derOid(1, 2, 840, 10045, 4, 3, 2))

        val issuerAndSerial = derSeq(
            buildDistinguishedName(signer.commonName, signer.organization),
            derInt(BigInteger.ONE)
        )
        val signerInfo = derSeq(
            derInt(BigInteger.ONE),
            issuerAndSerial,
            sha256Alg,
            sigAlg,
            derWrap(0x04, sigBytes)
        )
        val signedData = derSeq(
            derInt(BigInteger.ONE), // version
            derSet(sha256Alg),      // digestAlgorithms
            derSeq(oidData),        // encapContentInfo (detached)
            derWrap(0xA0, signer.x509Der), // certificates [0] IMPLICIT
            derSet(signerInfo)      // signerInfos
        )
        return derSeq(oidSignedData, derWrap(0xA0, signedData))
    }

    private data class DerElem(val tag: Int, val contentStart: Int, val contentEnd: Int, val nextPos: Int)

    private fun readDerElem(bytes: ByteArray, pos: Int): DerElem? {
        if (pos >= bytes.size) return null
        val tag = bytes[pos].toInt() and 0xFF
        var p = pos + 1
        if (p >= bytes.size) return null
        val firstLen = bytes[p++].toInt() and 0xFF
        val len = if ((firstLen and 0x80) == 0) {
            firstLen
        } else {
            val count = firstLen and 0x7F
            if (count <= 0 || count > 4 || p + count > bytes.size) return null
            var v = 0
            for (i in 0 until count) v = (v shl 8) or (bytes[p++].toInt() and 0xFF)
            v
        }
        if (p + len > bytes.size) return null
        return DerElem(tag, p, p + len, p + len)
    }

    private fun listDerChildren(bytes: ByteArray, start: Int, end: Int): List<DerElem> {
        val out = mutableListOf<DerElem>()
        var p = start
        while (p < end) {
            val el = readDerElem(bytes, p) ?: break
            out.add(el)
            p = el.nextPos
        }
        return out
    }

    private fun parseAndVerifyPkcs7SignedData(pkcs7: ByteArray, coveredBytes: ByteArray): Pair<Boolean, String> {
        val root = readDerElem(pkcs7, 0) ?: return false to ""
        val rootChildren = listDerChildren(pkcs7, root.contentStart, root.contentEnd)
        val explicit0 = rootChildren.firstOrNull { it.tag == 0xA0 } ?: return false to ""
        val sdSeq = readDerElem(pkcs7, explicit0.contentStart) ?: return false to ""
        val sdChildren = listDerChildren(pkcs7, sdSeq.contentStart, sdSeq.contentEnd)

        val certsElem = sdChildren.firstOrNull { it.tag == 0xA0 } ?: return false to ""
        val certElem = readDerElem(pkcs7, certsElem.contentStart) ?: return false to ""
        val certDer = pkcs7.copyOfRange(certsElem.contentStart, certElem.nextPos)

        val signerInfosSet = sdChildren.lastOrNull { it.tag == 0x31 } ?: return false to ""
        val signerInfoSeq = readDerElem(pkcs7, signerInfosSet.contentStart) ?: return false to ""
        val siChildren = listDerChildren(pkcs7, signerInfoSeq.contentStart, signerInfoSeq.contentEnd)
        val sigOctet = siChildren.lastOrNull { it.tag == 0x04 } ?: return false to ""
        val sigBytes = pkcs7.copyOfRange(sigOctet.contentStart, sigOctet.contentEnd)

        val cf = CertificateFactory.getInstance("X.509")
        val x509 = cf.generateCertificate(certDer.inputStream()) as X509Certificate
        val cn = Regex("""CN=([^,]+)""").find(x509.subjectX500Principal.name)?.groupValues?.get(1).orEmpty()

        val verifier = Signature.getInstance("SHA256withECDSA")
        verifier.initVerify(x509.publicKey)
        verifier.update(coveredBytes)
        return verifier.verify(sigBytes) to cn
    }

    // ------------------------------------------------------------------------
    // 3A. Borderless Three-Line Table & Multi-Page Continuation Table Merger
    // ------------------------------------------------------------------------

    fun detectBorderlessThreeLineTables(
        boxes: List<PositionedTextBox>,
        pageIndex: Int = 0
    ): BorderlessTableResult? {
        val clean = boxes.filter { it.text.isNotBlank() }.sortedWith(compareBy({ it.top }, { it.left }))
        if (clean.size < 4) return null

        // Group into visual rows by vertical overlap
        val visualRows = mutableListOf<MutableList<PositionedTextBox>>()
        for (b in clean) {
            val targetRow = visualRows.firstOrNull { row ->
                val avgY = row.map { it.centerY }.average().toFloat()
                val avgH = row.map { it.height }.average().toFloat()
                abs(b.centerY - avgY) <= max(0.014f, avgH * 0.65f)
            }
            if (targetRow != null) targetRow.add(b) else visualRows.add(mutableListOf(b))
        }
        val multiColRows = visualRows.filter { it.size >= 2 }
        if (multiColRows.size < 2) return null

        // Cluster X-centers into stable column axes
        val allCenters = multiColRows.flatten().map { it.centerX }.sorted()
        val clusters = mutableListOf<MutableList<Float>>()
        for (cx in allCenters) {
            val hit = clusters.firstOrNull { cl -> abs(cl.average().toFloat() - cx) <= 0.085f }
            if (hit != null) hit.add(cx) else clusters.add(mutableListOf(cx))
        }
        val colCenters = clusters.map { it.average().toFloat() }.sorted()
        if (colCenters.size < 2) return null

        val grid = visualRows.map { row ->
            val cells = MutableList(colCenters.size) { "" }
            for (b in row.sortedBy { it.left }) {
                val cIdx = colCenters.indices.minByOrNull { abs(colCenters[it] - b.centerX) } ?: 0
                cells[cIdx] = if (cells[cIdx].isEmpty()) b.text.trim() else "${cells[cIdx]} ${b.text.trim()}"
            }
            cells
        }

        val headers = grid.first()
        val numericDataRows = grid.drop(1).count { row ->
            row.any { cell -> Regex("""[-+]?\d+(?:\.\d+)?%?""").containsMatchIn(cell) }
        }
        val isThreeLine = colCenters.size >= 2 && numericDataRows >= 1

        return BorderlessTableResult(
            isThreeLineAcademic = isThreeLine,
            columnCount = colCenters.size,
            columnCenters = colCenters,
            headers = headers,
            rows = grid,
            pageIndex = pageIndex
        )
    }

    fun mergeMultiPageContinuationTables(pageTables: List<BorderlessTableResult>): List<BorderlessTableResult> {
        if (pageTables.size <= 1) return pageTables
        val merged = mutableListOf<BorderlessTableResult>()
        var current = pageTables.first()

        for (i in 1 until pageTables.size) {
            val next = pageTables[i]
            val sameColCount = next.columnCount == current.columnCount
            val consecutivePage = next.pageIndex <= current.pageIndex + 1
            val alignedCols = sameColCount && current.columnCenters.indices.all { c ->
                abs(current.columnCenters[c] - next.columnCenters[c]) <= 0.09f
            }
            if (sameColCount && consecutivePage && alignedCols) {
                val repeatedHeader = next.rows.isNotEmpty() &&
                    next.rows.first().map { it.trim() } == current.headers.map { it.trim() }
                val appendRows = if (repeatedHeader) next.rows.drop(1) else next.rows
                current = current.copy(
                    rows = current.rows + appendRows,
                    pageIndex = next.pageIndex
                )
            } else {
                merged.add(current)
                current = next
            }
        }
        merged.add(current)
        return merged
    }

    // ------------------------------------------------------------------------
    // 3B. Handwritten Formula 2D Spatial Topology Recognizer -> LaTeX + MathML
    // ------------------------------------------------------------------------

    fun recognizeHandwrittenFormulaTopology(boxes: List<PositionedTextBox>): FormulaTopologyResult {
        if (boxes.isEmpty()) return FormulaTopologyResult("", "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"/>", emptyList())
        val structures = mutableListOf<String>()
        val used = BooleanArray(boxes.size)

        // 1. Detect horizontal fraction bars (wide flat box with numerator above & denominator below)
        val fractionOutputs = mutableMapOf<Int, Pair<String, String>>() // barIndex -> (latex, mathml)
        for (i in boxes.indices) {
            val b = boxes[i]
            val isBar = (b.text.trim() == "-" || b.text.trim() == "—" || b.text.trim() == "_" || b.text.trim() == "─") &&
                b.width >= max(b.height * 2.2f, 0.06f)
            if (!isBar) continue
            val numIdx = boxes.indices.filter { j ->
                j != i && !used[j] && boxes[j].bottom <= b.centerY + 0.01f &&
                    boxes[j].centerX in (b.left - 0.03f)..(b.right + 0.03f) &&
                    (b.top - boxes[j].bottom) <= max(b.width * 0.8f, 0.16f)
            }
            val denIdx = boxes.indices.filter { j ->
                j != i && !used[j] && boxes[j].top >= b.centerY - 0.01f &&
                    boxes[j].centerX in (b.left - 0.03f)..(b.right + 0.03f) &&
                    (boxes[j].top - b.bottom) <= max(b.width * 0.8f, 0.16f)
            }
            if (numIdx.isNotEmpty() && denIdx.isNotEmpty()) {
                used[i] = true
                numIdx.forEach { used[it] = true }
                denIdx.forEach { used[it] = true }
                val numText = numIdx.sortedBy { boxes[it].left }.joinToString("") { boxes[it].text.trim() }
                val denText = denIdx.sortedBy { boxes[it].left }.joinToString("") { boxes[it].text.trim() }
                fractionOutputs[i] = "\\frac{$numText}{$denText}" to
                    "<mfrac><mrow><mi>${xmlEsc(numText)}</mi></mrow><mrow><mi>${xmlEsc(denText)}</mi></mrow></mfrac>"
                structures.add("fraction")
            }
        }

        // Collect remaining tokens sorted left-to-right alongside resolved fractions
        data class TokenItem(val left: Float, val box: PositionedTextBox?, val latex: String, val mathMl: String)

        val stream = mutableListOf<TokenItem>()
        for ((barIdx, pair) in fractionOutputs) {
            stream.add(TokenItem(boxes[barIdx].left, boxes[barIdx], pair.first, pair.second))
        }
        val remaining = boxes.indices.filter { !used[it] }.sortedBy { boxes[it].left }
        var idx = 0
        while (idx < remaining.size) {
            val cur = boxes[remaining[idx]]
            val curTxt = cur.text.trim()

            // Check radical root symbol
            if ((curTxt == "√" || curTxt == "sqrt") && idx + 1 < remaining.size) {
                val inner = boxes[remaining[idx + 1]]
                structures.add("sqrt")
                stream.add(
                    TokenItem(
                        cur.left,
                        cur,
                        "\\sqrt{${inner.text.trim()}}",
                        "<msqrt><mi>${xmlEsc(inner.text.trim())}</mi></msqrt>"
                    )
                )
                idx += 2
                continue
            }

            // Check integral / summation upper & lower limits
            if (curTxt == "∫" || curTxt == "∑") {
                val cmd = if (curTxt == "∫") "\\int" else "\\sum"
                var subTxt = ""
                var supTxt = ""
                var advance = 1
                while (idx + advance < remaining.size && advance <= 2) {
                    val nxt = boxes[remaining[idx + advance]]
                    if (nxt.left <= cur.right + cur.width * 1.4f) {
                        if (nxt.centerY < cur.centerY - cur.height * 0.25f && supTxt.isEmpty()) {
                            supTxt = nxt.text.trim()
                            advance++
                            continue
                        } else if (nxt.centerY > cur.centerY + cur.height * 0.25f && subTxt.isEmpty()) {
                            subTxt = nxt.text.trim()
                            advance++
                            continue
                        }
                    }
                    break
                }
                if (subTxt.isNotEmpty() || supTxt.isNotEmpty()) {
                    structures.add(if (curTxt == "∫") "integral" else "summation")
                    val ltx = buildString {
                        append(cmd)
                        if (subTxt.isNotEmpty()) append("_{$subTxt}")
                        if (supTxt.isNotEmpty()) append("^{$supTxt}")
                    }
                    val mml = "<msubsup><mo>${xmlEsc(curTxt)}</mo><mi>${xmlEsc(subTxt)}</mi><mi>${xmlEsc(supTxt)}</mi></msubsup>"
                    stream.add(TokenItem(cur.left, cur, ltx, mml))
                    idx += advance
                    continue
                }
            }

            // Check superscript / subscript attachment on next box
            if (idx + 1 < remaining.size) {
                val nxt = boxes[remaining[idx + 1]]
                val dx = nxt.left - cur.right
                val closeHoriz = dx in -0.02f..max(0.06f, cur.width * 1.1f)
                val smaller = nxt.height <= cur.height * 0.88f
                if (closeHoriz && smaller && nxt.centerY < cur.centerY - cur.height * 0.22f) {
                    structures.add("superscript")
                    stream.add(
                        TokenItem(
                            cur.left,
                            cur,
                            "${curTxt}^{${nxt.text.trim()}}",
                            "<msup><mi>${xmlEsc(curTxt)}</mi><mn>${xmlEsc(nxt.text.trim())}</mn></msup>"
                        )
                    )
                    idx += 2
                    continue
                } else if (closeHoriz && smaller && nxt.centerY > cur.centerY + cur.height * 0.22f) {
                    structures.add("subscript")
                    stream.add(
                        TokenItem(
                            cur.left,
                            cur,
                            "${curTxt}_{${nxt.text.trim()}}",
                            "<msub><mi>${xmlEsc(curTxt)}</mi><mi>${xmlEsc(nxt.text.trim())}</mi></msub>"
                        )
                    )
                    idx += 2
                    continue
                }
            }

            stream.add(TokenItem(cur.left, cur, curTxt, "<mi>${xmlEsc(curTxt)}</mi>"))
            idx++
        }

        val ordered = stream.sortedBy { it.left }
        val latex = ordered.joinToString(" ") { it.latex }.replace("  ", " ").trim()
        val mathMl = "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mrow>${ordered.joinToString("") { it.mathMl }}</mrow></math>"
        return FormulaTopologyResult(latex, mathMl, structures.distinct())
    }

    // ------------------------------------------------------------------------
    // 4. PDF -> Word header1.xml / footer1.xml Detection & OOXML Writer
    // ------------------------------------------------------------------------

    fun detectRunningHeaderFooter(pagesLines: List<List<String>>): RunningHeaderFooterSplit {
        if (pagesLines.size < 2) {
            return RunningHeaderFooterSplit("", "", pagesLines)
        }
        fun normalizeRunning(s: String): String = s.trim()
            .replace(Regex("""第\s*\d+\s*页(?:\s*/\s*共\s*\d+\s*页)?"""), "#PAGE#")
            .replace(Regex("""(?i)page\s+\d+(?:\s+of\s+\d+)?"""), "#PAGE#")
            .replace(Regex("""^[-—\s]*\d+[-—\s]*$"""), "#PAGE#")

        val topCandidates = pagesLines.mapNotNull { it.firstOrNull()?.trim()?.takeIf { l -> l.isNotEmpty() } }
        val bottomCandidates = pagesLines.mapNotNull { it.lastOrNull()?.trim()?.takeIf { l -> l.isNotEmpty() } }

        val topNormCounts = topCandidates.groupingBy { normalizeRunning(it) }.eachCount()
        val botNormCounts = bottomCandidates.groupingBy { normalizeRunning(it) }.eachCount()

        val threshold = max(2, (pagesLines.size * 0.6).roundToInt())
        val topWinNorm = topNormCounts.entries.maxByOrNull { it.value }?.takeIf { it.value >= threshold }?.key
        val botWinNorm = botNormCounts.entries.maxByOrNull { it.value }?.takeIf { it.value >= threshold }?.key

        val detectedHeader = if (topWinNorm != null) {
            topCandidates.first { normalizeRunning(it) == topWinNorm }.replace(Regex("""\d+"""), "").trim().ifEmpty { topWinNorm }
        } else ""
        val detectedFooter = if (botWinNorm != null) {
            bottomCandidates.first { normalizeRunning(it) == botWinNorm }
        } else ""

        val cleaned = pagesLines.map { lines ->
            val m = lines.toMutableList()
            if (topWinNorm != null && m.isNotEmpty() && normalizeRunning(m.first()) == topWinNorm) {
                m.removeAt(0)
            }
            if (botWinNorm != null && m.isNotEmpty() && normalizeRunning(m.last()) == botWinNorm) {
                m.removeAt(m.lastIndex)
            }
            m
        }
        return RunningHeaderFooterSplit(detectedHeader, detectedFooter, cleaned)
    }

    fun buildDocxWithHeaderFooter(
        title: String,
        pagesLines: List<List<String>>,
        explicitHeader: String = "",
        explicitFooter: String = ""
    ): ByteArray {
        val split = detectRunningHeaderFooter(pagesLines)
        val headerText = explicitHeader.ifBlank { split.detectedHeader }
        val footerText = explicitFooter.ifBlank { split.detectedFooter }

        val bodyXml = buildString {
            for ((pIdx, lines) in split.cleanedPageBodies.withIndex()) {
                if (pIdx > 0) append("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>")
                for (line in lines) {
                    append("<w:p><w:r><w:t xml:space=\"preserve\">${xmlEsc(line)}</w:t></w:r></w:p>")
                }
            }
        }
        val headerXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:rPr><w:color w:val="64748B"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">${xmlEsc(headerText.ifBlank { title })}</w:t></w:r></w:p>
</w:hdr>"""
        val footerXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:color w:val="64748B"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">${xmlEsc(footerText.ifBlank { "第 " })}</w:t></w:r><w:fldSimple w:instr=" PAGE "/><w:r><w:t xml:space="preserve"> 页</w:t></w:r></w:p>
</w:ftr>"""

        val contentTypes = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>
  <Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>
</Types>"""
        val rootRels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"""
        val docRels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdHdr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdFtr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
</Relationships>"""
        val docXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    $bodyXml
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdHdr1"/>
      <w:footerReference w:type="default" r:id="rIdFtr1"/>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/>
    </w:sectPr>
  </w:body>
</w:document>"""

        return buildZipMap(
            linkedMapOf(
                "[Content_Types].xml" to contentTypes.toByteArray(StandardCharsets.UTF_8),
                "_rels/.rels" to rootRels.toByteArray(StandardCharsets.UTF_8),
                "word/_rels/document.xml.rels" to docRels.toByteArray(StandardCharsets.UTF_8),
                "word/header1.xml" to headerXml.toByteArray(StandardCharsets.UTF_8),
                "word/footer1.xml" to footerXml.toByteArray(StandardCharsets.UTF_8),
                "word/document.xml" to docXml.toByteArray(StandardCharsets.UTF_8)
            )
        )
    }

    // ------------------------------------------------------------------------
    // 5. Projector / Blackboard -> Editable .pptx Purifier
    // ------------------------------------------------------------------------

    fun purifyBoardCapture(
        rgba: RgbaImageBuffer,
        ocrLines: List<String>,
        mode: BoardCaptureMode = BoardCaptureMode.AUTO
    ): PurifiedBoardSlide {
        val total = rgba.width * rgba.height
        var lumaSum = 0.0
        for (i in 0 until total) {
            val r = rgba.rgba[i * 4].toInt() and 0xFF
            val g = rgba.rgba[i * 4 + 1].toInt() and 0xFF
            val b = rgba.rgba[i * 4 + 2].toInt() and 0xFF
            lumaSum += 0.299 * r + 0.587 * g + 0.114 * b
        }
        val avgLuma = if (total > 0) lumaSum / total else 128.0
        val resolvedMode = if (mode == BoardCaptureMode.AUTO) {
            if (avgLuma < 112.0) BoardCaptureMode.DARK_BLACKBOARD else BoardCaptureMode.PROJECTOR_SLIDE
        } else mode

        val out = ByteArray(rgba.rgba.size)
        for (i in 0 until total) {
            var r = (rgba.rgba[i * 4].toInt() and 0xFF).toFloat()
            var g = (rgba.rgba[i * 4 + 1].toInt() and 0xFF).toFloat()
            var b = (rgba.rgba[i * 4 + 2].toInt() and 0xFF).toFloat()

            if (resolvedMode == BoardCaptureMode.DARK_BLACKBOARD) {
                // Invert blackboard / greenboard dark background into crisp white note paper while preserving chalk colors
                val luma = 0.299f * r + 0.587f * g + 0.114f * b
                if (luma < 95f) {
                    r = 250f; g = 251f; b = 252f
                } else {
                    val inkStrength = ((luma - 95f) / 160f).coerceIn(0f, 1f)
                    r = (250f - inkStrength * (250f - (255f - r) * 0.4f)).coerceIn(15f, 250f)
                    g = (251f - inkStrength * (251f - (255f - g) * 0.4f)).coerceIn(23f, 251f)
                    b = (252f - inkStrength * (252f - (255f - b) * 0.4f)).coerceIn(42f, 252f)
                }
            } else {
                // Projector slide glare suppression & contrast stretch
                r = (((r - 18f) * 1.18f)).coerceIn(0f, 255f)
                g = (((g - 18f) * 1.18f)).coerceIn(0f, 255f)
                b = (((b - 18f) * 1.18f)).coerceIn(0f, 255f)
                if (r > 232f && g > 232f && b > 232f) {
                    r = 255f; g = 255f; b = 255f
                }
            }
            out[i * 4] = r.roundToInt().toByte()
            out[i * 4 + 1] = g.roundToInt().toByte()
            out[i * 4 + 2] = b.roundToInt().toByte()
            out[i * 4 + 3] = 0xFF.toByte()
        }

        val cleanLines = ocrLines.map { it.trim() }.filter { it.isNotEmpty() }
        val title = cleanLines.firstOrNull() ?: "课堂板书/投影提纯页"
        val bullets = if (cleanLines.size > 1) cleanLines.drop(1) else emptyList()
        return PurifiedBoardSlide(
            title = title,
            bullets = bullets,
            detectedMode = resolvedMode,
            purifiedRgba = RgbaImageBuffer(out, rgba.width, rgba.height)
        )
    }

    fun buildPurifiedBoardPptx(slides: List<PurifiedBoardSlide>): ByteArray {
        val safeSlides = if (slides.isEmpty()) {
            listOf(PurifiedBoardSlide("提纯幻灯片", emptyList(), BoardCaptureMode.PROJECTOR_SLIDE, RgbaImageBuffer(ByteArray(4), 1, 1)))
        } else slides

        val entries = LinkedHashMap<String, ByteArray>()
        val contentTypes = buildString {
            append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">""")
            append("""<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>""")
            append("""<Default Extension="xml" ContentType="application/xml"/>""")
            append("""<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>""")
            for (i in safeSlides.indices) {
                append("""<Override PartName="/ppt/slides/slide${i + 1}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>""")
            }
            append("</Types>")
        }
        val rootRels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"""
        val presXml = buildString {
            append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:sldIdLst>""")
            for (i in safeSlides.indices) append("""<p:sldId id="${256 + i}" r:id="rIdSlide${i + 1}"/>""")
            append("""</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>""")
        }
        val presRels = buildString {
            append("""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">""")
            for (i in safeSlides.indices) {
                append("""<Relationship Id="rIdSlide${i + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide${i + 1}.xml"/>""")
            }
            append("</Relationships>")
        }
        entries["[Content_Types].xml"] = contentTypes.toByteArray(StandardCharsets.UTF_8)
        entries["_rels/.rels"] = rootRels.toByteArray(StandardCharsets.UTF_8)
        entries["ppt/presentation.xml"] = presXml.toByteArray(StandardCharsets.UTF_8)
        entries["ppt/_rels/presentation.xml.rels"] = presRels.toByteArray(StandardCharsets.UTF_8)

        for ((idx, slide) in safeSlides.withIndex()) {
            val bulletsXml = slide.bullets.joinToString("") { b ->
                """<a:p><a:r><a:rPr lang="zh-CN" sz="2000"><a:solidFill><a:srgbClr val="1E293B"/></a:solidFill></a:rPr><a:t>• ${xmlEsc(b)}</a:t></a:r></a:p>"""
            }
            val slideXml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      <p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
        <p:spPr><a:xfrm><a:off x="685800" y="457200"/><a:ext cx="10820400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
        <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="zh-CN" sz="3200" b="1"><a:solidFill><a:srgbClr val="0F172A"/></a:solidFill></a:rPr><a:t>${xmlEsc(slide.title)}</a:t></a:r></a:p></p:txBody>
      </p:sp>
      <p:sp><p:nvSpPr><p:cNvPr id="3" name="Body"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
        <p:spPr><a:xfrm><a:off x="685800" y="1554480"/><a:ext cx="10820400" cy="4800000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
        <p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>$bulletsXml</p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sld>"""
            entries["ppt/slides/slide${idx + 1}.xml"] = slideXml.toByteArray(StandardCharsets.UTF_8)
        }
        return buildZipMap(entries)
    }

    // ------------------------------------------------------------------------
    // 6. Book Page-Number Auto-Reorder & Missing-Page Gap Diagnostics
    // ------------------------------------------------------------------------

    fun reorderScannedBookPages(pageTexts: List<String>): BookReorderResult {
        val entries = pageTexts.mapIndexed { idx, txt ->
            val lines = txt.replace("\r\n", "\n").split('\n').map { it.trim() }.filter { it.isNotEmpty() }
            val edgeCandidates = buildList {
                if (lines.isNotEmpty()) add(lines.first())
                if (lines.size > 1) add(lines.last())
            }
            var detectedNum: Int? = null
            var isRoman = false
            var rawMarker = ""
            for (cand in edgeCandidates) {
                val parsed = parsePrintedPageNumber(cand)
                if (parsed != null) {
                    detectedNum = parsed.first
                    isRoman = parsed.second
                    rawMarker = cand
                    break
                }
            }
            BookPageReorderEntry(idx, detectedNum, isRoman, rawMarker)
        }

        val sorted = entries.sortedWith(
            compareBy<BookPageReorderEntry>(
                { if (it.detectedPageNumber == null) 2 else if (it.isRoman) 0 else 1 },
                { it.detectedPageNumber ?: Int.MAX_VALUE },
                { it.originalIndex }
            )
        )
        val orderedIndices = sorted.map { it.originalIndex }
        val arabicNums = entries.filter { !it.isRoman }.mapNotNull { it.detectedPageNumber }.distinct().sorted()
        val missing = mutableListOf<Int>()
        if (arabicNums.size >= 2) {
            for (n in arabicNums.first()..arabicNums.last()) {
                if (n !in arabicNums) missing.add(n)
            }
        }
        val swapped = orderedIndices.indices.count { orderedIndices[it] != it }
        return BookReorderResult(orderedIndices, sorted, missing, swapped)
    }

    private fun parsePrintedPageNumber(line: String): Pair<Int, Boolean>? {
        val t = line.trim()
        Regex("""^第\s*(\d{1,5})\s*页""").find(t)?.let {
            return it.groupValues[1].toInt() to false
        }
        Regex("""^(?i)(?:page|p\.?)\s*(\d{1,5})$""").find(t)?.let {
            return it.groupValues[1].toInt() to false
        }
        Regex("""^[-—·•\s]*(\d{1,5})[-—·•\s]*$""").find(t)?.let {
            return it.groupValues[1].toInt() to false
        }
        Regex("""^[-—\s]*([ivxlcdmIVXLCDM]{1,7})[-—\s]*$""").find(t)?.let { m ->
            val v = parseRomanNumeral(m.groupValues[1])
            if (v in 1..200) return v to true
        }
        return null
    }

    private fun parseRomanNumeral(raw: String): Int {
        val map = mapOf('I' to 1, 'V' to 5, 'X' to 10, 'L' to 50, 'C' to 100, 'D' to 500, 'M' to 1000)
        val s = raw.uppercase(Locale.ROOT)
        var total = 0
        var prev = 0
        for (i in s.length - 1 downTo 0) {
            val v = map[s[i]] ?: return 0
            total = if (v < prev) total - v else total + v
            prev = v
        }
        return total
    }

    // ------------------------------------------------------------------------
    // Shared PDF & ZIP Helper Functions
    // ------------------------------------------------------------------------

    private fun extractLastStartXref(ascii: String): Int {
        val matches = Regex("""startxref\s+(\d+)""").findAll(ascii).toList()
        return matches.lastOrNull()?.groupValues?.get(1)?.toIntOrNull() ?: 0
    }

    private fun extractTrailerRef(ascii: String, key: String): Int? {
        val matches = Regex("""$key\s+(\d+)\s+0\s+R""").findAll(ascii).toList()
        return matches.lastOrNull()?.groupValues?.get(1)?.toIntOrNull()
    }

    private fun extractTrailerInt(ascii: String, key: String): Int? {
        val matches = Regex("""$key\s+(\d+)""").findAll(ascii).toList()
        return matches.lastOrNull()?.groupValues?.get(1)?.toIntOrNull()
    }

    private fun findMaxObjectNumber(ascii: String): Int =
        Regex("""(\d+)\s+0\s+obj\b""").findAll(ascii).mapNotNull { it.groupValues[1].toIntOrNull() }.maxOrNull() ?: 1

    private fun findPageObjectNumbers(ascii: String): List<Int> {
        val objRegex = Regex("""(\d+)\s+0\s+obj\s*<<(.*?)>>""", setOf(RegexOption.DOT_MATCHES_ALL))
        val out = mutableListOf<Int>()
        for (m in objRegex.findAll(ascii)) {
            val body = m.groupValues[2]
            if (Regex("""/Type\s*/Page\b""").containsMatchIn(body)) {
                m.groupValues[1].toIntOrNull()?.let { out.add(it) }
            }
        }
        return out.distinct()
    }

    private fun extractObjectDictBody(ascii: String, objNum: Int): String? {
        val rx = Regex("""\b$objNum\s+0\s+obj\s*<<(.*?)>>""", setOf(RegexOption.DOT_MATCHES_ALL))
        return rx.findAll(ascii).lastOrNull()?.groupValues?.get(1)?.trim()
    }

    private fun writeIncrementalXrefAndTrailer(
        out: ByteArrayOutputStream,
        entries: Map<Int, Int>,
        newSize: Int,
        rootObjNum: Int,
        prevXref: Int
    ) {
        val xrefStart = out.size()
        writeAscii(out, "xref\n")
        for (objNum in entries.keys.sorted()) {
            val off = entries[objNum] ?: continue
            writeAscii(out, "$objNum 1\n")
            writeAscii(out, String.format(Locale.US, "%010d 00000 n \n", off))
        }
        val prevPart = if (prevXref > 0) " /Prev $prevXref" else ""
        writeAscii(
            out,
            "trailer\n<< /Size $newSize /Root $rootObjNum 0 R$prevPart >>\nstartxref\n$xrefStart\n%%EOF\n"
        )
    }

    private fun writeAscii(out: ByteArrayOutputStream, s: String) {
        out.write(s.toByteArray(StandardCharsets.ISO_8859_1))
    }

    private fun escapePdfLiteral(s: String): String = s
        .replace("\\", "\\\\")
        .replace("(", "\\(")
        .replace(")", "\\)")
        .replace("\r", " ")
        .replace("\n", " ")

    private fun fmtPt(v: Float): String = String.format(Locale.US, "%.2f", v)

    private fun hexToBytes(hex: String): ByteArray {
        val clean = if (hex.length % 2 == 1) hex + "0" else hex
        val out = ByteArray(clean.length / 2)
        for (i in out.indices) {
            out[i] = clean.substring(i * 2, i * 2 + 2).toInt(16).toByte()
        }
        return out
    }

    private fun xmlEsc(s: String): String = s
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;")
        .replace("'", "&apos;")

    private fun buildZipMap(files: Map<String, ByteArray>): ByteArray {
        val baos = ByteArrayOutputStream()
        ZipOutputStream(baos).use { zos ->
            for ((path, data) in files) {
                zos.putNextEntry(ZipEntry(path))
                zos.write(data)
                zos.closeEntry()
            }
        }
        return baos.toByteArray()
    }
}
