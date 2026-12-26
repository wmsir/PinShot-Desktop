package cn.fwpt.pinshot.mobile.core

import org.json.JSONArray
import org.json.JSONObject
import org.w3c.dom.Element
import org.w3c.dom.Node
import org.xml.sax.InputSource
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.StringReader
import java.net.URLDecoder
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.security.SecureRandom
import java.time.Instant
import java.util.Base64
import java.util.Locale
import java.util.zip.ZipInputStream
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// ============================================================================
// Pure-JVM Advanced Document Scanner, Formula/Book/Layout/Reverse-Office,
// Visual PDF Edit, OAuth 2.0 PKCE + DocVault Sync, and 4 Vertical Pro Tools
// (100% Pure JVM — ZERO android.* dependencies)
// ============================================================================

data class TableMergedRegion(
    val startRow: Int,
    val startCol: Int,
    val rowSpan: Int = 1,
    val colSpan: Int = 1
) {
    val endRowExclusive: Int get() = startRow + max(1, rowSpan)
    val endColExclusive: Int get() = startCol + max(1, colSpan)
    val isMultiCell: Boolean get() = rowSpan > 1 || colSpan > 1
}

enum class FormulaKind(val label: String) {
    MATH("数学公式"),
    CHEMICAL("化学方程式")
}

data class RecognizedFormula(
    val rawText: String,
    val kind: FormulaKind,
    val latex: String,
    val mathMl: String,
    val ommlXml: String,
    val bounds: OcrLineBox? = null
)

data class BookSpreadSplitResult(
    val leftRgba: ByteArray,
    val leftWidth: Int,
    val leftHeight: Int,
    val rightRgba: ByteArray,
    val rightWidth: Int,
    val rightHeight: Int,
    val spineX: Int,
    val confidence: Float
)

enum class OfficeFormatKind(val ext: String, val label: String) {
    DOCX("docx", "Word 文档"),
    XLSX("xlsx", "Excel 表格"),
    PPTX("pptx", "PPT 演示文稿")
}

data class ParsedDocxParagraph(
    val text: String,
    val headingLevel: Int = 0,
    val bold: Boolean = false,
    val fontSizePt: Float = 11f,
    val colorHex: String = "#0F172A",
    val alignCenter: Boolean = false,
    val isFormula: Boolean = false,
    val pageBreakBefore: Boolean = false
)

data class ParsedOfficeImage(
    val bytes: ByteArray,
    val mimeType: String = "image/jpeg",
    val widthPt: Float = 0f,
    val heightPt: Float = 0f,
    val xPt: Float = 0f,
    val yPt: Float = 0f
)

data class ParsedOfficeSheet(
    val name: String,
    val table: RecognizedTable
)

data class ParsedPptxTextShape(
    val text: String,
    val xPt: Float,
    val yPt: Float,
    val widthPt: Float,
    val heightPt: Float,
    val fontSizePt: Float = 16f,
    val bold: Boolean = false,
    val colorHex: String = "#0F172A",
    val hasWhiteBackdrop: Boolean = false
)

data class ParsedPptxSlide(
    val index: Int,
    val widthPt: Float,
    val heightPt: Float,
    val shapes: List<ParsedPptxTextShape>,
    val images: List<ParsedOfficeImage>,
    val tables: List<RecognizedTable> = emptyList()
)

data class ParsedOfficeDocument(
    val format: OfficeFormatKind,
    val title: String,
    val twoColumnLayout: Boolean = false,
    val paragraphs: List<ParsedDocxParagraph> = emptyList(),
    val tables: List<RecognizedTable> = emptyList(),
    val images: List<ParsedOfficeImage> = emptyList(),
    val sheets: List<ParsedOfficeSheet> = emptyList(),
    val slides: List<ParsedPptxSlide> = emptyList()
)

enum class OfficialSealShape(val label: String) {
    CIRCULAR("圆形公章"),
    OVAL("椭圆专用章")
}

data class OfficialSealConfig(
    val shape: OfficialSealShape = OfficialSealShape.CIRCULAR,
    val topUnitText: String = "瞬贴文档核验专用章",
    val bottomLabelText: String = "合同审阅章",
    val centerCodeText: String = "",
    val showCenterStar: Boolean = true,
    val colorHex: String = "#D92D20"
)

enum class PdfMarkupKind(val label: String) {
    WHITEOUT_REPLACE("涂改液改字"),
    HIGHLIGHT("荧光高亮"),
    UNDERLINE("下划线"),
    OFFICIAL_SEAL("电子红章")
}

data class PdfPageMarkupAnnotation(
    val id: String,
    val kind: PdfMarkupKind,
    val leftNorm: Float,
    val topNorm: Float,
    val rightNorm: Float,
    val bottomNorm: Float,
    val replacementText: String = "",
    val textSizeSp: Float = 13f,
    val colorHex: String = "#0F172A",
    val sealConfig: OfficialSealConfig? = null
)

data class PdfVisualPageState(
    val originalPageIndex: Int,
    val rotationDeg: Int = 0,
    val deleted: Boolean = false,
    val annotations: List<PdfPageMarkupAnnotation> = emptyList()
)

enum class CloudOAuthProvider(
    val wireName: String,
    val label: String,
    val authorizeEndpoint: String,
    val tokenEndpoint: String,
    val defaultScopes: List<String>
) {
    ALIYUN_DRIVE(
        wireName = "aliyun_drive",
        label = "阿里云盘",
        authorizeEndpoint = "https://openapi.alipan.com/oauth/authorize",
        tokenEndpoint = "https://openapi.alipan.com/oauth/access_token",
        defaultScopes = listOf("user:base", "file:all:read", "file:all:write")
    ),
    BAIDU_NETDISK(
        wireName = "baidu_netdisk",
        label = "百度网盘",
        authorizeEndpoint = "https://openapi.baidu.com/oauth/2.0/authorize",
        tokenEndpoint = "https://openapi.baidu.com/oauth/2.0/token",
        defaultScopes = listOf("basic", "netdisk")
    ),
    ONE_DRIVE(
        wireName = "one_drive",
        label = "OneDrive",
        authorizeEndpoint = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        tokenEndpoint = "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        defaultScopes = listOf("Files.ReadWrite", "offline_access", "User.Read")
    ),
    QUARK_DRIVE(
        wireName = "quark_drive",
        label = "夸克网盘",
        authorizeEndpoint = "https://pan.quark.cn/oauth/authorize",
        tokenEndpoint = "https://pan.quark.cn/oauth/token",
        defaultScopes = listOf("file:read", "file:write")
    ),
    TIANYI_CLOUD(
        wireName = "tianyi_cloud",
        label = "天翼云盘",
        authorizeEndpoint = "https://open.e.189.cn/api/logbox/oauth2/authorize.do",
        tokenEndpoint = "https://open.e.189.cn/api/logbox/oauth2/accessToken.do",
        defaultScopes = listOf("cloud_read", "cloud_write")
    ),
    DRIVE_115(
        wireName = "drive_115",
        label = "115 网盘",
        authorizeEndpoint = "https://passportapi.115.com/open/authorize",
        tokenEndpoint = "https://passportapi.115.com/open/authCodeToToken",
        defaultScopes = listOf("basic", "file")
    ),
    GOOGLE_DRIVE(
        wireName = "google_drive",
        label = "Google Drive",
        authorizeEndpoint = "https://accounts.google.com/o/oauth2/v2/auth",
        tokenEndpoint = "https://oauth2.googleapis.com/token",
        defaultScopes = listOf("https://www.googleapis.com/auth/drive.file", "https://www.googleapis.com/auth/drive.readonly")
    ),
    DROPBOX(
        wireName = "dropbox",
        label = "Dropbox",
        authorizeEndpoint = "https://www.dropbox.com/oauth2/authorize",
        tokenEndpoint = "https://api.dropboxapi.com/oauth2/token",
        defaultScopes = listOf("files.metadata.read", "files.content.read", "files.content.write")
    );

    companion object {
        fun fromKind(kind: MediaSourceKind): CloudOAuthProvider? = when (kind) {
            MediaSourceKind.ALIYUN_DRIVE -> ALIYUN_DRIVE
            MediaSourceKind.BAIDU_NETDISK -> BAIDU_NETDISK
            MediaSourceKind.ONE_DRIVE -> ONE_DRIVE
            MediaSourceKind.QUARK_DRIVE -> QUARK_DRIVE
            MediaSourceKind.TIANYI_CLOUD -> TIANYI_CLOUD
            MediaSourceKind.DRIVE_115 -> DRIVE_115
            MediaSourceKind.GOOGLE_DRIVE -> GOOGLE_DRIVE
            MediaSourceKind.DROPBOX -> DROPBOX
            else -> null
        }
    }
}

data class CloudOAuthPkceSession(
    val provider: CloudOAuthProvider,
    val clientId: String,
    val redirectUri: String,
    val state: String,
    val codeVerifier: String,
    val codeChallenge: String,
    val authorizeUrl: String,
    val createdAtMs: Long
)

data class CloudOAuthTokenBundle(
    val provider: CloudOAuthProvider,
    val accessToken: String,
    val refreshToken: String,
    val expiresAtMs: Long,
    val tokenType: String = "Bearer",
    val scope: String = "",
    val clientId: String = "",
    val clientSecret: String = "",
    val redirectUri: String = ""
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("provider", provider.wireName)
        put("accessToken", accessToken)
        put("refreshToken", refreshToken)
        put("expiresAtMs", expiresAtMs)
        put("tokenType", tokenType)
        put("scope", scope)
        put("clientId", clientId)
        put("clientSecret", clientSecret)
        put("redirectUri", redirectUri)
    }

    companion object {
        fun fromJson(raw: String): CloudOAuthTokenBundle? = runCatching {
            if (raw.isBlank()) return null
            val o = JSONObject(raw)
            val wire = o.optString("provider", "")
            val prov = CloudOAuthProvider.entries.firstOrNull { it.wireName.equals(wire, ignoreCase = true) }
                ?: return null
            val access = o.optString("accessToken", "").trim()
            if (access.isEmpty()) return null
            CloudOAuthTokenBundle(
                provider = prov,
                accessToken = access,
                refreshToken = o.optString("refreshToken", "").trim(),
                expiresAtMs = o.optLong("expiresAtMs", 0L),
                tokenType = o.optString("tokenType", "Bearer").ifBlank { "Bearer" },
                scope = o.optString("scope", ""),
                clientId = o.optString("clientId", ""),
                clientSecret = o.optString("clientSecret", ""),
                redirectUri = o.optString("redirectUri", "")
            )
        }.getOrNull()
    }
}

enum class VaultSyncActionKind {
    UPLOAD_TO_CLOUD,
    DOWNLOAD_TO_LOCAL,
    SKIP_UP_TO_DATE,
    UPLOAD_CONFLICT_COPY
}

data class LocalVaultSyncFile(
    val fileName: String,
    val localPath: String,
    val sizeBytes: Long,
    val modifiedMs: Long,
    val mimeType: String
)

data class VaultSyncPlanItem(
    val fileName: String,
    val action: VaultSyncActionKind,
    val localFile: LocalVaultSyncFile? = null,
    val remoteItem: CloudDriveDocItem? = null,
    val targetFileName: String = fileName
)

data class DocVaultSyncReport(
    val vaultDir: String,
    val uploadedCount: Int,
    val downloadedCount: Int,
    val skippedCount: Int,
    val conflictCount: Int,
    val summary: String
)

data class ElectronicInvoiceRecord(
    val id: String,
    val sourceName: String,
    val invoiceCode: String,
    val invoiceNumber: String,
    val issueDate: String,
    val buyerName: String,
    val buyerTaxId: String,
    val sellerName: String,
    val sellerTaxId: String,
    val itemSummary: String,
    val amountExclTax: Double,
    val taxAmount: Double,
    val totalWithTax: Double,
    val checkCode: String,
    val taxMathValid: Boolean,
    val isDuplicate: Boolean = false,
    val auditNote: String = ""
)

data class InvoiceAuditSummary(
    val records: List<ElectronicInvoiceRecord>,
    val validCount: Int,
    val duplicateCount: Int,
    val mathMismatchCount: Int,
    val totalAmountExclTax: Double,
    val totalTaxAmount: Double,
    val totalAmountWithTax: Double
)

enum class ContractDiffKind {
    UNCHANGED,
    REMOVED,
    ADDED,
    MODIFIED
}

data class ContractDiffSegment(
    val text: String,
    val kind: ContractDiffKind
)

data class ContractDiffClauseRow(
    val clauseIndex: Int,
    val kind: ContractDiffKind,
    val originalText: String,
    val revisedText: String,
    val originalSegments: List<ContractDiffSegment>,
    val revisedSegments: List<ContractDiffSegment>,
    val isHighRisk: Boolean,
    val riskReason: String = ""
)

data class ContractDiffReport(
    val originalTitle: String,
    val revisedTitle: String,
    val similarityPct: Int,
    val addedCharCount: Int,
    val removedCharCount: Int,
    val modifiedClauseCount: Int,
    val highRiskAlerts: List<String>,
    val rows: List<ContractDiffClauseRow>
)

enum class ObjectCountPreset(val label: String, val unitName: String) {
    STEEL_PIPE("钢管清点", "根"),
    TIMBER_LOG("原木清点", "根"),
    PILL_CAPSULE("药片清点", "粒"),
    HARDWARE_PART("零件清点", "个")
}

data class DetectedObjectMarker(
    val index: Int,
    val xNorm: Float,
    val yNorm: Float,
    val radiusNorm: Float,
    val confidence: Float = 0.9f,
    val manual: Boolean = false
)

data class BusinessCardProfile(
    val fullName: String,
    val title: String = "",
    val organization: String = "",
    val mobilePhones: List<String> = emptyList(),
    val workPhones: List<String> = emptyList(),
    val emails: List<String> = emptyList(),
    val website: String = "",
    val address: String = "",
    val note: String = ""
)

// ============================================================================
// 1. Math & Chemical Formula Spatial 2D + AST Parser (LaTeX / MathML / OMML)
// ============================================================================
object MathChemFormulaEngine {

    private sealed class MathNode {
        data class Symbol(val text: String, val isOperator: Boolean = false, val isNumber: Boolean = false) : MathNode()
        data class Row(val children: List<MathNode>) : MathNode()
        data class Fraction(val num: MathNode, val den: MathNode) : MathNode()
        data class Sup(val base: MathNode, val sup: MathNode) : MathNode()
        data class Sub(val base: MathNode, val sub: MathNode) : MathNode()
        data class SubSup(val base: MathNode, val sub: MathNode, val sup: MathNode) : MathNode()
        data class Sqrt(val radicand: MathNode, val degree: MathNode? = null) : MathNode()
        data class Nary(val symbol: String, val latexCmd: String, val sub: MathNode?, val sup: MathNode?, val body: MathNode) : MathNode()
        data class Matrix(val rows: List<List<MathNode>>, val leftDelim: String = "(", val rightDelim: String = ")") : MathNode()
    }

    private val GREEK_TO_LATEX = mapOf(
        "α" to "\\alpha", "β" to "\\beta", "γ" to "\\gamma", "δ" to "\\delta",
        "ε" to "\\epsilon", "θ" to "\\theta", "λ" to "\\lambda", "μ" to "\\mu",
        "π" to "\\pi", "ρ" to "\\rho", "σ" to "\\sigma", "τ" to "\\tau",
        "φ" to "\\phi", "ω" to "\\omega", "Δ" to "\\Delta", "Σ" to "\\Sigma",
        "Ω" to "\\Omega", "Π" to "\\Pi", "∞" to "\\infty", "±" to "\\pm",
        "×" to "\\times", "÷" to "\\div", "≤" to "\\leq", "≥" to "\\geq",
        "≠" to "\\neq", "≈" to "\\approx", "→" to "\\rightarrow", "⇌" to "\\rightleftharpoons",
        "↑" to "\\uparrow", "↓" to "\\downarrow", "·" to "\\cdot", "∂" to "\\partial",
        "∇" to "\\nabla", "∈" to "\\in"
    )

    private val LATEX_CMD_TO_UNICODE = mapOf(
        "alpha" to "α", "beta" to "β", "gamma" to "γ", "delta" to "δ",
        "epsilon" to "ε", "theta" to "θ", "lambda" to "λ", "mu" to "μ",
        "pi" to "π", "rho" to "ρ", "sigma" to "σ", "tau" to "τ",
        "phi" to "φ", "omega" to "ω", "Delta" to "Δ", "Sigma" to "Σ",
        "Omega" to "Ω", "Pi" to "Π", "infty" to "∞", "pm" to "±",
        "times" to "×", "div" to "÷", "leq" to "≤", "le" to "≤",
        "geq" to "≥", "ge" to "≥", "neq" to "≠", "ne" to "≠",
        "approx" to "≈", "rightarrow" to "→", "to" to "→",
        "rightleftharpoons" to "⇌", "uparrow" to "↑", "downarrow" to "↓",
        "cdot" to "·", "partial" to "∂", "nabla" to "∇", "in" to "∈"
    )

    private val UNICODE_SUP_MAP = mapOf(
        '⁰' to '0', '¹' to '1', '²' to '2', '³' to '3', '⁴' to '4',
        '⁵' to '5', '⁶' to '6', '⁷' to '7', '⁸' to '8', '⁹' to '9',
        '⁺' to '+', '⁻' to '-', 'ⁿ' to 'n'
    )

    private val UNICODE_SUB_MAP = mapOf(
        '₀' to '0', '₁' to '1', '₂' to '2', '₃' to '3', '₄' to '4',
        '₅' to '5', '₆' to '6', '₇' to '7', '₈' to '8', '₉' to '9',
        '₊' to '+', '₋' to '-'
    )

    private val CHEM_ELEMENTS = setOf(
        "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne",
        "Na", "Mg", "Al", "Si", "P", "S", "Cl", "Ar", "K", "Ca",
        "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn",
        "Br", "Ag", "Sn", "I", "Ba", "Pt", "Au", "Hg", "Pb"
    )

    private fun escapeXml(raw: String): String {
        val sb = StringBuilder(raw.length + 8)
        for (c in raw) {
            when (c) {
                '&' -> sb.append("&amp;")
                '<' -> sb.append("&lt;")
                '>' -> sb.append("&gt;")
                '"' -> sb.append("&quot;")
                '\'' -> sb.append("&apos;")
                else -> if (c.code >= 0x20 || c == '\t' || c == '\n') sb.append(c)
            }
        }
        return sb.toString()
    }

    fun isChemicalEquation(raw: String): Boolean {
        val t = raw.trim()
        if (t.length < 3) return false
        if (t.contains("\\frac") || t.contains("\\int") || t.contains("\\sqrt") || t.contains("∫") || t.contains("√")) {
            return false
        }
        val hasArrow = t.contains("->") || t.contains("→") || t.contains("⇌") ||
            t.contains("<=>") || t.contains("===") || t.contains("↑") || t.contains("↓")
        val tokenHits = Regex("""([A-Z][a-z]?)(\d*)""").findAll(t).toList()
        val elemCount = tokenHits.count { it.groupValues[1] in CHEM_ELEMENTS }
        val compoundHits = Regex("""(?:[A-Z][a-z]?\d+){1,}|(?:[A-Z][a-z]?){2,}\d*""").findAll(t)
            .count { m ->
                val subTokens = Regex("""[A-Z][a-z]?""").findAll(m.value).map { it.value }.toList()
                subTokens.isNotEmpty() && subTokens.all { it in CHEM_ELEMENTS }
            }
        return (hasArrow && elemCount >= 2) || (compoundHits >= 2 && (t.contains("+") || t.contains("=")))
    }

    fun isLikelyFormulaLine(raw: String): Boolean {
        val t = raw.trim()
        if (t.length < 3) return false
        val cjkCount = t.count { it.code in 0x4E00..0x9FFF }
        if (cjkCount > 3 && !t.contains("=")) return false
        if (isChemicalEquation(t)) return true
        val mathSignals = listOf(
            "\\frac", "\\sqrt", "\\int", "\\sum", "\\begin{", "∫", "∑", "√",
            "^", "_", "²", "³", "₁", "₂", "≤", "≥", "≠", "±", "∞", "→", "⇌"
        )
        if (mathSignals.any { t.contains(it) }) return true
        val hasEq = t.contains('=') && Regex("""[A-Za-z0-9)\]]\s*=\s*[-+A-Za-z0-9(\[√∫]""").containsMatchIn(t)
        val hasFracSlash = Regex("""\([^()]+\)\s*/\s*\([^()]+\)|[A-Za-z0-9]+\s*/\s*[A-Za-z0-9+]+""").containsMatchIn(t)
        return hasEq || hasFracSlash
    }

    private fun normalizeChemicalToExpr(raw: String): String {
        var work = normalizeUnicodeSubSup(raw.trim())
            .replace("<=>", " ⇌ ")
            .replace("===", " = ")
            .replace("->", " → ")
        // Convert element trailing digits (e.g. H2O -> H_{2}O, SO4^2- -> SO_{4}^{2-}, Ca(OH)2 -> Ca(OH)_{2})
        work = Regex("""([A-Z][a-z]?|\))(\d+)(?!\s*[A-Za-z])""").replace(work) { m ->
            val prefix = m.groupValues[1]
            val digits = m.groupValues[2]
            if (prefix == ")" || prefix in CHEM_ELEMENTS) "${prefix}_{$digits}" else m.value
        }
        // Ion charges like Fe^3+ or CO_{3}^2-
        work = Regex("""\^(\d*[+-])""").replace(work) { m ->
            "^{${m.groupValues[1]}}"
        }
        return work
    }

    private fun normalizeUnicodeSubSup(raw: String): String {
        val sb = StringBuilder(raw.length + 16)
        var i = 0
        while (i < raw.length) {
            val c = raw[i]
            if (c in UNICODE_SUP_MAP) {
                sb.append("^{")
                while (i < raw.length && raw[i] in UNICODE_SUP_MAP) {
                    sb.append(UNICODE_SUP_MAP[raw[i]])
                    i++
                }
                sb.append('}')
                continue
            }
            if (c in UNICODE_SUB_MAP) {
                sb.append("_{")
                while (i < raw.length && raw[i] in UNICODE_SUB_MAP) {
                    sb.append(UNICODE_SUB_MAP[raw[i]])
                    i++
                }
                sb.append('}')
                continue
            }
            sb.append(c)
            i++
        }
        return sb.toString()
    }

    /**
     * Reconstructs 2D spatial fractions (stacked numerator / bar / denominator),
     * 2D superscripts/subscripts, and bracketed matrices from OCR bounding boxes,
     * plus single-line math & chemical formulas.
     */
    fun recognizeFormulasFromBoxes(lines: List<OcrLineBox>): List<RecognizedFormula> {
        if (lines.isEmpty()) return emptyList()
        val sorted = lines.filter { it.text.isNotBlank() }
            .sortedWith(compareBy<OcrLineBox> { (it.top + it.bottom) * 0.5f }.thenBy { it.left })
        val consumed = BooleanArray(sorted.size)
        val results = mutableListOf<RecognizedFormula>()

        // Pass 1: Detect 2D spatial fractions (horizontal bar box OR tightly stacked num/den around bar)
        val fractionBarRe = Regex("""^[-—―─_⎯=]{2,}$""")
        for (i in sorted.indices) {
            if (consumed[i]) continue
            val bar = sorted[i]
            val txt = bar.text.trim()
            val bw = bar.right - bar.left
            val bh = max(1f, bar.bottom - bar.top)
            val looksLikeBar = (fractionBarRe.matches(txt) && txt != "==") || (txt == "-" && bw > bh * 2.6f)
            if (!looksLikeBar) continue

            var bestNumIdx = -1
            var bestNumDist = Float.MAX_VALUE
            var bestDenIdx = -1
            var bestDenDist = Float.MAX_VALUE
            for (j in sorted.indices) {
                if (j == i || consumed[j]) continue
                val cand = sorted[j]
                val overlap = min(bar.right, cand.right) - max(bar.left, cand.left)
                val candW = max(1f, cand.right - cand.left)
                if (overlap < min(bw, candW) * 0.35f) continue
                val candCy = (cand.top + cand.bottom) * 0.5f
                val barCy = (bar.top + bar.bottom) * 0.5f
                val candH = max(8f, cand.bottom - cand.top)
                if (candCy < barCy && bar.top - cand.bottom < candH * 1.8f) {
                    val d = barCy - candCy
                    if (d < bestNumDist) {
                        bestNumDist = d
                        bestNumIdx = j
                    }
                } else if (candCy > barCy && cand.top - bar.bottom < candH * 1.8f) {
                    val d = candCy - barCy
                    if (d < bestDenDist) {
                        bestDenDist = d
                        bestDenIdx = j
                    }
                }
            }
            if (bestNumIdx >= 0 && bestDenIdx >= 0) {
                consumed[i] = true
                consumed[bestNumIdx] = true
                consumed[bestDenIdx] = true
                val numBox = sorted[bestNumIdx]
                val denBox = sorted[bestDenIdx]
                val mergedBounds = OcrLineBox(
                    text = "\\frac{${numBox.text.trim()}}{${denBox.text.trim()}}",
                    left = minOf(bar.left, numBox.left, denBox.left),
                    top = minOf(bar.top, numBox.top, denBox.top),
                    right = maxOf(bar.right, numBox.right, denBox.right),
                    bottom = maxOf(bar.bottom, numBox.bottom, denBox.bottom)
                )
                results.add(parseFormulaExpression(mergedBounds.text, mergedBounds))
            }
        }

        // Pass 2: Detect 2D spatial superscripts & subscripts attached to a base box on the same line band
        for (i in sorted.indices) {
            if (consumed[i]) continue
            val base = sorted[i]
            val baseH = max(8f, base.bottom - base.top)
            val baseCy = (base.top + base.bottom) * 0.5f
            var supIdx = -1
            var subIdx = -1
            for (j in sorted.indices) {
                if (j == i || consumed[j]) continue
                val cand = sorted[j]
                val candH = max(4f, cand.bottom - cand.top)
                val candCy = (cand.top + cand.bottom) * 0.5f
                val xGap = cand.left - base.right
                if (candH <= baseH * 0.84f && xGap in (-baseH * 0.35f)..(baseH * 0.9f)) {
                    if (candCy <= baseCy - baseH * 0.18f && supIdx < 0) {
                        supIdx = j
                    } else if (candCy >= baseCy + baseH * 0.18f && subIdx < 0) {
                        subIdx = j
                    }
                }
            }
            if (supIdx >= 0 || subIdx >= 0) {
                consumed[i] = true
                val sb = StringBuilder(base.text.trim())
                var l = base.left; var t = base.top; var r = base.right; var b = base.bottom
                if (subIdx >= 0) {
                    consumed[subIdx] = true
                    val sub = sorted[subIdx]
                    sb.append("_{").append(sub.text.trim()).append("}")
                    l = min(l, sub.left); t = min(t, sub.top); r = max(r, sub.right); b = max(b, sub.bottom)
                }
                if (supIdx >= 0) {
                    consumed[supIdx] = true
                    val sup = sorted[supIdx]
                    sb.append("^{").append(sup.text.trim()).append("}")
                    l = min(l, sup.left); t = min(t, sup.top); r = max(r, sup.right); b = max(b, sup.bottom)
                }
                val expr = sb.toString()
                val box = OcrLineBox(expr, l, t, r, b)
                results.add(parseFormulaExpression(expr, box))
            }
        }

        // Pass 3: Remaining individual formula/chemical boxes
        for (i in sorted.indices) {
            if (consumed[i]) continue
            val box = sorted[i]
            if (isLikelyFormulaLine(box.text)) {
                consumed[i] = true
                results.add(parseFormulaExpression(box.text.trim(), box))
            }
        }

        return results
    }

    fun parseFormulaExpression(rawExpression: String, bounds: OcrLineBox? = null): RecognizedFormula {
        val cleaned = rawExpression.trim()
            .removePrefix("$$").removeSuffix("$$")
            .removePrefix("$").removeSuffix("$")
            .trim()
        if (cleaned.isEmpty()) {
            val emptyMathMl = """<math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><mrow/></math>"""
            val emptyOmml = """<m:oMathPara><m:oMath><m:r><m:t></m:t></m:r></m:oMath></m:oMathPara>"""
            return RecognizedFormula("", FormulaKind.MATH, "", emptyMathMl, emptyOmml, bounds)
        }

        val kind = if (isChemicalEquation(cleaned)) FormulaKind.CHEMICAL else FormulaKind.MATH
        val preNormalized = if (kind == FormulaKind.CHEMICAL) {
            normalizeChemicalToExpr(cleaned)
        } else {
            normalizeUnicodeSubSup(cleaned)
        }

        val ast = Parser(preNormalized).parseFull()
        val latex = renderLatex(ast).trim()
        val mathMl = """<math xmlns="http://www.w3.org/1998/Math/MathML" display="block">${renderMathMl(ast)}</math>"""
        val omml = """<m:oMathPara><m:oMath>${renderOmml(ast)}</m:oMath></m:oMathPara>"""
        return RecognizedFormula(
            rawText = rawExpression.trim(),
            kind = kind,
            latex = latex,
            mathMl = mathMl,
            ommlXml = omml,
            bounds = bounds
        )
    }

    private class Parser(private val src: String) {
        private var pos = 0

        fun parseFull(): MathNode {
            skipSpaces()
            // Matrix shorthand: [[a,b];[c,d]]
            if (src.startsWith("[[", pos) && src.endsWith("]]")) {
                val inner = src.substring(pos + 2, src.length - 2)
                val rowStrs = inner.split(Regex("""\]\s*[;,]\s*\["""))
                if (rowStrs.isNotEmpty()) {
                    val rows = rowStrs.map { r ->
                        r.split(',').map { cell -> Parser(cell.trim()).parseSequence(stopChars = emptySet()) }
                    }
                    pos = src.length
                    return MathNode.Matrix(rows, "[", "]")
                }
            }
            return parseSequence(emptySet())
        }

        private fun skipSpaces() {
            while (pos < src.length && src[pos].isWhitespace()) pos++
        }

        fun parseSequence(stopChars: Set<Char>): MathNode {
            val items = mutableListOf<MathNode>()
            while (pos < src.length) {
                skipSpaces()
                if (pos >= src.length || src[pos] in stopChars) break
                if (src.startsWith("\\end{", pos)) break
                val atom = parsePostfixOrFraction() ?: break
                items.add(atom)
            }
            return when (items.size) {
                0 -> MathNode.Symbol("")
                1 -> items[0]
                else -> MathNode.Row(items)
            }
        }

        private fun parsePostfixOrFraction(): MathNode? {
            var base = parsePrimary() ?: return null
            while (pos < src.length) {
                val c = src[pos]
                if (c == '^' || c == '_') {
                    var subNode: MathNode? = null
                    var supNode: MathNode? = null
                    while (pos < src.length && (src[pos] == '^' || src[pos] == '_')) {
                        val op = src[pos++]
                        val arg = parseScriptArg()
                        if (op == '_') subNode = arg else supNode = arg
                    }
                    base = when {
                        subNode != null && supNode != null -> MathNode.SubSup(base, subNode, supNode)
                        supNode != null -> MathNode.Sup(base, supNode)
                        subNode != null -> MathNode.Sub(base, subNode)
                        else -> base
                    }
                } else {
                    break
                }
            }
            // Inline slash fraction: e.g. (a+b)/(c+d)
            val saved = pos
            skipSpaces()
            if (pos < src.length && src[pos] == '/' && (pos + 1 >= src.length || src[pos + 1] != '/')) {
                val baseIsGroupOrSimple = base is MathNode.Row || base is MathNode.Symbol || base is MathNode.Sup || base is MathNode.Sub
                if (baseIsGroupOrSimple && (base as? MathNode.Symbol)?.isOperator != true) {
                    pos++
                    skipSpaces()
                    val den = parsePrimary()
                    if (den != null) {
                        return MathNode.Fraction(base, den)
                    }
                }
            }
            pos = saved
            return base
        }

        private fun parseScriptArg(): MathNode {
            skipSpaces()
            if (pos >= src.length) return MathNode.Symbol("")
            if (src[pos] == '{') {
                pos++
                val inner = parseSequence(setOf('}'))
                if (pos < src.length && src[pos] == '}') pos++
                return inner
            }
            if (src[pos] == '(') {
                pos++
                val inner = parseSequence(setOf(')'))
                if (pos < src.length && src[pos] == ')') pos++
                return inner
            }
            val ch = src[pos++]
            return MathNode.Symbol(ch.toString(), isNumber = ch.isDigit())
        }

        private fun parseBraceGroup(): MathNode {
            skipSpaces()
            if (pos < src.length && src[pos] == '{') {
                pos++
                val n = parseSequence(setOf('}'))
                if (pos < src.length && src[pos] == '}') pos++
                return n
            }
            return parsePrimary() ?: MathNode.Symbol("")
        }

        private fun parsePrimary(): MathNode? {
            skipSpaces()
            if (pos >= src.length) return null
            val c = src[pos]
            if (c == '}') return null

            if (c == '{') {
                pos++
                val inner = parseSequence(setOf('}'))
                if (pos < src.length && src[pos] == '}') pos++
                return inner
            }
            if (c == '(') {
                pos++
                val inner = parseSequence(setOf(')'))
                if (pos < src.length && src[pos] == ')') pos++
                return MathNode.Row(listOf(MathNode.Symbol("(", isOperator = true), inner, MathNode.Symbol(")", isOperator = true)))
            }
            if (c == '√') {
                pos++
                val rad = if (pos < src.length && src[pos] == '(') {
                    pos++
                    val n = parseSequence(setOf(')'))
                    if (pos < src.length && src[pos] == ')') pos++
                    n
                } else {
                    parseBraceGroup()
                }
                return MathNode.Sqrt(rad, null)
            }
            if (c == '∫' || c == '∑' || c == '∏') {
                pos++
                val cmd = when (c) {
                    '∫' -> "\\int"
                    '∑' -> "\\sum"
                    else -> "\\prod"
                }
                return parseNaryTail(c.toString(), cmd)
            }
            if (c == '\\') {
                pos++
                if (pos < src.length && !src[pos].isLetter()) {
                    val sym = src[pos++].toString()
                    return if (sym == "," || sym == ";" || sym == " ") MathNode.Symbol(" ") else MathNode.Symbol(sym)
                }
                val start = pos
                while (pos < src.length && src[pos].isLetter()) pos++
                val cmd = src.substring(start, pos)
                return when (cmd) {
                    "frac", "dfrac", "tfrac" -> {
                        val num = parseBraceGroup()
                        val den = parseBraceGroup()
                        MathNode.Fraction(num, den)
                    }
                    "sqrt" -> {
                        skipSpaces()
                        var deg: MathNode? = null
                        if (pos < src.length && src[pos] == '[') {
                            pos++
                            deg = parseSequence(setOf(']'))
                            if (pos < src.length && src[pos] == ']') pos++
                        }
                        val rad = parseBraceGroup()
                        MathNode.Sqrt(rad, deg)
                    }
                    "int" -> parseNaryTail("∫", "\\int")
                    "sum" -> parseNaryTail("∑", "\\sum")
                    "prod" -> parseNaryTail("∏", "\\prod")
                    "xrightarrow" -> {
                        skipSpaces()
                        if (pos < src.length && src[pos] == '[') {
                            pos++
                            parseSequence(setOf(']'))
                            if (pos < src.length && src[pos] == ']') pos++
                        }
                        val cond = parseBraceGroup()
                        MathNode.Sup(MathNode.Symbol("→", isOperator = true), cond)
                    }
                    "begin" -> {
                        val envNode = parseBraceGroup()
                        val envName = flattenPlainText(envNode).trim()
                        parseMatrixEnvironment(envName)
                    }
                    "left", "right" -> {
                        skipSpaces()
                        if (pos < src.length) {
                            val d = src[pos++].toString()
                            if (d == ".") MathNode.Symbol("") else MathNode.Symbol(d, isOperator = true)
                        } else MathNode.Symbol("")
                    }
                    "text", "mathrm", "mathbf" -> parseBraceGroup()
                    else -> {
                        val uni = LATEX_CMD_TO_UNICODE[cmd] ?: cmd
                        val isOp = cmd in setOf("pm", "times", "div", "leq", "le", "geq", "ge", "neq", "ne", "approx", "rightarrow", "to", "rightleftharpoons", "cdot", "in")
                        MathNode.Symbol(uni, isOperator = isOp)
                    }
                }
            }

            // Function keywords like sqrt(...), int_a^b
            if (src.startsWith("sqrt(", pos, ignoreCase = true)) {
                pos += 5
                val inner = parseSequence(setOf(')'))
                if (pos < src.length && src[pos] == ')') pos++
                return MathNode.Sqrt(inner, null)
            }

            // Number literal
            if (c.isDigit()) {
                val start = pos
                while (pos < src.length && (src[pos].isDigit() || src[pos] == '.')) pos++
                return MathNode.Symbol(src.substring(start, pos), isNumber = true)
            }

            // Chemical or multi-letter element / variable token
            if (c in 'A'..'Z' && pos + 1 < src.length && src[pos + 1] in 'a'..'z') {
                val two = src.substring(pos, pos + 2)
                if (two in CHEM_ELEMENTS) {
                    pos += 2
                    return MathNode.Symbol(two)
                }
            }
            if (c.isLetter()) {
                pos++
                return MathNode.Symbol(c.toString())
            }

            pos++
            val opChars = "+-=×÷±≤≥≠≈→⇌↑↓<>*/,:;[]|"
            return MathNode.Symbol(c.toString(), isOperator = c in opChars)
        }

        private fun parseNaryTail(symbol: String, latexCmd: String): MathNode {
            var sub: MathNode? = null
            var sup: MathNode? = null
            skipSpaces()
            while (pos < src.length && (src[pos] == '_' || src[pos] == '^')) {
                val op = src[pos++]
                val arg = parseScriptArg()
                if (op == '_') sub = arg else sup = arg
                skipSpaces()
            }
            val body = parsePrimary() ?: MathNode.Symbol("")
            return MathNode.Nary(symbol, latexCmd, sub, sup, body)
        }

        private fun parseMatrixEnvironment(envName: String): MathNode {
            val endTag = "\\end{$envName}"
            val endIdx = src.indexOf(endTag, pos)
            val content = if (endIdx >= 0) {
                val sub = src.substring(pos, endIdx)
                pos = endIdx + endTag.length
                sub
            } else {
                val sub = src.substring(pos)
                pos = src.length
                sub
            }
            val rawRows = content.split("\\\\").map { it.trim() }.filter { it.isNotEmpty() }
            val rows = rawRows.map { r ->
                r.split('&').map { cell -> Parser(cell.trim()).parseSequence(emptySet()) }
            }.ifEmpty { listOf(listOf(MathNode.Symbol(""))) }
            val (ld, rd) = when (envName) {
                "bmatrix" -> "[" to "]"
                "Bmatrix" -> "{" to "}"
                "vmatrix" -> "|" to "|"
                "cases" -> "{" to ""
                else -> "(" to ")"
            }
            return MathNode.Matrix(rows, ld, rd)
        }
    }

    private fun flattenPlainText(node: MathNode): String = when (node) {
        is MathNode.Symbol -> node.text
        is MathNode.Row -> node.children.joinToString("") { flattenPlainText(it) }
        is MathNode.Fraction -> "(${flattenPlainText(node.num)})/(${flattenPlainText(node.den)})"
        is MathNode.Sup -> "${flattenPlainText(node.base)}^${flattenPlainText(node.sup)}"
        is MathNode.Sub -> "${flattenPlainText(node.base)}_${flattenPlainText(node.sub)}"
        is MathNode.SubSup -> "${flattenPlainText(node.base)}_${flattenPlainText(node.sub)}^${flattenPlainText(node.sup)}"
        is MathNode.Sqrt -> "√(${flattenPlainText(node.radicand)})"
        is MathNode.Nary -> "${node.symbol}${flattenPlainText(node.body)}"
        is MathNode.Matrix -> node.rows.joinToString("; ") { r -> r.joinToString(", ") { flattenPlainText(it) } }
    }

    private fun symbolToLatex(sym: String): String {
        if (sym.isEmpty()) return ""
        GREEK_TO_LATEX[sym]?.let { return "$it " }
        return sym
    }

    private fun renderLatex(node: MathNode): String = when (node) {
        is MathNode.Symbol -> symbolToLatex(node.text)
        is MathNode.Row -> node.children.joinToString("") { renderLatex(it) }.replace(Regex("""\s+"""), " ")
        is MathNode.Fraction -> "\\frac{${renderLatex(node.num).trim()}}{${renderLatex(node.den).trim()}}"
        is MathNode.Sup -> "${renderLatex(node.base).trim()}^{${renderLatex(node.sup).trim()}}"
        is MathNode.Sub -> "${renderLatex(node.base).trim()}_{${renderLatex(node.sub).trim()}}"
        is MathNode.SubSup -> "${renderLatex(node.base).trim()}_{${renderLatex(node.sub).trim()}}^{${renderLatex(node.sup).trim()}}"
        is MathNode.Sqrt -> if (node.degree != null) {
            "\\sqrt[${renderLatex(node.degree).trim()}]{${renderLatex(node.radicand).trim()}}"
        } else {
            "\\sqrt{${renderLatex(node.radicand).trim()}}"
        }
        is MathNode.Nary -> buildString {
            append(node.latexCmd)
            if (node.sub != null) append("_{${renderLatex(node.sub).trim()}}")
            if (node.sup != null) append("^{${renderLatex(node.sup).trim()}}")
            append(' ').append(renderLatex(node.body).trim())
        }
        is MathNode.Matrix -> {
            val env = when {
                node.leftDelim == "[" -> "bmatrix"
                node.leftDelim == "{" && node.rightDelim.isEmpty() -> "cases"
                node.leftDelim == "|" -> "vmatrix"
                else -> "pmatrix"
            }
            val body = node.rows.joinToString(" \\\\ ") { row ->
                row.joinToString(" & ") { renderLatex(it).trim() }
            }
            "\\begin{$env} $body \\end{$env}"
        }
    }

    private fun renderMathMl(node: MathNode): String = when (node) {
        is MathNode.Symbol -> when {
            node.text.isEmpty() -> ""
            node.isNumber -> "<mn>${escapeXml(node.text)}</mn>"
            node.isOperator -> "<mo>${escapeXml(node.text)}</mo>"
            else -> "<mi>${escapeXml(node.text)}</mi>"
        }
        is MathNode.Row -> "<mrow>${node.children.joinToString("") { renderMathMl(it) }}</mrow>"
        is MathNode.Fraction -> "<mfrac><mrow>${renderMathMl(node.num)}</mrow><mrow>${renderMathMl(node.den)}</mrow></mfrac>"
        is MathNode.Sup -> "<msup><mrow>${renderMathMl(node.base)}</mrow><mrow>${renderMathMl(node.sup)}</mrow></msup>"
        is MathNode.Sub -> "<msub><mrow>${renderMathMl(node.base)}</mrow><mrow>${renderMathMl(node.sub)}</mrow></msub>"
        is MathNode.SubSup -> "<msubsup><mrow>${renderMathMl(node.base)}</mrow><mrow>${renderMathMl(node.sub)}</mrow><mrow>${renderMathMl(node.sup)}</mrow></msubsup>"
        is MathNode.Sqrt -> if (node.degree != null) {
            "<mroot><mrow>${renderMathMl(node.radicand)}</mrow><mrow>${renderMathMl(node.degree)}</mrow></mroot>"
        } else {
            "<msqrt><mrow>${renderMathMl(node.radicand)}</mrow></msqrt>"
        }
        is MathNode.Nary -> {
            val opXml = "<mo>${escapeXml(node.symbol)}</mo>"
            val head = when {
                node.sub != null && node.sup != null ->
                    "<msubsup>$opXml<mrow>${renderMathMl(node.sub)}</mrow><mrow>${renderMathMl(node.sup)}</mrow></msubsup>"
                node.sub != null ->
                    "<msub>$opXml<mrow>${renderMathMl(node.sub)}</mrow></msub>"
                node.sup != null ->
                    "<msup>$opXml<mrow>${renderMathMl(node.sup)}</mrow></msup>"
                else -> opXml
            }
            "<mrow>$head${renderMathMl(node.body)}</mrow>"
        }
        is MathNode.Matrix -> buildString {
            append("<mrow>")
            if (node.leftDelim.isNotEmpty()) append("<mo>${escapeXml(node.leftDelim)}</mo>")
            append("<mtable>")
            for (r in node.rows) {
                append("<mtr>")
                for (c in r) {
                    append("<mtd>${renderMathMl(c)}</mtd>")
                }
                append("</mtr>")
            }
            append("</mtable>")
            if (node.rightDelim.isNotEmpty()) append("<mo>${escapeXml(node.rightDelim)}</mo>")
            append("</mrow>")
        }
    }

    private fun renderOmml(node: MathNode): String = when (node) {
        is MathNode.Symbol -> if (node.text.isEmpty()) "" else "<m:r><m:t>${escapeXml(node.text)}</m:t></m:r>"
        is MathNode.Row -> node.children.joinToString("") { renderOmml(it) }
        is MathNode.Fraction -> "<m:f><m:num>${renderOmmlOrEmptyRun(node.num)}</m:num><m:den>${renderOmmlOrEmptyRun(node.den)}</m:den></m:f>"
        is MathNode.Sup -> "<m:sSup><m:e>${renderOmmlOrEmptyRun(node.base)}</m:e><m:sup>${renderOmmlOrEmptyRun(node.sup)}</m:sup></m:sSup>"
        is MathNode.Sub -> "<m:sSub><m:e>${renderOmmlOrEmptyRun(node.base)}</m:e><m:sub>${renderOmmlOrEmptyRun(node.sub)}</m:sub></m:sSub>"
        is MathNode.SubSup -> "<m:sSubSup><m:e>${renderOmmlOrEmptyRun(node.base)}</m:e><m:sub>${renderOmmlOrEmptyRun(node.sub)}</m:sub><m:sup>${renderOmmlOrEmptyRun(node.sup)}</m:sup></m:sSubSup>"
        is MathNode.Sqrt -> if (node.degree != null) {
            "<m:rad><m:radPr><m:degHide m:val=\"0\"/></m:radPr><m:deg>${renderOmmlOrEmptyRun(node.degree)}</m:deg><m:e>${renderOmmlOrEmptyRun(node.radicand)}</m:e></m:rad>"
        } else {
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>${renderOmmlOrEmptyRun(node.radicand)}</m:e></m:rad>"
        }
        is MathNode.Nary -> {
            val subHide = if (node.sub == null) """<m:subHide m:val="1"/>""" else ""
            val supHide = if (node.sup == null) """<m:supHide m:val="1"/>""" else ""
            val subXml = if (node.sub != null) "<m:sub>${renderOmmlOrEmptyRun(node.sub)}</m:sub>" else "<m:sub/>"
            val supXml = if (node.sup != null) "<m:sup>${renderOmmlOrEmptyRun(node.sup)}</m:sup>" else "<m:sup/>"
            "<m:nary><m:naryPr><m:chr m:val=\"${escapeXml(node.symbol)}\"/>$subHide$supHide</m:naryPr>$subXml$supXml<m:e>${renderOmmlOrEmptyRun(node.body)}</m:e></m:nary>"
        }
        is MathNode.Matrix -> buildString {
            append("<m:d><m:dPr><m:begChr m:val=\"${escapeXml(node.leftDelim)}\"/><m:endChr m:val=\"${escapeXml(node.rightDelim)}\"/></m:dPr><m:e><m:m>")
            for (r in node.rows) {
                append("<m:mr>")
                for (c in r) {
                    append("<m:e>${renderOmmlOrEmptyRun(c)}</m:e>")
                }
                append("</m:mr>")
            }
            append("</m:m></m:e></m:d>")
        }
    }

    private fun renderOmmlOrEmptyRun(node: MathNode): String =
        renderOmml(node).ifEmpty { "<m:r><m:t> </m:t></m:r>" }
}

// ============================================================================
// 2. Book Scan Mode Engine (Central Spine Split, 3D Polynomial Decurve, Finger Erase)
// ============================================================================
object BookScanEngine {

    /**
     * Detects the central spine gutter valley in a double-page book spread photo
     * and cleanly splits it into Left + Right RGBA8 pages.
     */
    fun splitBookSpreadRgba(rgba: ByteArray, width: Int, height: Int): BookSpreadSplitResult {
        if (width < 8 || height < 4 || rgba.size < width * height * 4) {
            val half = max(1, width / 2)
            return BookSpreadSplitResult(ByteArray(0), half, height, ByteArray(0), max(1, width - half), height, half, 0f)
        }

        val yStart = (height * 0.10f).roundToInt().coerceIn(0, height - 1)
        val yEnd = (height * 0.90f).roundToInt().coerceIn(yStart + 1, height)
        val ySpan = (yEnd - yStart).coerceAtLeast(1)

        val colMeanLuma = FloatArray(width)
        val colInkDensity = FloatArray(width)
        for (x in 0 until width) {
            var sumL = 0f
            var darkCnt = 0
            for (y in yStart until yEnd) {
                val o = (y * width + x) * 4
                val r = rgba[o].toInt() and 0xFF
                val g = rgba[o + 1].toInt() and 0xFF
                val b = rgba[o + 2].toInt() and 0xFF
                val l = 0.299f * r + 0.587f * g + 0.114f * b
                sumL += l
                if (l < 115f) darkCnt++
            }
            colMeanLuma[x] = sumL / ySpan
            colInkDensity[x] = darkCnt.toFloat() / ySpan
        }

        // Reference paper brightness on left & right page centers
        val leftRefLuma = averageRange(colMeanLuma, (width * 0.18f).toInt(), (width * 0.34f).toInt())
        val rightRefLuma = averageRange(colMeanLuma, (width * 0.66f).toInt(), (width * 0.82f).toInt())
        val paperRef = max(60f, (leftRefLuma + rightRefLuma) * 0.5f)

        val searchLo = (width * 0.34f).roundToInt().coerceIn(2, width - 3)
        val searchHi = (width * 0.66f).roundToInt().coerceIn(searchLo + 1, width - 2)
        val midX = width * 0.5f
        val halfRange = max(1f, (searchHi - searchLo) * 0.5f)

        var bestX = width / 2
        var bestScore = -1e9f
        for (x in searchLo..searchHi) {
            // Smooth 5-column window around x
            var localLuma = 0f
            var cnt = 0
            for (dx in -2..2) {
                val nx = (x + dx).coerceIn(0, width - 1)
                localLuma += colMeanLuma[nx]
                cnt++
            }
            localLuma /= cnt

            // Spine shadow drop score + clean margin gutter bonus + mild center symmetry prior
            val shadowDrop = ((paperRef - localLuma) / paperRef).coerceIn(-0.5f, 1.0f)
            val centerDist = abs(x - midX) / halfRange
            val symmetryBonus = (1f - centerDist * centerDist) * 0.14f
            // Margin gutter either has shadow crease (dark band) OR zero text crossings between two text blocks
            val lowTextBonus = (1f - colInkDensity[x]).coerceIn(0f, 1f) * 0.18f
            val gradCrease = abs(colMeanLuma[(x + 1).coerceAtMost(width - 1)] - colMeanLuma[(x - 1).coerceAtLeast(0)]) / 255f
            val score = shadowDrop * 0.68f + gradCrease * 0.22f + lowTextBonus + symmetryBonus
            if (score > bestScore) {
                bestScore = score
                bestX = x
            }
        }

        val leftW = bestX.coerceIn(2, width - 2)
        val rightW = (width - leftW).coerceAtLeast(2)
        val leftRgba = ByteArray(leftW * height * 4)
        val rightRgba = ByteArray(rightW * height * 4)

        for (y in 0 until height) {
            System.arraycopy(rgba, y * width * 4, leftRgba, y * leftW * 4, leftW * 4)
            System.arraycopy(rgba, (y * width + leftW) * 4, rightRgba, y * rightW * 4, rightW * 4)
        }

        val conf = ((paperRef - colMeanLuma[bestX]) / max(25f, paperRef * 0.35f)).coerceIn(0.25f, 1.0f)
        return BookSpreadSplitResult(
            leftRgba = leftRgba,
            leftWidth = leftW,
            leftHeight = height,
            rightRgba = rightRgba,
            rightWidth = rightW,
            rightHeight = height,
            spineX = leftW,
            confidence = conf
        )
    }

    private fun averageRange(arr: FloatArray, from: Int, to: Int): Float {
        val lo = from.coerceIn(0, arr.lastIndex)
        val hi = to.coerceIn(lo, arr.lastIndex)
        var sum = 0f
        var n = 0
        for (i in lo..hi) {
            sum += arr[i]
            n++
        }
        return if (n > 0) sum / n else 220f
    }

    /**
     * 3D polynomial text-line curvature flattening + cylindrical foreshortening unwarp
     * + column-wise spine shadow illumination compensation.
     */
    fun decurveBookPageRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        isLeftPage: Boolean = true
    ): ByteArray {
        val total = width * height
        if (width < 12 || height < 12 || rgba.size < total * 4) return rgba.copyOf()

        // 1. Estimate column illumination profile (82nd percentile per column) to flatten spine shadow
        val colBg = FloatArray(width)
        val hist = IntArray(256)
        for (x in 0 until width) {
            hist.fill(0)
            var samples = 0
            val stepY = max(1, height / 96)
            var y = (height * 0.05f).toInt()
            val yLim = (height * 0.95f).toInt().coerceAtLeast(y + 1)
            while (y < yLim) {
                val o = (y * width + x) * 4
                val l = (((rgba[o].toInt() and 0xFF) * 77 +
                    (rgba[o + 1].toInt() and 0xFF) * 150 +
                    (rgba[o + 2].toInt() and 0xFF) * 29) ushr 8).coerceIn(0, 255)
                hist[l]++
                samples++
                y += stepY
            }
            val target = max(1, (samples * 0.82f).roundToInt())
            var acc = 0
            var picked = 230
            for (v in 0..255) {
                acc += hist[v]
                if (acc >= target) {
                    picked = v
                    break
                }
            }
            colBg[x] = max(45f, picked.toFloat())
        }

        // Smooth column illumination profile with radius-5 box filter
        val smoothColBg = FloatArray(width)
        for (x in 0 until width) {
            var s = 0f
            var n = 0
            for (dx in -5..5) {
                s += colBg[(x + dx).coerceIn(0, width - 1)]
                n++
            }
            smoothColBg[x] = s / n
        }
        val flatPaperLuma = if (isLeftPage) {
            averageRange(smoothColBg, (width * 0.15f).toInt(), (width * 0.55f).toInt())
        } else {
            averageRange(smoothColBg, (width * 0.45f).toInt(), (width * 0.85f).toInt())
        }.coerceAtLeast(80f)

        // 2. Estimate polynomial vertical text-line sag near the spine across 16 horizontal slices
        val numSlices = 16
        val sliceCentroidsTop = FloatArray(numSlices)
        val sliceCentroidsBot = FloatArray(numSlices)
        var topValid = 0
        var botValid = 0
        for (s in 0 until numSlices) {
            val x0 = (s * width) / numSlices
            val x1 = max(x0 + 1, ((s + 1) * width) / numSlices)
            // Upper half & lower half dark-ink vertical edge centroids
            var wyTop = 0.0; var wSumTop = 0.0
            var wyBot = 0.0; var wSumBot = 0.0
            for (y in (height / 10) until (height * 9 / 10) - 1) {
                for (x in x0 until x1 step max(1, (x1 - x0) / 8)) {
                    val o0 = (y * width + x) * 4
                    val o1 = ((y + 1) * width + x) * 4
                    val l0 = ((rgba[o0].toInt() and 0xFF) * 77 + (rgba[o0 + 1].toInt() and 0xFF) * 150 + (rgba[o0 + 2].toInt() and 0xFF) * 29) ushr 8
                    val l1 = ((rgba[o1].toInt() and 0xFF) * 77 + (rgba[o1 + 1].toInt() and 0xFF) * 150 + (rgba[o1 + 2].toInt() and 0xFF) * 29) ushr 8
                    val edge = abs(l1 - l0).toDouble()
                    if (edge > 24.0 && min(l0, l1) < 140) {
                        if (y < height / 2) {
                            wyTop += y * edge
                            wSumTop += edge
                        } else {
                            wyBot += y * edge
                            wSumBot += edge
                        }
                    }
                }
            }
            sliceCentroidsTop[s] = if (wSumTop > 40.0) { topValid++; (wyTop / wSumTop).toFloat() } else -1f
            sliceCentroidsBot[s] = if (wSumBot > 40.0) { botValid++; (wyBot / wSumBot).toFloat() } else -1f
        }

        // Fit quadratic sag amplitude near spine: dy(t) = sagAmp * (0.65 * t^2 + 0.35 * t^3), where t in [0,1] approaches spine
        var topAmp = 0f
        var botAmp = 0f
        if (topValid >= 6) {
            val flatRef = sliceFlatReference(sliceCentroidsTop, isLeftPage)
            val spineTip = sliceSpineTip(sliceCentroidsTop, isLeftPage)
            if (flatRef > 0f && spineTip > 0f) {
                topAmp = (spineTip - flatRef).coerceIn(-height * 0.14f, height * 0.14f)
            }
        }
        if (botValid >= 6) {
            val flatRef = sliceFlatReference(sliceCentroidsBot, isLeftPage)
            val spineTip = sliceSpineTip(sliceCentroidsBot, isLeftPage)
            if (flatRef > 0f && spineTip > 0f) {
                botAmp = (spineTip - flatRef).coerceIn(-height * 0.14f, height * 0.14f)
            }
        }

        // Spine shadow strength also reveals 3D cylindrical curvature radius for horizontal foreshortening unwarp
        val spineBg = if (isLeftPage) smoothColBg[width - 1] else smoothColBg[0]
        val shadowRatio = ((flatPaperLuma - spineBg) / flatPaperLuma).coerceIn(0f, 0.55f)
        val foreshortenK = shadowRatio * 0.18f

        val out = ByteArray(total * 4)
        val maxSrcX = (width - 1).toFloat()
        val maxSrcY = (height - 1).toFloat()

        for (oy in 0 until height) {
            val yn = oy.toFloat() / max(1f, maxSrcY)
            // Interpolate vertical polynomial sag between top band (yn~0.25) and bottom band (yn~0.75)
            val localAmp = topAmp * (1f - yn) + botAmp * yn
            for (ox in 0 until width) {
                val xn = ox.toFloat() / max(1f, maxSrcX)
                // t = 0 at outer flat margin, t = 1 at inner book spine
                val t = if (isLeftPage) xn else (1f - xn)
                val tPoly = 0.65f * t * t + 0.35f * t * t * t

                // Cylindrical horizontal unwarp expands compressed characters near spine
                val tSrc = (t + foreshortenK * t * (1f - t)).coerceIn(0f, 1f)
                val sx = (if (isLeftPage) tSrc else (1f - tSrc)) * maxSrcX
                val sy = (oy.toFloat() + localAmp * tPoly).coerceIn(0f, maxSrcY)

                val x0 = floor(sx).toInt().coerceIn(0, width - 1)
                val y0 = floor(sy).toInt().coerceIn(0, height - 1)
                val x1 = min(width - 1, x0 + 1)
                val y1 = min(height - 1, y0 + 1)
                val fx = sx - x0
                val fy = sy - y0
                val w00 = (1f - fx) * (1f - fy)
                val w10 = fx * (1f - fy)
                val w01 = (1f - fx) * fy
                val w11 = fx * fy

                val o00 = (y0 * width + x0) * 4
                val o10 = (y0 * width + x1) * 4
                val o01 = (y1 * width + x0) * 4
                val o11 = (y1 * width + x1) * 4

                val colIdx = sx.roundToInt().coerceIn(0, width - 1)
                val gain = (flatPaperLuma / max(45f, smoothColBg[colIdx])).coerceIn(0.92f, 2.35f)

                val dstOff = (oy * width + ox) * 4
                for (c in 0..2) {
                    val sampled = (rgba[o00 + c].toInt() and 0xFF) * w00 +
                        (rgba[o10 + c].toInt() and 0xFF) * w10 +
                        (rgba[o01 + c].toInt() and 0xFF) * w01 +
                        (rgba[o11 + c].toInt() and 0xFF) * w11
                    out[dstOff + c] = (sampled * gain).roundToInt().coerceIn(0, 255).toByte()
                }
                out[dstOff + 3] = rgba[(oy * width + ox) * 4 + 3]
            }
        }
        return out
    }

    private fun sliceFlatReference(arr: FloatArray, isLeftPage: Boolean): Float {
        val indices = if (isLeftPage) 2..8 else 7..13
        var sum = 0f; var n = 0
        for (i in indices) {
            if (i in arr.indices && arr[i] > 0f) { sum += arr[i]; n++ }
        }
        return if (n > 0) sum / n else -1f
    }

    private fun sliceSpineTip(arr: FloatArray, isLeftPage: Boolean): Float {
        val indices = if (isLeftPage) 13..15 else 0..2
        var sum = 0f; var n = 0
        for (i in indices) {
            if (i in arr.indices && arr[i] > 0f) { sum += arr[i]; n++ }
        }
        return if (n > 0) sum / n else -1f
    }

    /**
     * Removes thumbs/fingers holding down page edges via border-seeded skin-chroma
     * connected-component detection and local paper-texture inpainting.
     */
    fun eraseEdgeFingersRgba(rgba: ByteArray, width: Int, height: Int): ByteArray {
        val total = width * height
        if (width < 8 || height < 8 || rgba.size < total * 4) return rgba.copyOf()

        val marginX = max(3, (width * 0.24f).roundToInt())
        val marginY = max(3, (height * 0.20f).roundToInt())

        val skinCandidate = BooleanArray(total)
        for (y in 0 until height) {
            val inBorderBandY = y < marginY || y >= height - marginY
            for (x in 0 until width) {
                val inBorderBandX = x < marginX || x >= width - marginX
                if (!inBorderBandX && !inBorderBandY) continue
                val o = (y * width + x) * 4
                val r = rgba[o].toInt() and 0xFF
                val g = rgba[o + 1].toInt() and 0xFF
                val b = rgba[o + 2].toInt() and 0xFF
                if (isSkinChromaPixel(r, g, b)) {
                    skinCandidate[y * width + x] = true
                }
            }
        }

        // Iterative BFS seeded strictly from the outer 2-pixel border ring
        val fingerMask = BooleanArray(total)
        val queue = IntArray(total)
        var head = 0
        var tail = 0
        fun trySeed(x: Int, y: Int) {
            val idx = y * width + x
            if (skinCandidate[idx] && !fingerMask[idx]) {
                fingerMask[idx] = true
                queue[tail++] = idx
            }
        }
        for (x in 0 until width) {
            trySeed(x, 0)
            if (height > 1) trySeed(x, height - 1)
        }
        for (y in 0 until height) {
            trySeed(0, y)
            if (width > 1) trySeed(width - 1, y)
        }

        while (head < tail) {
            val cur = queue[head++]
            val cx = cur % width
            val cy = cur / width
            if (cx > 0) {
                val nb = cur - 1
                if (skinCandidate[nb] && !fingerMask[nb]) { fingerMask[nb] = true; queue[tail++] = nb }
            }
            if (cx + 1 < width) {
                val nb = cur + 1
                if (skinCandidate[nb] && !fingerMask[nb]) { fingerMask[nb] = true; queue[tail++] = nb }
            }
            if (cy > 0) {
                val nb = cur - width
                if (skinCandidate[nb] && !fingerMask[nb]) { fingerMask[nb] = true; queue[tail++] = nb }
            }
            if (cy + 1 < height) {
                val nb = cur + width
                if (skinCandidate[nb] && !fingerMask[nb]) { fingerMask[nb] = true; queue[tail++] = nb }
            }
        }

        if (tail == 0) return rgba.copyOf()

        // 2-pixel morphological dilation to absorb finger shadow fringe
        val dilated = fingerMask.copyOf()
        for (y in 0 until height) {
            for (x in 0 until width) {
                if (fingerMask[y * width + x]) continue
                var near = false
                loop@ for (dy in -2..2) {
                    val ny = y + dy
                    if (ny !in 0 until height) continue
                    for (dx in -2..2) {
                        val nx = x + dx
                        if (nx !in 0 until width) continue
                        if (fingerMask[ny * width + nx]) {
                            near = true
                            break@loop
                        }
                    }
                }
                if (near) dilated[y * width + x] = true
            }
        }

        // Estimate clean bright paper RGB from non-finger, low-saturation bright pixels
        var sumR = 0L; var sumG = 0L; var sumB = 0L; var paperCnt = 0L
        val step = max(1, total / 8000)
        var idx = 0
        while (idx < total) {
            if (!dilated[idx]) {
                val o = idx * 4
                val r = rgba[o].toInt() and 0xFF
                val g = rgba[o + 1].toInt() and 0xFF
                val b = rgba[o + 2].toInt() and 0xFF
                val chroma = maxOf(r, g, b) - minOf(r, g, b)
                val luma = (r * 77 + g * 150 + b * 29) ushr 8
                if (luma >= 150 && chroma <= 36) {
                    sumR += r; sumG += g; sumB += b; paperCnt++
                }
            }
            idx += step
        }
        val basePaperR = if (paperCnt > 0) (sumR / paperCnt).toInt() else 244
        val basePaperG = if (paperCnt > 0) (sumG / paperCnt).toInt() else 243
        val basePaperB = if (paperCnt > 0) (sumB / paperCnt).toInt() else 240

        // Inpaint masked finger pixels with local boundary paper average + subtle deterministic paper grain
        val out = rgba.copyOf()
        for (y in 0 until height) {
            for (x in 0 until width) {
                val pIdx = y * width + x
                if (!dilated[pIdx]) continue
                var locR = 0; var locG = 0; var locB = 0; var locN = 0
                val searchR = 10
                for (dir in 0 until 4) {
                    val dx = when (dir) { 0 -> 1; 1 -> -1; else -> 0 }
                    val dy = when (dir) { 2 -> 1; 3 -> -1; else -> 0 }
                    for (stepD in 1..searchR) {
                        val nx = x + dx * stepD
                        val ny = y + dy * stepD
                        if (nx !in 0 until width || ny !in 0 until height) break
                        val nIdx = ny * width + nx
                        if (!dilated[nIdx]) {
                            val no = nIdx * 4
                            val nr = rgba[no].toInt() and 0xFF
                            val ng = rgba[no + 1].toInt() and 0xFF
                            val nb = rgba[no + 2].toInt() and 0xFF
                            if (((nr * 77 + ng * 150 + nb * 29) ushr 8) >= 120) {
                                locR += nr; locG += ng; locB += nb; locN++
                            }
                            break
                        }
                    }
                }
                val pr = if (locN > 0) (locR / locN * 2 + basePaperR) / 3 else basePaperR
                val pg = if (locN > 0) (locG / locN * 2 + basePaperG) / 3 else basePaperG
                val pb = if (locN > 0) (locB / locN * 2 + basePaperB) / 3 else basePaperB
                // Subtle deterministic micro-grain (-1..+1) matching natural paper texture
                val grain = (((x * 73856093) xor (y * 19349663)) and 3) - 1
                val o = pIdx * 4
                out[o] = (pr + grain).coerceIn(0, 255).toByte()
                out[o + 1] = (pg + grain).coerceIn(0, 255).toByte()
                out[o + 2] = (pb + grain).coerceIn(0, 255).toByte()
            }
        }
        return out
    }

    private fun isSkinChromaPixel(r: Int, g: Int, b: Int): Boolean {
        if (r < 75 || g < 34 || b < 18) return false
        if (r <= g || r <= b) return false
        if (r - min(g, b) < 16 || abs(r - g) < 10) return false
        // ITU-R BT.601 full-range YCbCr skin locus
        val cb = 128f - 0.168736f * r - 0.331264f * g + 0.5f * b
        val cr = 128f + 0.5f * r - 0.418688f * g - 0.081312f * b
        return cb in 74f..134f && cr in 130f..184f
    }
}

// ============================================================================
// 3. Offline Reverse Office (.docx / .xlsx / .pptx) ZIP + XML Parser
// ============================================================================
object OfficeReverseDocumentParser {

    private const val MAX_ZIP_ENTRIES = 512
    private const val MAX_TOTAL_UNZIP_BYTES = 64 * 1024 * 1024

    private fun safeXmlDocument(xmlBytes: ByteArray) = runCatching {
        val text = String(xmlBytes, StandardCharsets.UTF_8)
        if (text.contains("<!DOCTYPE", ignoreCase = true) || text.contains("<!ENTITY", ignoreCase = true)) {
            error("已拦截包含外部实体声明的办公文档 XML")
        }
        val dbf = DocumentBuilderFactory.newInstance().apply {
            isNamespaceAware = true
            isExpandEntityReferences = false
            runCatching { isXIncludeAware = false }
            runCatching { setFeature("http://apache.org/xml/features/disallow-doctype-decl", true) }
            runCatching { setFeature("http://xml.org/sax/features/external-general-entities", false) }
            runCatching { setFeature("http://xml.org/sax/features/external-parameter-entities", false) }
        }
        val builder = dbf.newDocumentBuilder()
        builder.setEntityResolver { _, _ -> InputSource(StringReader("")) }
        builder.parse(InputSource(StringReader(text)))
    }.getOrThrow()

    private fun unzipBounded(zipBytes: ByteArray): Map<String, ByteArray> {
        val entries = LinkedHashMap<String, ByteArray>()
        var totalRead = 0
        var count = 0
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                count++
                if (count > MAX_ZIP_ENTRIES) error("文档压缩包条目过多")
                if (!entry.isDirectory) {
                    val name = entry.name.replace('\\', '/').trimStart('/')
                    if (!name.contains("..")) {
                        val baos = ByteArrayOutputStream()
                        val buf = ByteArray(8192)
                        while (true) {
                            val n = zis.read(buf)
                            if (n <= 0) break
                            totalRead += n
                            if (totalRead > MAX_TOTAL_UNZIP_BYTES) error("办公文档解压体积超过 64 MB 安全上限")
                            baos.write(buf, 0, n)
                        }
                        entries[name] = baos.toByteArray()
                    }
                }
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }
        return entries
    }

    fun detectOfficeFormat(entries: Map<String, ByteArray>, fileNameHint: String = ""): OfficeFormatKind {
        return when {
            entries.containsKey("word/document.xml") -> OfficeFormatKind.DOCX
            entries.containsKey("xl/workbook.xml") -> OfficeFormatKind.XLSX
            entries.containsKey("ppt/presentation.xml") -> OfficeFormatKind.PPTX
            fileNameHint.endsWith(".xlsx", ignoreCase = true) -> OfficeFormatKind.XLSX
            fileNameHint.endsWith(".pptx", ignoreCase = true) -> OfficeFormatKind.PPTX
            else -> OfficeFormatKind.DOCX
        }
    }

    fun parseOfficeArchive(zipBytes: ByteArray, fileNameHint: String = "文档"): Result<ParsedOfficeDocument> = runCatching {
        val ext = fileNameHint.substringAfterLast('.', "").lowercase(Locale.ROOT)
        val isZip = zipBytes.size >= 4 && zipBytes[0] == 0x50.toByte() && zipBytes[1] == 0x4B.toByte()
        if (!isZip || ext in setOf("doc", "wps", "xls", "et", "ppt", "dps", "rtf", "epub", "html", "htm", "md", "txt", "csv")) {
            return@runCatching DocUltimateV18Engine.parseLegacyOrRichDocument(zipBytes, fileNameHint).getOrThrow()
        }
        val entries = unzipBounded(zipBytes)
        if (entries.containsKey("META-INF/container.xml") && !entries.containsKey("word/document.xml")) {
            return@runCatching DocUltimateV18Engine.parseEpubToOfficeDoc(zipBytes, fileNameHint.substringAfterLast('/').substringBeforeLast('.'))
        }
        val baseTitle = fileNameHint.substringAfterLast('/').substringBeforeLast('.').ifBlank { "办公文档" }
        when (detectOfficeFormat(entries, fileNameHint)) {
            OfficeFormatKind.DOCX -> parseDocxEntries(entries, baseTitle)
            OfficeFormatKind.XLSX -> parseXlsxEntries(entries, baseTitle)
            OfficeFormatKind.PPTX -> parsePptxEntries(entries, baseTitle)
        }
    }

    private fun parseRelsMap(relsBytes: ByteArray?): Map<String, String> {
        if (relsBytes == null) return emptyMap()
        val doc = runCatching { safeXmlDocument(relsBytes) }.getOrNull() ?: return emptyMap()
        val nodes = doc.getElementsByTagNameNS("*", "Relationship")
        val map = HashMap<String, String>()
        for (i in 0 until nodes.length) {
            val el = nodes.item(i) as? Element ?: continue
            val id = el.getAttribute("Id").trim()
            val target = el.getAttribute("Target").trim()
            if (id.isNotEmpty() && target.isNotEmpty()) map[id] = target
        }
        return map
    }

    private fun resolveRelTarget(baseDir: String, target: String): String {
        val clean = target.replace('\\', '/')
        if (clean.startsWith("/")) return clean.trimStart('/')
        val stack = ArrayDeque<String>()
        baseDir.split('/').filter { it.isNotEmpty() }.forEach { stack.addLast(it) }
        for (seg in clean.split('/')) {
            when {
                seg.isEmpty() || seg == "." -> Unit
                seg == ".." -> if (stack.isNotEmpty()) stack.removeLast()
                else -> stack.addLast(seg)
            }
        }
        return stack.joinToString("/")
    }

    private fun attrLocal(el: Element, localName: String): String {
        if (el.hasAttribute(localName)) return el.getAttribute(localName)
        if (el.hasAttribute("w:$localName")) return el.getAttribute("w:$localName")
        if (el.hasAttribute("m:$localName")) return el.getAttribute("m:$localName")
        if (el.hasAttribute("r:$localName")) return el.getAttribute("r:$localName")
        val attrs = el.attributes
        for (i in 0 until attrs.length) {
            val a = attrs.item(i)
            if (a.localName == localName || a.nodeName.endsWith(":$localName")) {
                return a.nodeValue.orEmpty()
            }
        }
        return ""
    }

    private fun childElementsByLocal(parent: Element, localName: String): List<Element> {
        val out = mutableListOf<Element>()
        var child = parent.firstChild
        while (child != null) {
            if (child.nodeType == Node.ELEMENT_NODE) {
                val el = child as Element
                val ln = el.localName ?: el.tagName.substringAfter(':')
                if (ln == localName) out.add(el)
            }
            child = child.nextSibling
        }
        return out
    }

    private fun parseDocxEntries(entries: Map<String, ByteArray>, title: String): ParsedOfficeDocument {
        val docBytes = entries["word/document.xml"] ?: error("Word 文档缺少 word/document.xml")
        val rels = parseRelsMap(entries["word/_rels/document.xml.rels"])
        val doc = safeXmlDocument(docBytes)

        val paragraphs = mutableListOf<ParsedDocxParagraph>()
        val tables = mutableListOf<RecognizedTable>()
        val images = mutableListOf<ParsedOfficeImage>()
        var twoColumn = false

        val colsNodes = doc.getElementsByTagNameNS("*", "cols")
        for (i in 0 until colsNodes.length) {
            val cEl = colsNodes.item(i) as? Element ?: continue
            val num = attrLocal(cEl, "num").toIntOrNull() ?: 1
            if (num >= 2) twoColumn = true
        }

        val body = doc.getElementsByTagNameNS("*", "body").item(0) as? Element ?: doc.documentElement
        var cur = body.firstChild
        while (cur != null) {
            if (cur.nodeType == Node.ELEMENT_NODE) {
                val el = cur as Element
                when (el.localName ?: el.tagName.substringAfter(':')) {
                    "p" -> parseDocxParagraphElement(el, entries, rels, paragraphs, images)
                    "oMathPara", "oMath" -> {
                        val mathText = flattenOmmlElement(el).trim()
                        if (mathText.isNotEmpty()) {
                            paragraphs.add(ParsedDocxParagraph(text = mathText, fontSizePt = 12f, isFormula = true))
                        }
                    }
                    "tbl" -> parseDocxTableElement(el)?.let { tables.add(it) }
                }
            }
            cur = cur.nextSibling
        }

        return ParsedOfficeDocument(
            format = OfficeFormatKind.DOCX,
            title = title,
            twoColumnLayout = twoColumn,
            paragraphs = paragraphs,
            tables = tables,
            images = images
        )
    }

    private fun parseDocxParagraphElement(
        pEl: Element,
        entries: Map<String, ByteArray>,
        rels: Map<String, String>,
        outParagraphs: MutableList<ParsedDocxParagraph>,
        outImages: MutableList<ParsedOfficeImage>
    ) {
        var headingLevel = 0
        var bold = false
        var fontSizePt = 11f
        var colorHex = "#0F172A"
        var alignCenter = false
        var pageBreak = false

        childElementsByLocal(pEl, "pPr").firstOrNull()?.let { pPr ->
            childElementsByLocal(pPr, "pStyle").firstOrNull()?.let { st ->
                val v = attrLocal(st, "val").lowercase(Locale.ROOT)
                if (v.startsWith("heading")) {
                    headingLevel = v.removePrefix("heading").trim().toIntOrNull()?.coerceIn(1, 4) ?: 1
                }
            }
            childElementsByLocal(pPr, "jc").firstOrNull()?.let { jc ->
                if (attrLocal(jc, "val").equals("center", ignoreCase = true)) alignCenter = true
            }
            if (childElementsByLocal(pPr, "pageBreakBefore").isNotEmpty()) pageBreak = true
        }

        // Extract embedded drawings (<a:blip r:embed="..."/>)
        val blips = pEl.getElementsByTagNameNS("*", "blip")
        for (i in 0 until blips.length) {
            val blip = blips.item(i) as? Element ?: continue
            val rId = attrLocal(blip, "embed")
            val target = rels[rId] ?: continue
            val mediaPath = resolveRelTarget("word", target)
            val imgBytes = entries[mediaPath] ?: continue
            var wPt = 360f
            var hPt = 240f
            val extents = pEl.getElementsByTagNameNS("*", "extent")
            if (extents.length > 0) {
                val extEl = extents.item(0) as? Element
                val cx = extEl?.getAttribute("cx")?.toLongOrNull() ?: 0L
                val cy = extEl?.getAttribute("cy")?.toLongOrNull() ?: 0L
                if (cx > 0L && cy > 0L) {
                    wPt = (cx / 12_700f).coerceIn(24f, 520f)
                    hPt = (cy / 12_700f).coerceIn(24f, 720f)
                }
            }
            val mime = if (mediaPath.endsWith(".png", ignoreCase = true)) "image/png" else "image/jpeg"
            outImages.add(ParsedOfficeImage(imgBytes, mime, wPt, hPt))
        }

        // Check for OMML math formulas inside paragraph
        val sb = StringBuilder()
        var hasFormula = false
        var child = pEl.firstChild
        while (child != null) {
            if (child.nodeType == Node.ELEMENT_NODE) {
                val el = child as Element
                when (el.localName ?: el.tagName.substringAfter(':')) {
                    "r" -> {
                        childElementsByLocal(el, "rPr").firstOrNull()?.let { rPr ->
                            if (childElementsByLocal(rPr, "b").isNotEmpty()) bold = true
                            childElementsByLocal(rPr, "sz").firstOrNull()?.let { sz ->
                                val halfPts = attrLocal(sz, "val").toFloatOrNull()
                                if (halfPts != null && halfPts > 4f) fontSizePt = max(fontSizePt, halfPts * 0.5f)
                            }
                            childElementsByLocal(rPr, "color").firstOrNull()?.let { col ->
                                val hex = attrLocal(col, "val").trim()
                                if (hex.length == 6 && !hex.equals("auto", ignoreCase = true)) {
                                    colorHex = "#$hex"
                                }
                            }
                        }
                        var rc = el.firstChild
                        while (rc != null) {
                            if (rc.nodeType == Node.ELEMENT_NODE) {
                                val rChild = rc as Element
                                when (rChild.localName ?: rChild.tagName.substringAfter(':')) {
                                    "t" -> sb.append(rChild.textContent.orEmpty())
                                    "tab" -> sb.append("    ")
                                    "br" -> {
                                        if (attrLocal(rChild, "type").equals("page", ignoreCase = true)) {
                                            pageBreak = true
                                        }
                                        sb.append('\n')
                                    }
                                }
                            }
                            rc = rc.nextSibling
                        }
                    }
                    "oMathPara", "oMath" -> {
                        hasFormula = true
                        val formulaStr = flattenOmmlElement(el).trim()
                        if (formulaStr.isNotEmpty()) {
                            if (sb.isNotEmpty() && !sb.endsWith(' ')) sb.append(' ')
                            sb.append(formulaStr)
                        }
                    }
                }
            }
            child = child.nextSibling
        }

        val text = sb.toString().trimEnd()
        if (text.isNotEmpty() || pageBreak) {
            if (headingLevel == 0 && fontSizePt >= 15.5f && bold) {
                headingLevel = if (fontSizePt >= 17.5f) 1 else 2
            }
            outParagraphs.add(
                ParsedDocxParagraph(
                    text = text,
                    headingLevel = headingLevel,
                    bold = bold || headingLevel > 0,
                    fontSizePt = fontSizePt,
                    colorHex = colorHex,
                    alignCenter = alignCenter,
                    isFormula = hasFormula,
                    pageBreakBefore = pageBreak
                )
            )
        }
    }

    private fun flattenOmmlElement(el: Element): String {
        val ln = el.localName ?: el.tagName.substringAfter(':')
        return when (ln) {
            "t" -> el.textContent.orEmpty()
            "f" -> {
                val num = childElementsByLocal(el, "num").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                val den = childElementsByLocal(el, "den").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                "($num)/($den)"
            }
            "sSup" -> {
                val base = childElementsByLocal(el, "e").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                val sup = childElementsByLocal(el, "sup").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                "$base^($sup)"
            }
            "sSub" -> {
                val base = childElementsByLocal(el, "e").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                val sub = childElementsByLocal(el, "sub").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                "${base}_${sub}"
            }
            "sSubSup" -> {
                val base = childElementsByLocal(el, "e").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                val sub = childElementsByLocal(el, "sub").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                val sup = childElementsByLocal(el, "sup").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                "${base}_${sub}^($sup)"
            }
            "rad" -> {
                val deg = childElementsByLocal(el, "deg").firstOrNull()?.let { flattenOmmlChildren(it) }?.trim().orEmpty()
                val rad = childElementsByLocal(el, "e").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                if (deg.isNotEmpty()) "${deg}√($rad)" else "√($rad)"
            }
            "nary" -> {
                val chr = childElementsByLocal(el, "naryPr").firstOrNull()
                    ?.let { childElementsByLocal(it, "chr").firstOrNull() }
                    ?.let { attrLocal(it, "val") }
                    ?.ifBlank { "∫" } ?: "∫"
                val sub = childElementsByLocal(el, "sub").firstOrNull()?.let { flattenOmmlChildren(it) }?.trim().orEmpty()
                val sup = childElementsByLocal(el, "sup").firstOrNull()?.let { flattenOmmlChildren(it) }?.trim().orEmpty()
                val body = childElementsByLocal(el, "e").firstOrNull()?.let { flattenOmmlChildren(it) }.orEmpty()
                buildString {
                    append(chr)
                    if (sub.isNotEmpty()) append("_").append(sub)
                    if (sup.isNotEmpty()) append("^").append(sup)
                    append(' ').append(body)
                }
            }
            "m" -> {
                val mrs = childElementsByLocal(el, "mr").map { mr ->
                    childElementsByLocal(mr, "e").joinToString(", ") { flattenOmmlChildren(it) }
                }
                "[${mrs.joinToString("; ")}]"
            }
            else -> flattenOmmlChildren(el)
        }
    }

    private fun flattenOmmlChildren(parent: Element): String {
        val sb = StringBuilder()
        var c = parent.firstChild
        while (c != null) {
            if (c.nodeType == Node.ELEMENT_NODE) {
                sb.append(flattenOmmlElement(c as Element))
            }
            c = c.nextSibling
        }
        return sb.toString()
    }

    private fun parseDocxTableElement(tblEl: Element): RecognizedTable? {
        val trList = childElementsByLocal(tblEl, "tr")
        if (trList.isEmpty()) return null

        data class RawTc(val text: String, val gridSpan: Int, val vMergeState: Int) // 0=none, 1=restart, 2=continue

        val rawRows = mutableListOf<List<RawTc>>()
        var maxCols = 1
        for (tr in trList) {
            val tcs = childElementsByLocal(tr, "tc")
            val rowCells = mutableListOf<RawTc>()
            var colSum = 0
            for (tc in tcs) {
                var span = 1
                var vm = 0
                childElementsByLocal(tc, "tcPr").firstOrNull()?.let { tcPr ->
                    childElementsByLocal(tcPr, "gridSpan").firstOrNull()?.let { gs ->
                        span = (attrLocal(gs, "val").toIntOrNull() ?: 1).coerceAtLeast(1)
                    }
                    childElementsByLocal(tcPr, "vMerge").firstOrNull()?.let { vEl ->
                        val vVal = attrLocal(vEl, "val")
                        vm = if (vVal.equals("restart", ignoreCase = true)) 1 else 2
                    }
                }
                val cellParas = childElementsByLocal(tc, "p").mapNotNull { p ->
                    val ts = p.getElementsByTagNameNS("*", "t")
                    val sb = StringBuilder()
                    for (k in 0 until ts.length) sb.append(ts.item(k).textContent.orEmpty())
                    sb.toString().trim().takeIf { it.isNotEmpty() }
                }
                rowCells.add(RawTc(cellParas.joinToString("\n"), span, vm))
                colSum += span
            }
            if (colSum > maxCols) maxCols = colSum
            rawRows.add(rowCells)
        }

        val rowCount = rawRows.size
        val grid = Array(rowCount) { Array(maxCols) { "" } }
        val vStateGrid = Array(rowCount) { IntArray(maxCols) }
        val hSpanGrid = Array(rowCount) { IntArray(maxCols) { 1 } }

        for (r in 0 until rowCount) {
            var c = 0
            for (cell in rawRows[r]) {
                if (c >= maxCols) break
                val span = cell.gridSpan.coerceAtMost(maxCols - c)
                grid[r][c] = cell.text
                hSpanGrid[r][c] = span
                vStateGrid[r][c] = cell.vMergeState
                c += span
            }
        }

        val merges = mutableListOf<TableMergedRegion>()
        val visited = Array(rowCount) { BooleanArray(maxCols) }
        for (r in 0 until rowCount) {
            for (c in 0 until maxCols) {
                if (visited[r][c]) continue
                val cs = hSpanGrid[r][c].coerceAtLeast(1)
                var rs = 1
                if (vStateGrid[r][c] == 1) {
                    while (r + rs < rowCount && vStateGrid[r + rs][c] == 2 && hSpanGrid[r + rs][c] == cs) {
                        rs++
                    }
                }
                if (rs > 1 || cs > 1) {
                    merges.add(TableMergedRegion(r, c, rs, cs))
                    for (rr in r until (r + rs).coerceAtMost(rowCount)) {
                        for (cc in c until (c + cs).coerceAtMost(maxCols)) {
                            visited[rr][cc] = true
                        }
                    }
                }
            }
        }

        return RecognizedTable(
            rows = grid.map { it.toList() },
            columnCount = maxCols,
            mergedRegions = merges
        )
    }

    private fun parseExcelColIndex(cellRef: String): Pair<Int, Int>? {
        var i = 0
        var col = 0
        while (i < cellRef.length && cellRef[i].isLetter()) {
            col = col * 26 + (cellRef[i].uppercaseChar() - 'A' + 1)
            i++
        }
        if (col <= 0 || i >= cellRef.length) return null
        val row = cellRef.substring(i).toIntOrNull() ?: return null
        if (row <= 0) return null
        return (row - 1) to (col - 1)
    }

    private fun parseXlsxEntries(entries: Map<String, ByteArray>, title: String): ParsedOfficeDocument {
        val sharedStrings = mutableListOf<String>()
        entries["xl/sharedStrings.xml"]?.let { ssBytes ->
            val ssDoc = safeXmlDocument(ssBytes)
            val siNodes = ssDoc.getElementsByTagNameNS("*", "si")
            for (i in 0 until siNodes.length) {
                val si = siNodes.item(i) as? Element ?: continue
                val tNodes = si.getElementsByTagNameNS("*", "t")
                val sb = StringBuilder()
                for (k in 0 until tNodes.length) sb.append(tNodes.item(k).textContent.orEmpty())
                sharedStrings.add(sb.toString())
            }
        }

        val wbRels = parseRelsMap(entries["xl/_rels/workbook.xml.rels"])
        val sheetMetas = mutableListOf<Pair<String, String>>()
        entries["xl/workbook.xml"]?.let { wbBytes ->
            val wbDoc = safeXmlDocument(wbBytes)
            val sNodes = wbDoc.getElementsByTagNameNS("*", "sheet")
            for (i in 0 until sNodes.length) {
                val sEl = sNodes.item(i) as? Element ?: continue
                val sName = sEl.getAttribute("name").ifBlank { "工作表${i + 1}" }
                val rId = attrLocal(sEl, "id")
                val target = wbRels[rId] ?: "worksheets/sheet${i + 1}.xml"
                sheetMetas.add(sName to resolveRelTarget("xl", target))
            }
        }
        if (sheetMetas.isEmpty()) {
            entries.keys.filter { it.startsWith("xl/worksheets/sheet") && it.endsWith(".xml") }
                .sorted()
                .forEachIndexed { idx, path -> sheetMetas.add("工作表${idx + 1}" to path) }
        }

        val sheets = mutableListOf<ParsedOfficeSheet>()
        for ((sheetName, sheetPath) in sheetMetas) {
            val sheetBytes = entries[sheetPath] ?: continue
            val doc = safeXmlDocument(sheetBytes)
            val cellMap = HashMap<Pair<Int, Int>, String>()
            var maxRow = -1
            var maxCol = -1

            val rowNodes = doc.getElementsByTagNameNS("*", "row")
            for (rIdx in 0 until rowNodes.length) {
                val rowEl = rowNodes.item(rIdx) as? Element ?: continue
                val fallbackRow = (rowEl.getAttribute("r").toIntOrNull() ?: (rIdx + 1)) - 1
                val cNodes = childElementsByLocal(rowEl, "c")
                for (cIdx in 0 until cNodes.size) {
                    val cEl = cNodes[cIdx]
                    val ref = cEl.getAttribute("r")
                    val (row, col) = parseExcelColIndex(ref) ?: (fallbackRow to cIdx)
                    val cType = cEl.getAttribute("t")
                    val value = when (cType) {
                        "s" -> {
                            val idx = childElementsByLocal(cEl, "v").firstOrNull()?.textContent?.trim()?.toIntOrNull()
                            if (idx != null && idx in sharedStrings.indices) sharedStrings[idx] else ""
                        }
                        "inlineStr" -> {
                            val ts = cEl.getElementsByTagNameNS("*", "t")
                            buildString { for (k in 0 until ts.length) append(ts.item(k).textContent.orEmpty()) }
                        }
                        "b" -> if (childElementsByLocal(cEl, "v").firstOrNull()?.textContent?.trim() == "1") "TRUE" else "FALSE"
                        else -> childElementsByLocal(cEl, "v").firstOrNull()?.textContent?.trim().orEmpty()
                    }
                    if (row in 0..4000 && col in 0..128) {
                        cellMap[row to col] = value
                        if (row > maxRow) maxRow = row
                        if (col > maxCol) maxCol = col
                    }
                }
            }

            val merges = mutableListOf<TableMergedRegion>()
            val mergeNodes = doc.getElementsByTagNameNS("*", "mergeCell")
            for (i in 0 until mergeNodes.length) {
                val mEl = mergeNodes.item(i) as? Element ?: continue
                val ref = mEl.getAttribute("ref").trim()
                val parts = ref.split(':')
                if (parts.size == 2) {
                    val a = parseExcelColIndex(parts[0])
                    val b = parseExcelColIndex(parts[1])
                    if (a != null && b != null) {
                        val r0 = min(a.first, b.first)
                        val c0 = min(a.second, b.second)
                        val r1 = max(a.first, b.first)
                        val c1 = max(a.second, b.second)
                        maxRow = max(maxRow, r1)
                        maxCol = max(maxCol, c1)
                        val reg = TableMergedRegion(r0, c0, r1 - r0 + 1, c1 - c0 + 1)
                        if (reg.isMultiCell) merges.add(reg)
                    }
                }
            }

            val totalRows = (maxRow + 1).coerceAtLeast(1)
            val totalCols = (maxCol + 1).coerceAtLeast(1)
            val rows = List(totalRows) { r ->
                List(totalCols) { c -> cellMap[r to c].orEmpty() }
            }
            sheets.add(ParsedOfficeSheet(sheetName, RecognizedTable(rows, totalCols, merges)))
        }

        return ParsedOfficeDocument(
            format = OfficeFormatKind.XLSX,
            title = title,
            sheets = sheets,
            tables = sheets.map { it.table }
        )
    }

    private fun parsePptxEntries(entries: Map<String, ByteArray>, title: String): ParsedOfficeDocument {
        var slideWidthPt = 960f
        var slideHeightPt = 540f
        val slidePaths = mutableListOf<String>()

        val presRels = parseRelsMap(entries["ppt/_rels/presentation.xml.rels"])
        entries["ppt/presentation.xml"]?.let { presBytes ->
            val presDoc = safeXmlDocument(presBytes)
            val szEl = presDoc.getElementsByTagNameNS("*", "sldSz").item(0) as? Element
            if (szEl != null) {
                val cx = szEl.getAttribute("cx").toLongOrNull() ?: 12_192_000L
                val cy = szEl.getAttribute("cy").toLongOrNull() ?: 6_858_000L
                slideWidthPt = (cx / 12_700f).coerceIn(320f, 1600f)
                slideHeightPt = (cy / 12_700f).coerceIn(240f, 1200f)
            }
            val sldIds = presDoc.getElementsByTagNameNS("*", "sldId")
            for (i in 0 until sldIds.length) {
                val el = sldIds.item(i) as? Element ?: continue
                val rId = attrLocal(el, "id")
                val target = presRels[rId] ?: continue
                slidePaths.add(resolveRelTarget("ppt", target))
            }
        }
        if (slidePaths.isEmpty()) {
            entries.keys.filter { it.matches(Regex("""ppt/slides/slide\d+\.xml""")) }
                .sortedBy { Regex("""\d+""").find(it)?.value?.toIntOrNull() ?: 0 }
                .forEach { slidePaths.add(it) }
        }

        val slides = mutableListOf<ParsedPptxSlide>()
        slidePaths.forEachIndexed { idx, sPath ->
            val sBytes = entries[sPath] ?: return@forEachIndexed
            val sDoc = safeXmlDocument(sBytes)
            val slideFileName = sPath.substringAfterLast('/')
            val sRels = parseRelsMap(entries["ppt/slides/_rels/$slideFileName.rels"])

            val shapes = mutableListOf<ParsedPptxTextShape>()
            val images = mutableListOf<ParsedOfficeImage>()

            // Slide pictures (<p:pic>)
            val picNodes = sDoc.getElementsByTagNameNS("*", "pic")
            for (pIdx in 0 until picNodes.length) {
                val pic = picNodes.item(pIdx) as? Element ?: continue
                val blip = pic.getElementsByTagNameNS("*", "blip").item(0) as? Element ?: continue
                val rId = attrLocal(blip, "embed")
                val target = sRels[rId] ?: continue
                val mediaPath = resolveRelTarget("ppt/slides", target)
                val imgBytes = entries[mediaPath] ?: continue
                val (xPt, yPt, wPt, hPt) = extractXfrmBoxPt(pic, slideWidthPt, slideHeightPt)
                val mime = if (mediaPath.endsWith(".png", ignoreCase = true)) "image/png" else "image/jpeg"
                images.add(ParsedOfficeImage(imgBytes, mime, wPt, hPt, xPt, yPt))
            }

            // Text shapes (<p:sp>)
            val spNodes = sDoc.getElementsByTagNameNS("*", "sp")
            for (sIdx in 0 until spNodes.length) {
                val sp = spNodes.item(sIdx) as? Element ?: continue
                val txBody = childElementsByLocal(sp, "txBody").firstOrNull() ?: continue
                val paras = childElementsByLocal(txBody, "p")
                val lines = mutableListOf<String>()
                var fontSizePt = 16f
                var bold = false
                var colorHex = "#0F172A"
                for (p in paras) {
                    val runs = childElementsByLocal(p, "r")
                    val lineSb = StringBuilder()
                    for (r in runs) {
                        childElementsByLocal(r, "rPr").firstOrNull()?.let { rPr ->
                            val szHundredths = rPr.getAttribute("sz").toFloatOrNull()
                            if (szHundredths != null && szHundredths > 200f) {
                                fontSizePt = (szHundredths / 100f).coerceIn(8f, 72f)
                            }
                            if (rPr.getAttribute("b") == "1") bold = true
                            val srgb = rPr.getElementsByTagNameNS("*", "srgbClr").item(0) as? Element
                            val v = srgb?.getAttribute("val").orEmpty()
                            if (v.length == 6) colorHex = "#$v"
                        }
                        childElementsByLocal(r, "t").forEach { t -> lineSb.append(t.textContent.orEmpty()) }
                    }
                    if (lineSb.isNotEmpty()) lines.add(lineSb.toString())
                }
                val fullText = lines.joinToString("\n").trim()
                if (fullText.isEmpty()) continue
                val (xPt, yPt, wPt, hPt) = extractXfrmBoxPt(sp, slideWidthPt * 0.8f, 48f)
                val spPr = childElementsByLocal(sp, "spPr").firstOrNull()
                val hasSolidBackdrop = spPr?.let { childElementsByLocal(it, "solidFill").isNotEmpty() } ?: false
                shapes.add(
                    ParsedPptxTextShape(
                        text = fullText,
                        xPt = xPt,
                        yPt = yPt,
                        widthPt = wPt,
                        heightPt = hPt,
                        fontSizePt = fontSizePt,
                        bold = bold,
                        colorHex = colorHex,
                        hasWhiteBackdrop = hasSolidBackdrop
                    )
                )
            }

            slides.add(
                ParsedPptxSlide(
                    index = idx,
                    widthPt = slideWidthPt,
                    heightPt = slideHeightPt,
                    shapes = shapes,
                    images = images
                )
            )
        }

        return ParsedOfficeDocument(
            format = OfficeFormatKind.PPTX,
            title = title,
            slides = slides
        )
    }

    private fun extractXfrmBoxPt(container: Element, defaultW: Float, defaultH: Float): FloatArray {
        val xfrm = container.getElementsByTagNameNS("*", "xfrm").item(0) as? Element
            ?: return floatArrayOf(24f, 24f, defaultW, defaultH)
        val off = childElementsByLocal(xfrm, "off").firstOrNull()
        val ext = childElementsByLocal(xfrm, "ext").firstOrNull()
        val xPt = ((off?.getAttribute("x")?.toLongOrNull() ?: 0L) / 12_700f).coerceAtLeast(0f)
        val yPt = ((off?.getAttribute("y")?.toLongOrNull() ?: 0L) / 12_700f).coerceAtLeast(0f)
        val wPt = ((ext?.getAttribute("cx")?.toLongOrNull() ?: 0L) / 12_700f).let { if (it > 4f) it else defaultW }
        val hPt = ((ext?.getAttribute("cy")?.toLongOrNull() ?: 0L) / 12_700f).let { if (it > 4f) it else defaultH }
        return floatArrayOf(xPt, yPt, wPt, hPt)
    }
}

// ============================================================================
// 4. Visual PDF Page Editor State Helpers & Pure-JVM Official Red Seal Rasterizer
// ============================================================================
object PdfVisualEditorEngine {

    fun reorderPage(pages: List<PdfVisualPageState>, fromIndex: Int, toIndex: Int): List<PdfVisualPageState> {
        if (fromIndex !in pages.indices || toIndex !in pages.indices || fromIndex == toIndex) return pages
        val m = pages.toMutableList()
        val item = m.removeAt(fromIndex)
        m.add(toIndex, item)
        return m
    }

    fun rotatePage90(pages: List<PdfVisualPageState>, index: Int): List<PdfVisualPageState> {
        if (index !in pages.indices) return pages
        return pages.mapIndexed { i, p ->
            if (i == index) p.copy(rotationDeg = (p.rotationDeg + 90) % 360) else p
        }
    }

    fun toggleDeletePage(pages: List<PdfVisualPageState>, index: Int): List<PdfVisualPageState> {
        if (index !in pages.indices) return pages
        val activeCount = pages.count { !it.deleted }
        val target = pages[index]
        if (!target.deleted && activeCount <= 1) return pages // Always keep at least 1 page
        return pages.mapIndexed { i, p ->
            if (i == index) p.copy(deleted = !p.deleted) else p
        }
    }

    /**
     * Pure-JVM RGBA8 official red seal rasterizer (Circular or Oval outer double rim
     * + center 5-pointed star + decorative arc ticks) for pure-JVM testing & RGBA pipelines.
     */
    fun rasterizeOfficialSealRgba(
        config: OfficialSealConfig,
        width: Int = 240,
        height: Int = if (config.shape == OfficialSealShape.OVAL) 168 else 240
    ): ByteArray {
        val w = width.coerceIn(48, 1200)
        val h = height.coerceIn(48, 1200)
        val out = ByteArray(w * h * 4)
        val rgb = ColorToolkit.parseHexRgb(config.colorHex)
        val sr = rgb[0].coerceIn(0, 255)
        val sg = rgb[1].coerceIn(0, 255)
        val sb = rgb[2].coerceIn(0, 255)

        val cx = (w - 1) * 0.5f
        val cy = (h - 1) * 0.5f
        val rx = w * 0.45f
        val ry = h * 0.45f
        val rimHalf = max(1.6f, min(w, h) * 0.022f)
        val starR = min(rx, ry) * 0.30f

        for (y in 0 until h) {
            for (x in 0 until w) {
                val dx = (x - cx) / max(1f, rx)
                val dy = (y - cy) / max(1f, ry)
                val ellDist = sqrt(dx * dx + dy * dy)
                val pxDistFromRim = abs(ellDist - 1f) * min(rx, ry)

                var alpha = 0f
                // Outer primary crimson ring
                if (pxDistFromRim <= rimHalf) {
                    alpha = max(alpha, (1f - (pxDistFromRim / (rimHalf + 0.8f))).coerceIn(0.45f, 0.94f))
                }
                // Inner thin ring
                val innerDist = abs(ellDist - 0.90f) * min(rx, ry)
                if (innerDist <= rimHalf * 0.42f) {
                    alpha = max(alpha, 0.78f)
                }

                // 5-pointed center star
                if (config.showCenterStar && pointInFivePointStar(x - cx, y - cy, starR)) {
                    alpha = max(alpha, 0.92f)
                }

                if (alpha > 0.02f) {
                    val o = (y * w + x) * 4
                    out[o] = sr.toByte()
                    out[o + 1] = sg.toByte()
                    out[o + 2] = sb.toByte()
                    out[o + 3] = (alpha * 238f).roundToInt().coerceIn(0, 255).toByte()
                }
            }
        }
        return out
    }

    private fun pointInFivePointStar(px: Float, py: Float, outerR: Float): Boolean {
        val r = hypot(px.toDouble(), py.toDouble()).toFloat()
        if (r > outerR) return false
        val innerR = outerR * 0.382f
        if (r <= innerR * 0.85f) return true
        val verts = FloatArray(20)
        for (i in 0 until 10) {
            val rad = if (i % 2 == 0) outerR else innerR
            val ang = -PI / 2.0 + i * (PI / 5.0)
            verts[i * 2] = (cos(ang) * rad).toFloat()
            verts[i * 2 + 1] = (sin(ang) * rad).toFloat()
        }
        var inside = false
        var j = 9
        for (i in 0 until 10) {
            val xi = verts[i * 2]; val yi = verts[i * 2 + 1]
            val xj = verts[j * 2]; val yj = verts[j * 2 + 1]
            val intersect = ((yi > py) != (yj > py)) &&
                (px < (xj - xi) * (py - yi) / ((yj - yi).let { if (abs(it) < 1e-6f) 1e-6f else it }) + xi)
            if (intersect) inside = !inside
            j = i
        }
        return inside
    }
}

// ============================================================================
// 5. Cloud OAuth 2.0 PKCE + Auto Refresh Token & Bidirectional DocVault Sync
// ============================================================================
object CloudOAuthPkceEngine {

    const val DOC_VAULT_REMOTE_DIR = "/PinShot-DocVault"

    private val secureRandom = SecureRandom()

    fun generateCodeVerifier(byteLength: Int = 32): String {
        val bytes = ByteArray(byteLength.coerceIn(32, 64))
        secureRandom.nextBytes(bytes)
        return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
    }

    fun computeCodeChallengeS256(codeVerifier: String): String {
        val sha256 = MessageDigest.getInstance("SHA-256")
            .digest(codeVerifier.toByteArray(StandardCharsets.US_ASCII))
        return Base64.getUrlEncoder().withoutPadding().encodeToString(sha256)
    }

    fun generateStateToken(): String {
        val bytes = ByteArray(16)
        secureRandom.nextBytes(bytes)
        return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
    }

    private fun urlEnc(v: String): String =
        URLEncoder.encode(v, StandardCharsets.UTF_8.name()).replace("+", "%20")

    fun createPkceSession(
        provider: CloudOAuthProvider,
        clientId: String,
        redirectUri: String,
        scopes: List<String> = provider.defaultScopes,
        nowMs: Long = System.currentTimeMillis()
    ): CloudOAuthPkceSession {
        val cleanClient = clientId.trim()
        require(cleanClient.isNotEmpty()) { "请先填写 ${provider.label} 应用 Client ID" }
        val cleanRedirect = redirectUri.trim().ifEmpty { "http://127.0.0.1:53682/oauth/callback" }
        val verifier = generateCodeVerifier(32)
        val challenge = computeCodeChallengeS256(verifier)
        val state = generateStateToken()
        val authUrl = buildAuthorizationUrl(
            provider = provider,
            clientId = cleanClient,
            redirectUri = cleanRedirect,
            state = state,
            codeChallenge = challenge,
            scopes = scopes
        )
        return CloudOAuthPkceSession(
            provider = provider,
            clientId = cleanClient,
            redirectUri = cleanRedirect,
            state = state,
            codeVerifier = verifier,
            codeChallenge = challenge,
            authorizeUrl = authUrl,
            createdAtMs = nowMs
        )
    }

    fun buildAuthorizationUrl(
        provider: CloudOAuthProvider,
        clientId: String,
        redirectUri: String,
        state: String,
        codeChallenge: String,
        scopes: List<String> = provider.defaultScopes
    ): String {
        val scopeSep = if (provider == CloudOAuthProvider.ALIYUN_DRIVE || provider == CloudOAuthProvider.BAIDU_NETDISK) "," else " "
        val scopeJoined = scopes.ifEmpty { provider.defaultScopes }.joinToString(scopeSep)
        val params = linkedMapOf(
            "client_id" to clientId.trim(),
            "redirect_uri" to redirectUri.trim(),
            "response_type" to "code",
            "scope" to scopeJoined,
            "state" to state.trim(),
            "code_challenge" to codeChallenge.trim(),
            "code_challenge_method" to "S256"
        )
        if (provider == CloudOAuthProvider.BAIDU_NETDISK) {
            params["display"] = "mobile"
            params["force_login"] = "0"
        }
        val query = params.entries.joinToString("&") { (k, v) -> "${urlEnc(k)}=${urlEnc(v)}" }
        return "${provider.authorizeEndpoint}?$query"
    }

    fun parseRedirectCallbackOrCode(
        callbackUrlOrCode: String,
        expectedState: String = ""
    ): Result<String> = runCatching {
        val trimmed = callbackUrlOrCode.trim()
        if (trimmed.isEmpty()) error("未收到授权码或回调链接")
        // Allow direct raw code paste if no URL query is present
        if (!trimmed.contains("://") && !trimmed.contains("?") && !trimmed.contains("code=")) {
            require(!trimmed.contains(' ') && trimmed.length in 4..2048) { "授权码格式无效" }
            return@runCatching trimmed
        }
        val queryPart = trimmed.substringAfter('?', trimmed).substringBefore('#')
        val params = LinkedHashMap<String, String>()
        for (pair in queryPart.split('&')) {
            val idx = pair.indexOf('=')
            if (idx <= 0) continue
            val k = URLDecoder.decode(pair.substring(0, idx), StandardCharsets.UTF_8.name())
            val v = URLDecoder.decode(pair.substring(idx + 1), StandardCharsets.UTF_8.name())
            params[k] = v
        }
        val oauthErr = params["error"].orEmpty()
        if (oauthErr.isNotEmpty()) {
            val desc = params["error_description"].orEmpty().ifBlank { oauthErr }
            error("授权被拒绝或失败：$desc")
        }
        if (expectedState.isNotBlank()) {
            val gotState = params["state"].orEmpty()
            if (gotState.isNotEmpty() && gotState != expectedState) {
                error("OAuth 状态校验不匹配（已拦截潜在跨站伪造回调）")
            }
        }
        val code = params["code"].orEmpty().trim()
        if (code.isEmpty()) error("回调链接中未包含有效授权码 (code)")
        code
    }

    fun parseOAuthTokenResponseJson(
        provider: CloudOAuthProvider,
        json: String,
        nowMs: Long = System.currentTimeMillis(),
        fallbackRefreshToken: String = "",
        clientId: String = "",
        clientSecret: String = "",
        redirectUri: String = ""
    ): Result<CloudOAuthTokenBundle> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        val err = obj.optString("error", "").ifBlank { obj.optString("code", "") }
        if (err.isNotEmpty() && obj.optString("access_token", "").isBlank()) {
            val desc = obj.optString("error_description", "").ifBlank { obj.optString("message", err) }
            error("${provider.label} 令牌换取失败 ($err)：$desc")
        }
        val access = obj.optString("access_token", "").trim()
        if (access.isEmpty()) error("${provider.label} 未返回有效的 access_token")
        val refresh = obj.optString("refresh_token", "").trim().ifEmpty { fallbackRefreshToken.trim() }
        val expiresInSec = obj.optLong("expires_in", 7200L).coerceAtLeast(60L)
        CloudOAuthTokenBundle(
            provider = provider,
            accessToken = access,
            refreshToken = refresh,
            expiresAtMs = nowMs + expiresInSec * 1000L,
            tokenType = obj.optString("token_type", "Bearer").ifBlank { "Bearer" },
            scope = obj.optString("scope", ""),
            clientId = clientId,
            clientSecret = clientSecret,
            redirectUri = redirectUri
        )
    }

    fun isTokenExpiringSoon(
        bundle: CloudOAuthTokenBundle,
        nowMs: Long = System.currentTimeMillis(),
        skewMs: Long = 120_000L
    ): Boolean {
        if (bundle.expiresAtMs <= 0L) return false
        return nowMs + skewMs >= bundle.expiresAtMs
    }

    fun isOneDriveGraphEndpoint(endpoint: String): Boolean {
        val low = endpoint.trim().lowercase(Locale.ROOT)
        return low.isEmpty() || low.contains("graph.microsoft.com") || low.contains("onedrive.live.com")
    }

    fun isGoogleDriveApiEndpoint(endpoint: String): Boolean {
        val low = endpoint.trim().lowercase(Locale.ROOT)
        return low.isEmpty() || low.contains("googleapis.com") || low.contains("drive.google.com")
    }

    fun isDropboxApiEndpoint(endpoint: String): Boolean {
        val low = endpoint.trim().lowercase(Locale.ROOT)
        return low.isEmpty() || low.contains("dropboxapi.com") || low.contains("dropbox.com")
    }

    fun isQuarkOpenApiEndpoint(endpoint: String): Boolean {
        val low = endpoint.trim().lowercase(Locale.ROOT)
        return low.contains("drive-pc.quark.cn") || low.contains("pan.quark.cn")
    }

    fun isTianyiOpenApiEndpoint(endpoint: String): Boolean {
        val low = endpoint.trim().lowercase(Locale.ROOT)
        return low.isEmpty() || low.contains("cloud.189.cn") || low.contains("open.e.189.cn")
    }

    fun isDrive115ApiEndpoint(endpoint: String): Boolean {
        val low = endpoint.trim().lowercase(Locale.ROOT)
        return low.isEmpty() || low.contains("proapi.115.com") || low.contains("webapi.115.com") || low.contains("115.com")
    }

    fun parseGoogleDriveFileListJson(json: String, sourceId: String, currentDir: String): Result<List<CloudDriveDocItem>> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        obj.optJSONObject("error")?.let { e -> error("Google Drive 接口错误：${e.optString("message", "未知错误")}") }
        val arr = obj.optJSONArray("files") ?: JSONArray()
        val normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        val out = mutableListOf<CloudDriveDocItem>()
        for (i in 0 until arr.length()) {
            val it = arr.optJSONObject(i) ?: continue
            val id = it.optString("id", "").trim()
            val name = it.optString("name", "").trim()
            if (id.isEmpty() || name.isEmpty()) continue
            val mime = it.optString("mimeType", "")
            val isDir = mime == "application/vnd.google-apps.folder"
            val ext = if (isDir) "" else name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val modMs = runCatching { Instant.parse(it.optString("modifiedTime", "")).toEpochMilli() }.getOrDefault(0L)
            out.add(
                CloudDriveDocItem(
                    id = "${sourceId}_gd_$id",
                    sourceId = sourceId,
                    name = name,
                    remotePath = if (normDir == "/") "/$name" else "$normDir/$name",
                    isDirectory = isDir,
                    sizeBytes = if (isDir) 0L else it.optString("size", "0").toLongOrNull() ?: it.optLong("size", 0L),
                    modifiedMs = modMs,
                    mimeType = mime.ifBlank { CloudDriveOpenApiParser.guessDocMimeType(ext, isDir) },
                    extension = ext,
                    providerFileId = id
                )
            )
        }
        out.sortedWith(compareByDescending<CloudDriveDocItem> { it.isDirectory }.thenBy { it.name.lowercase(Locale.ROOT) })
    }

    fun parseDropboxFileListJson(json: String, sourceId: String, currentDir: String): Result<List<CloudDriveDocItem>> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        if (obj.has("error_summary")) error("Dropbox 接口错误：${obj.optString("error_summary")}")
        val arr = obj.optJSONArray("entries") ?: JSONArray()
        val normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        val out = mutableListOf<CloudDriveDocItem>()
        for (i in 0 until arr.length()) {
            val it = arr.optJSONObject(i) ?: continue
            val name = it.optString("name", "").trim()
            if (name.isEmpty()) continue
            val isDir = it.optString(".tag", "") == "folder"
            val pathDisplay = it.optString("path_display", if (normDir == "/") "/$name" else "$normDir/$name")
            val ext = if (isDir) "" else name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val modMs = runCatching { Instant.parse(it.optString("server_modified", "")).toEpochMilli() }.getOrDefault(0L)
            val id = it.optString("id", pathDisplay)
            out.add(
                CloudDriveDocItem(
                    id = "${sourceId}_dbx_${id.hashCode()}",
                    sourceId = sourceId,
                    name = name,
                    remotePath = DocScannerAlgorithms.normalizeRemoteDir(pathDisplay),
                    isDirectory = isDir,
                    sizeBytes = if (isDir) 0L else it.optLong("size", 0L),
                    modifiedMs = modMs,
                    mimeType = CloudDriveOpenApiParser.guessDocMimeType(ext, isDir),
                    extension = ext,
                    providerFileId = pathDisplay
                )
            )
        }
        out.sortedWith(compareByDescending<CloudDriveDocItem> { it.isDirectory }.thenBy { it.name.lowercase(Locale.ROOT) })
    }

    fun parseQuarkOrDomesticCloudListJson(
        json: String,
        sourceId: String,
        currentDir: String,
        providerTag: String
    ): Result<List<CloudDriveDocItem>> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        val dataObj = obj.optJSONObject("data") ?: obj
        val arr = dataObj.optJSONArray("list")
            ?: dataObj.optJSONArray("fileList")
            ?: dataObj.optJSONArray("data")
            ?: JSONArray()
        val normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        val out = mutableListOf<CloudDriveDocItem>()
        for (i in 0 until arr.length()) {
            val it = arr.optJSONObject(i) ?: continue
            val fid = it.optString("fid", it.optString("id", it.optString("cid", it.optString("fileId", "")))).trim()
            val name = it.optString("file_name", it.optString("name", it.optString("n", it.optString("fileName", "")))).trim()
            if (name.isEmpty()) continue
            val isDir = it.optBoolean("dir", false) ||
                it.optInt("dir", 0) == 1 ||
                it.optString("category", "") == "folder" ||
                (it.has("cid") && !it.has("fid") && it.optLong("s", -1L) <= 0L)
            val ext = if (isDir) "" else name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val size = if (isDir) 0L else it.optLong("size", it.optLong("s", 0L)).coerceAtLeast(0L)
            val mod = it.optLong("updated_at", it.optLong("lastOpTime", it.optLong("te", 0L)))
            out.add(
                CloudDriveDocItem(
                    id = "${sourceId}_${providerTag}_${fid.ifEmpty { name.hashCode().toString() }}",
                    sourceId = sourceId,
                    name = name,
                    remotePath = if (normDir == "/") "/$name" else "$normDir/$name",
                    isDirectory = isDir,
                    sizeBytes = size,
                    modifiedMs = if (mod in 1L..9_999_999_999L) mod * 1000L else mod,
                    mimeType = CloudDriveOpenApiParser.guessDocMimeType(ext, isDir),
                    extension = ext,
                    providerFileId = fid
                )
            )
        }
        out.sortedWith(compareByDescending<CloudDriveDocItem> { it.isDirectory }.thenBy { it.name.lowercase(Locale.ROOT) })
    }

    fun parseOneDriveFileListJson(
        json: String,
        sourceId: String,
        currentDir: String
    ): Result<List<CloudDriveDocItem>> = runCatching {
        val obj = JSONObject(json.ifBlank { "{}" })
        obj.optJSONObject("error")?.let { errObj ->
            error("OneDrive 接口错误：${errObj.optString("message", errObj.optString("code", "未知错误"))}")
        }
        val arr = obj.optJSONArray("value") ?: JSONArray()
        val normDir = DocScannerAlgorithms.normalizeRemoteDir(currentDir)
        val out = mutableListOf<CloudDriveDocItem>()
        for (i in 0 until arr.length()) {
            val item = arr.optJSONObject(i) ?: continue
            val itemId = item.optString("id", "").trim()
            val name = item.optString("name", "").trim()
            if (name.isEmpty()) continue
            val isDir = item.has("folder")
            val childPath = if (normDir == "/") "/$name" else "$normDir/$name"
            val ext = if (isDir) "" else name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val size = if (isDir) 0L else item.optLong("size", 0L).coerceAtLeast(0L)
            val modStr = item.optString("lastModifiedDateTime", "")
            val modMs = runCatching { if (modStr.isNotEmpty()) Instant.parse(modStr).toEpochMilli() else 0L }.getOrDefault(0L)
            val mime = item.optJSONObject("file")?.optString("mimeType", "").orEmpty()
                .ifBlank { CloudDriveOpenApiParser.guessDocMimeType(ext, isDir) }
            out.add(
                CloudDriveDocItem(
                    id = "${sourceId}_od_${itemId.ifEmpty { childPath.hashCode().toString() }}",
                    sourceId = sourceId,
                    name = name,
                    remotePath = childPath,
                    isDirectory = isDir,
                    sizeBytes = size,
                    modifiedMs = modMs,
                    mimeType = mime,
                    extension = ext,
                    providerFileId = itemId
                )
            )
        }
        out.sortedWith(
            compareByDescending<CloudDriveDocItem> { it.isDirectory }
                .thenBy { it.name.lowercase(Locale.ROOT) }
        )
    }

    /**
     * Plans bidirectional synchronization between local vault files and remote `/PinShot-DocVault/`
     * directory items with conflict-safe copy preservation.
     */
    fun planBidirectionalVaultSync(
        localFiles: List<LocalVaultSyncFile>,
        remoteItems: List<CloudDriveDocItem>,
        lastSyncSizesByName: Map<String, Long> = emptyMap(),
        timeToleranceMs: Long = 3_000L
    ): List<VaultSyncPlanItem> {
        val localByName = localFiles.associateBy { it.fileName }
        val remoteByName = remoteItems.filter { !it.isDirectory }.associateBy { it.name }
        val allNames = (localByName.keys + remoteByName.keys).sorted()
        val plan = mutableListOf<VaultSyncPlanItem>()

        for (name in allNames) {
            val loc = localByName[name]
            val rem = remoteByName[name]
            when {
                loc != null && rem == null -> {
                    plan.add(VaultSyncPlanItem(name, VaultSyncActionKind.UPLOAD_TO_CLOUD, localFile = loc))
                }
                loc == null && rem != null -> {
                    plan.add(VaultSyncPlanItem(name, VaultSyncActionKind.DOWNLOAD_TO_LOCAL, remoteItem = rem))
                }
                loc != null && rem != null -> {
                    val sameSize = loc.sizeBytes == rem.sizeBytes
                    val timeDiff = loc.modifiedMs - rem.modifiedMs
                    if (sameSize && (rem.modifiedMs <= 0L || abs(timeDiff) <= max(timeToleranceMs, 60_000L))) {
                        plan.add(VaultSyncPlanItem(name, VaultSyncActionKind.SKIP_UP_TO_DATE, loc, rem))
                    } else {
                        val lastSyncedSize = lastSyncSizesByName[name]
                        if (lastSyncedSize != null && loc.sizeBytes != lastSyncedSize && rem.sizeBytes != lastSyncedSize && !sameSize) {
                            // Both modified independently since last sync -> upload local as conflict copy AND download latest remote
                            val dot = name.lastIndexOf('.')
                            val conflictName = if (dot > 0) {
                                "${name.substring(0, dot)}_本地副本.${name.substring(dot + 1)}"
                            } else {
                                "${name}_本地副本"
                            }
                            plan.add(VaultSyncPlanItem(name, VaultSyncActionKind.UPLOAD_CONFLICT_COPY, loc, rem, conflictName))
                            plan.add(VaultSyncPlanItem(name, VaultSyncActionKind.DOWNLOAD_TO_LOCAL, loc, rem))
                        } else if (rem.modifiedMs > 0L && timeDiff < -timeToleranceMs) {
                            plan.add(VaultSyncPlanItem(name, VaultSyncActionKind.DOWNLOAD_TO_LOCAL, loc, rem))
                        } else {
                            plan.add(VaultSyncPlanItem(name, VaultSyncActionKind.UPLOAD_TO_CLOUD, loc, rem))
                        }
                    }
                }
            }
        }
        return plan
    }
}

// ============================================================================
// 6. Four Vertical Pro Tools Pure-JVM Engine
//    (Invoice Tax Auditor, Contract Anti-Tamper Diff, AI Object Counter, vCard 3.0)
// ============================================================================
object VerticalProToolsEngine {

    // ------------------------------------------------------------------------
    // 6A. Batch Electronic Invoice Parser & Tax-Math / Duplicate Auditor
    // ------------------------------------------------------------------------
    private fun parseMoneyValue(raw: String): Double? {
        val clean = raw.trim()
            .removePrefix("¥").removePrefix("￥").removePrefix("CNY").removePrefix("RMB")
            .replace(",", "").replace("，", "").replace(" ", "")
            .trim()
        return clean.toDoubleOrNull()
    }

    fun parseElectronicInvoice(text: String, sourceName: String = "电子发票"): ElectronicInvoiceRecord {
        val norm = text.replace("\r\n", "\n")
        val invoiceCode = Regex("""发票代码[：:\s]*(\d{10,12})""").find(norm)?.groupValues?.get(1).orEmpty()
        val invoiceNumber = Regex("""发票号码[：:\s]*(\d{8,20})""").find(norm)?.groupValues?.get(1)
            ?: Regex("""(?<!\d)(2\d{19})(?!\d)""").find(norm)?.groupValues?.get(1) // 20-digit 全电发票号码
            ?: ""
        val issueDate = Regex("""(?:开票日期|日期)[：:\s]*(\d{4}\s*[年\-/.]\s*\d{1,2}\s*[月\-/.]\s*\d{1,2}\s*日?)""")
            .find(norm)?.groupValues?.get(1)?.replace(" ", "").orEmpty()
        val checkCode = Regex("""校验码[：:\s]*([0-9 ]{6,25})""").find(norm)?.groupValues?.get(1)?.replace(" ", "").orEmpty()

        val taxIds = Regex("""(?:纳税人识别号|统一社会信用代码/纳税人识别号|税号)[：:\s]*([0-9A-HJ-NPQRTUWXY]{15,20})""")
            .findAll(norm).map { it.groupValues[1] }.distinct().toList()
        val companyMatches = Regex("""(?:名\s*称|购买方名称|销售方名称)[：:\s]*([\u4e00-\u9fa5A-Za-z0-9（）()]{2,40}?(?:有限责任公司|股份有限公司|有限公司|集团|中心|医院|大学|研究院|事务所|酒店|商行))""")
            .findAll(norm).map { it.groupValues[1].trim() }.distinct().toList()
        val fallbackCompanies = if (companyMatches.size >= 2) companyMatches else {
            (companyMatches + Regex("""([\u4e00-\u9fa5A-Za-z0-9（）()]{2,34}?(?:有限责任公司|股份有限公司|有限公司))""")
                .findAll(norm).map { it.groupValues[1].trim() }).distinct().toList()
        }

        val buyerName = Regex("""购\s*买\s*方[\s\S]{0,60}?名\s*称[：:\s]*([^\n\r]{3,40})""").find(norm)?.groupValues?.get(1)?.trim()
            ?: fallbackCompanies.getOrNull(0).orEmpty()
        val sellerName = Regex("""销\s*售\s*方[\s\S]{0,60}?名\s*称[：:\s]*([^\n\r]{3,40})""").find(norm)?.groupValues?.get(1)?.trim()
            ?: fallbackCompanies.getOrNull(1)
            ?: fallbackCompanies.lastOrNull().takeIf { it != buyerName }.orEmpty()

        val itemSummary = Regex("""\*([\u4e00-\u9fa5A-Za-z0-9]+)\*([^\n\r¥￥\d]{1,28})""").find(norm)
            ?.let { "*${it.groupValues[1]}*${it.groupValues[2].trim()}" }
            ?: Regex("""(?:货物或应税劳务、服务名称|项目名称)[：:\s\n]*([^\n\r]{2,32})""").find(norm)?.groupValues?.get(1)?.trim()
            ?: "办公/经营费用"

        val totalWithTax = Regex("""(?:价税合计|（小写）|\(小写\)|小写)[：:\s（(小写）)]*[¥￥]?\s*(\d[\d,]*\.\d{1,2}|\d+)""")
            .findAll(norm).mapNotNull { parseMoneyValue(it.groupValues[1]) }.maxOrNull()

        val explicitExcl = Regex("""(?:合\s*计[^\n\r]{0,24}?|不含税金额|金\s*额)[：:\s]*[¥￥]?\s*(\d[\d,]*\.\d{1,2})""")
            .findAll(norm).mapNotNull { parseMoneyValue(it.groupValues[1]) }.toList()
        val explicitTax = Regex("""(?:合计税额|税\s*额)[：:\s]*[¥￥]?\s*(\d[\d,]*\.\d{1,2})""")
            .findAll(norm).mapNotNull { parseMoneyValue(it.groupValues[1]) }.toList()
        val taxFree = norm.contains("免税") || Regex("""税\s*额[：:\s]*\*+""").containsMatchIn(norm)

        // Collect all currency numbers in invoice to match (amount + tax ~ total) when OCR splits "合 计 ¥100.00 ¥13.00"
        val allCurrency = Regex("""[¥￥]\s*(\d[\d,]*\.\d{1,2})""")
            .findAll(norm).mapNotNull { parseMoneyValue(it.groupValues[1]) }.toList()

        val resolvedTotal = totalWithTax ?: allCurrency.maxOrNull() ?: 0.0
        var resolvedExcl = explicitExcl.firstOrNull { it <= resolvedTotal + 0.01 } ?: 0.0
        var resolvedTax = when {
            explicitTax.isNotEmpty() -> explicitTax.last()
            taxFree -> 0.0
            else -> 0.0
        }

        // Try pairing from currency tokens on the "合计" line if explicit regex missed one
        if (allCurrency.size >= 2 && (resolvedExcl <= 0.0 || abs((resolvedExcl + resolvedTax) - resolvedTotal) > 0.02)) {
            pairSearch@ for (i in allCurrency.indices) {
                for (j in i + 1 until allCurrency.size) {
                    val a = allCurrency[i]
                    val b = allCurrency[j]
                    if (abs((a + b) - resolvedTotal) <= 0.02 && a >= b) {
                        resolvedExcl = a
                        resolvedTax = b
                        break@pairSearch
                    }
                }
            }
        }
        if (taxFree && resolvedExcl == 0.0 && resolvedTotal > 0.0) {
            resolvedExcl = resolvedTotal
            resolvedTax = 0.0
        }

        val diff = abs((resolvedExcl + resolvedTax) - resolvedTotal)
        val mathOk = resolvedTotal > 0.0 && resolvedExcl > 0.0 && diff <= 0.02
        val note = when {
            resolvedTotal <= 0.0 -> "未能识别价税合计金额，请人工复核"
            !mathOk -> String.format(
                Locale.ROOT,
                "税额勾稽异常：金额(%.2f) + 税额(%.2f) = %.2f ≠ 价税合计(%.2f)",
                resolvedExcl, resolvedTax, resolvedExcl + resolvedTax, resolvedTotal
            )
            else -> "金额 + 税额 == 价税合计 校验通过"
        }

        return ElectronicInvoiceRecord(
            id = "inv_${sourceName.hashCode()}_${invoiceNumber.ifEmpty { System.nanoTime().toString() }}",
            sourceName = sourceName,
            invoiceCode = invoiceCode,
            invoiceNumber = invoiceNumber,
            issueDate = issueDate,
            buyerName = buyerName,
            buyerTaxId = taxIds.getOrNull(0).orEmpty(),
            sellerName = sellerName,
            sellerTaxId = taxIds.getOrNull(1).orEmpty(),
            itemSummary = itemSummary,
            amountExclTax = round2(resolvedExcl),
            taxAmount = round2(resolvedTax),
            totalWithTax = round2(resolvedTotal),
            checkCode = checkCode,
            taxMathValid = mathOk,
            isDuplicate = false,
            auditNote = note
        )
    }

    private fun round2(v: Double): Double = (v * 100.0).roundToInt() / 100.0

    fun auditInvoiceBatch(invoices: List<ElectronicInvoiceRecord>): InvoiceAuditSummary {
        val numberCounts = HashMap<String, Int>()
        for (inv in invoices) {
            val key = inv.invoiceNumber.trim()
            if (key.isNotEmpty()) {
                numberCounts[key] = (numberCounts[key] ?: 0) + 1
            }
        }

        val seenOnce = HashSet<String>()
        val audited = invoices.map { inv ->
            val key = inv.invoiceNumber.trim()
            val dupTotal = if (key.isNotEmpty()) (numberCounts[key] ?: 0) else 0
            val hasDupGroup = dupTotal >= 2
            val isRepeatCopy = hasDupGroup && !seenOnce.add(key)
            val note = buildString {
                if (isRepeatCopy) {
                    append("【重复发票号预警：号码 $key 出现 ${dupTotal} 次（重复项不计入有效报销合计）】")
                } else if (hasDupGroup) {
                    append("【批次存在同号副本（共 ${dupTotal} 张），已自动去重仅保留本首张】")
                }
                if (isNotEmpty()) append(" ")
                append(inv.auditNote)
            }
            inv.copy(isDuplicate = isRepeatCopy, auditNote = note)
        }

        // Deduplicated valid summary totals (first occurrence of each invoice number)
        val countedSeen = HashSet<String>()
        var sumExcl = 0.0
        var sumTax = 0.0
        var sumTotal = 0.0
        var validCnt = 0
        for (inv in audited) {
            val key = inv.invoiceNumber.trim()
            val firstInstance = key.isEmpty() || countedSeen.add(key)
            if (firstInstance) {
                sumExcl += inv.amountExclTax
                sumTax += inv.taxAmount
                sumTotal += inv.totalWithTax
                if (inv.taxMathValid && !inv.isDuplicate) validCnt++
            }
        }

        return InvoiceAuditSummary(
            records = audited,
            validCount = validCnt,
            duplicateCount = audited.count { it.isDuplicate },
            mathMismatchCount = audited.count { !it.taxMathValid },
            totalAmountExclTax = round2(sumExcl),
            totalTaxAmount = round2(sumTax),
            totalAmountWithTax = round2(sumTotal)
        )
    }

    // ------------------------------------------------------------------------
    // 6B. Contract Anti-Tamper Character & Clause Diff Engine + HTML Report
    // ------------------------------------------------------------------------
    private val HIGH_RISK_CONTRACT_RE = Regex(
        """(?:\d+(?:,\d{3})*(?:\.\d+)?\s*(?:元|万元|亿元|%|％|日|天|个月|年)|[¥￥$]\s*\d|不|无|非|免除|违约|赔偿|定金|订金|解除|担保|保密|管辖)"""
    )

    fun computeContractAntiTamperDiff(
        originalText: String,
        revisedText: String,
        originalTitle: String = "原版合同",
        revisedTitle: String = "签署版合同"
    ): ContractDiffReport {
        val origClauses = splitContractClauses(originalText)
        val revClauses = splitContractClauses(revisedText)

        // Clause-level LCS alignment
        val m = origClauses.size
        val n = revClauses.size
        val dp = Array(m + 1) { IntArray(n + 1) }
        for (i in m - 1 downTo 0) {
            for (j in n - 1 downTo 0) {
                dp[i][j] = if (normalizeClauseForMatch(origClauses[i]) == normalizeClauseForMatch(revClauses[j])) {
                    dp[i + 1][j + 1] + 1
                } else {
                    max(dp[i + 1][j], dp[i][j + 1])
                }
            }
        }

        val rawOps = mutableListOf< Pair<String?, String?> >()
        var i = 0; var j = 0
        while (i < m && j < n) {
            if (normalizeClauseForMatch(origClauses[i]) == normalizeClauseForMatch(revClauses[j])) {
                rawOps.add(origClauses[i] to revClauses[j])
                i++; j++
            } else if (dp[i + 1][j] >= dp[i][j + 1]) {
                rawOps.add(origClauses[i] to null)
                i++
            } else {
                rawOps.add(null to revClauses[j])
                j++
            }
        }
        while (i < m) { rawOps.add(origClauses[i++] to null) }
        while (j < n) { rawOps.add(null to revClauses[j++]) }

        // Pair adjacent REMOVED + ADDED clauses as MODIFIED (amber) for character-level anti-tamper inspection
        val rows = mutableListOf<ContractDiffClauseRow>()
        val alerts = mutableListOf<String>()
        var addedChars = 0
        var removedChars = 0
        var unchangedChars = 0
        var modifiedClauses = 0
        var k = 0
        var clauseNum = 1

        while (k < rawOps.size) {
            val cur = rawOps[k]
            if (cur.first != null && cur.second == null && k + 1 < rawOps.size && rawOps[k + 1].first == null && rawOps[k + 1].second != null) {
                val left = cur.first!!
                val right = rawOps[k + 1].second!!
                val (leftSegs, rightSegs) = diffCharacters(left, right)
                val (remCnt, addCnt, sameCnt) = countSegmentStats(leftSegs, rightSegs)
                removedChars += remCnt
                addedChars += addCnt
                unchangedChars += sameCnt
                modifiedClauses++
                val changedText = (leftSegs.filter { it.kind != ContractDiffKind.UNCHANGED }.joinToString("") { it.text } +
                    " -> " + rightSegs.filter { it.kind != ContractDiffKind.UNCHANGED }.joinToString("") { it.text })
                val highRisk = HIGH_RISK_CONTRACT_RE.containsMatchIn(changedText) ||
                    (changedText.any { it.isDigit() } && (HIGH_RISK_CONTRACT_RE.containsMatchIn(left) || HIGH_RISK_CONTRACT_RE.containsMatchIn(right)))
                val reason = if (highRisk) "第 $clauseNum 段存在关键金额/期限/权责字词变更：$changedText" else ""
                if (highRisk && alerts.size < 20) alerts.add(reason)
                rows.add(
                    ContractDiffClauseRow(
                        clauseIndex = clauseNum++,
                        kind = ContractDiffKind.MODIFIED,
                        originalText = left,
                        revisedText = right,
                        originalSegments = leftSegs,
                        revisedSegments = rightSegs,
                        isHighRisk = highRisk,
                        riskReason = reason
                    )
                )
                k += 2
                continue
            }

            if (cur.first != null && cur.second != null) {
                val left = cur.first!!
                val right = cur.second!!
                if (left == right) {
                    unchangedChars += left.length
                    rows.add(
                        ContractDiffClauseRow(
                            clauseIndex = clauseNum++,
                            kind = ContractDiffKind.UNCHANGED,
                            originalText = left,
                            revisedText = right,
                            originalSegments = listOf(ContractDiffSegment(left, ContractDiffKind.UNCHANGED)),
                            revisedSegments = listOf(ContractDiffSegment(right, ContractDiffKind.UNCHANGED)),
                            isHighRisk = false
                        )
                    )
                } else {
                    val (lSeg, rSeg) = diffCharacters(left, right)
                    val (remC, addC, sameC) = countSegmentStats(lSeg, rSeg)
                    removedChars += remC; addedChars += addC; unchangedChars += sameC
                    modifiedClauses++
                    rows.add(
                        ContractDiffClauseRow(
                            clauseIndex = clauseNum++,
                            kind = ContractDiffKind.MODIFIED,
                            originalText = left,
                            revisedText = right,
                            originalSegments = lSeg,
                            revisedSegments = rSeg,
                            isHighRisk = false
                        )
                    )
                }
            } else if (cur.first != null) {
                val left = cur.first!!
                removedChars += left.length
                val highRisk = HIGH_RISK_CONTRACT_RE.containsMatchIn(left)
                val reason = if (highRisk) "第 $clauseNum 段关键条款被整段删除：${left.take(36)}" else ""
                if (highRisk && alerts.size < 20) alerts.add(reason)
                rows.add(
                    ContractDiffClauseRow(
                        clauseIndex = clauseNum++,
                        kind = ContractDiffKind.REMOVED,
                        originalText = left,
                        revisedText = "",
                        originalSegments = listOf(ContractDiffSegment(left, ContractDiffKind.REMOVED)),
                        revisedSegments = emptyList(),
                        isHighRisk = highRisk,
                        riskReason = reason
                    )
                )
            } else if (cur.second != null) {
                val right = cur.second!!
                addedChars += right.length
                val highRisk = HIGH_RISK_CONTRACT_RE.containsMatchIn(right)
                val reason = if (highRisk) "第 $clauseNum 段新增关键权责条款：${right.take(36)}" else ""
                if (highRisk && alerts.size < 20) alerts.add(reason)
                rows.add(
                    ContractDiffClauseRow(
                        clauseIndex = clauseNum++,
                        kind = ContractDiffKind.ADDED,
                        originalText = "",
                        revisedText = right,
                        originalSegments = emptyList(),
                        revisedSegments = listOf(ContractDiffSegment(right, ContractDiffKind.ADDED)),
                        isHighRisk = highRisk,
                        riskReason = reason
                    )
                )
            }
            k++
        }

        val totalDenom = (unchangedChars * 2 + addedChars + removedChars).coerceAtLeast(1)
        val simPct = if (originalText.trim() == revisedText.trim()) 100 else ((unchangedChars * 200.0) / totalDenom).roundToInt().coerceIn(0, 100)

        return ContractDiffReport(
            originalTitle = originalTitle.ifBlank { "原版合同" },
            revisedTitle = revisedTitle.ifBlank { "比对版合同" },
            similarityPct = simPct,
            addedCharCount = addedChars,
            removedCharCount = removedChars,
            modifiedClauseCount = modifiedClauses,
            highRiskAlerts = alerts,
            rows = rows
        )
    }

    private fun splitContractClauses(text: String): List<String> =
        text.replace("\r\n", "\n").replace('\r', '\n')
            .split('\n')
            .map { it.trim().replace(Regex("""[ \t]+"""), " ") }
            .filter { it.isNotEmpty() }

    private fun normalizeClauseForMatch(s: String): String =
        s.replace(Regex("""\s+"""), "")

    private fun diffCharacters(a: String, b: String): Pair<List<ContractDiffSegment>, List<ContractDiffSegment>> {
        if (a.length * b.length > 360_000) {
            // Token fallback for extremely long single-line paragraphs
            return listOf(ContractDiffSegment(a, ContractDiffKind.MODIFIED)) to
                listOf(ContractDiffSegment(b, ContractDiffKind.MODIFIED))
        }
        val m = a.length
        val n = b.length
        val dp = Array(m + 1) { IntArray(n + 1) }
        for (i in m - 1 downTo 0) {
            for (j in n - 1 downTo 0) {
                dp[i][j] = if (a[i] == b[j]) dp[i + 1][j + 1] + 1 else max(dp[i + 1][j], dp[i][j + 1])
            }
        }
        val leftOut = mutableListOf<ContractDiffSegment>()
        val rightOut = mutableListOf<ContractDiffSegment>()
        fun appendSeg(list: MutableList<ContractDiffSegment>, ch: Char, kind: ContractDiffKind) {
            if (list.isNotEmpty() && list.last().kind == kind) {
                val last = list.removeAt(list.lastIndex)
                list.add(ContractDiffSegment(last.text + ch, kind))
            } else {
                list.add(ContractDiffSegment(ch.toString(), kind))
            }
        }
        var i = 0; var j = 0
        while (i < m && j < n) {
            if (a[i] == b[j]) {
                appendSeg(leftOut, a[i], ContractDiffKind.UNCHANGED)
                appendSeg(rightOut, b[j], ContractDiffKind.UNCHANGED)
                i++; j++
            } else if (dp[i + 1][j] >= dp[i][j + 1]) {
                appendSeg(leftOut, a[i++], ContractDiffKind.REMOVED)
            } else {
                appendSeg(rightOut, b[j++], ContractDiffKind.ADDED)
            }
        }
        while (i < m) appendSeg(leftOut, a[i++], ContractDiffKind.REMOVED)
        while (j < n) appendSeg(rightOut, b[j++], ContractDiffKind.ADDED)
        return leftOut to rightOut
    }

    private fun countSegmentStats(
        left: List<ContractDiffSegment>,
        right: List<ContractDiffSegment>
    ): Triple<Int, Int, Int> {
        val rem = left.filter { it.kind != ContractDiffKind.UNCHANGED }.sumOf { it.text.length }
        val add = right.filter { it.kind != ContractDiffKind.UNCHANGED }.sumOf { it.text.length }
        val same = left.filter { it.kind == ContractDiffKind.UNCHANGED }.sumOf { it.text.length }
        return Triple(rem, add, same)
    }

    fun renderContractDiffHtml(report: ContractDiffReport): String {
        fun esc(s: String) = SopGuideExporter.escapeHtml(s)
        fun renderSegs(segs: List<ContractDiffSegment>): String = buildString {
            for (seg in segs) {
                when (seg.kind) {
                    ContractDiffKind.UNCHANGED -> append(esc(seg.text))
                    ContractDiffKind.REMOVED -> append("<span class=\"del\">").append(esc(seg.text)).append("</span>")
                    ContractDiffKind.ADDED -> append("<span class=\"add\">").append(esc(seg.text)).append("</span>")
                    ContractDiffKind.MODIFIED -> append("<span class=\"mod\">").append(esc(seg.text)).append("</span>")
                }
            }
        }
        return buildString(8192) {
            appendLine("<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\"/>")
            appendLine("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1.0\"/>")
            appendLine("<title>合同防篡改逐字比对报告 - ${esc(report.originalTitle)} vs ${esc(report.revisedTitle)}</title>")
            appendLine("<style>")
            appendLine("body{margin:0;padding:24px;background:#f8fafc;color:#0f172a;font-family:-apple-system,'PingFang SC','Microsoft YaHei',sans-serif;line-height:1.6}")
            appendLine(".wrap{max-width:1180px;margin:0 auto}")
            appendLine(".hero{background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:18px 22px;margin-bottom:16px}")
            appendLine(".alert{background:#fffbeb;border:1px solid #f59e0b;color:#92400e;border-radius:10px;padding:12px 16px;margin-bottom:14px}")
            appendLine("table{width:100%;border-collapse:collapse;background:#fff;border:1px solid #cbd5e1;border-radius:10px;overflow:hidden}")
            appendLine("th,td{border:1px solid #e2e8f0;padding:10px 12px;vertical-align:top;font-size:13.5px;width:46%}")
            appendLine("th.idx,td.idx{width:8%;text-align:center;color:#64748b;font-weight:600}")
            appendLine("tr.row-del td{background:#fef2f2} tr.row-add td{background:#f0fdf4} tr.row-mod td{background:#fffbeb}")
            appendLine(".del{background:#fecaca;color:#991b1b;text-decoration:line-through;padding:1px 3px;border-radius:3px}")
            appendLine(".add{background:#bbf7d0;color:#166534;font-weight:600;padding:1px 3px;border-radius:3px}")
            appendLine(".mod{background:#fde68a;color:#92400e;font-weight:600;padding:1px 3px;border-radius:3px}")
            appendLine("</style></head><body><div class=\"wrap\">")
            appendLine("<div class=\"hero\"><h1>合同防篡改逐字比对报告</h1>")
            appendLine("<p><strong>基准文本：</strong>${esc(report.originalTitle)} &nbsp;|&nbsp; <strong>比对文本：</strong>${esc(report.revisedTitle)}</p>")
            appendLine("<p>一致性：<strong>${report.similarityPct}%</strong> · 修改段落：<strong>${report.modifiedClauseCount}</strong> 处 · 删除字数：<strong style=\"color:#dc2626\">-${report.removedCharCount}</strong> · 新增字数：<strong style=\"color:#16a34a\">+${report.addedCharCount}</strong></p></div>")
            if (report.highRiskAlerts.isNotEmpty()) {
                appendLine("<div class=\"alert\"><strong>高风险关键条款篡改预警 (${report.highRiskAlerts.size} 项)：</strong><ul>")
                report.highRiskAlerts.forEach { appendLine("<li>${esc(it)}</li>") }
                appendLine("</ul></div>")
            }
            appendLine("<table><thead><tr><th class=\"idx\">段落</th><th>${esc(report.originalTitle)}（删除标红）</th><th>${esc(report.revisedTitle)}（新增标绿 / 变更标黄）</th></tr></thead><tbody>")
            for (row in report.rows) {
                val cls = when (row.kind) {
                    ContractDiffKind.REMOVED -> "row-del"
                    ContractDiffKind.ADDED -> "row-add"
                    ContractDiffKind.MODIFIED -> "row-mod"
                    ContractDiffKind.UNCHANGED -> ""
                }
                appendLine("<tr class=\"$cls\"><td class=\"idx\">#${row.clauseIndex}</td><td>${renderSegs(row.originalSegments)}</td><td>${renderSegs(row.revisedSegments)}</td></tr>")
            }
            appendLine("</tbody></table></div></body></html>")
        }
    }

    // ------------------------------------------------------------------------
    // 6C. AI Photo Object Counter (Circular Pipe / Log / Pill / Part Blob + NMS)
    // ------------------------------------------------------------------------
    fun detectObjectsForCountingRgba(
        rgba: ByteArray,
        width: Int,
        height: Int,
        preset: ObjectCountPreset = ObjectCountPreset.STEEL_PIPE,
        sensitivity: Float = 0.55f
    ): List<DetectedObjectMarker> {
        if (width < 12 || height < 12 || rgba.size < width * height * 4) return emptyList()

        // Downscale to crisp analysis resolution (maxSide <= 240)
        val maxSide = 220
        val scale = if (max(width, height) > maxSide) maxSide.toFloat() / max(width, height) else 1f
        val sw = max(12, (width * scale).roundToInt())
        val sh = max(12, (height * scale).roundToInt())
        val total = sw * sh

        val luma = FloatArray(total)
        val rCh = FloatArray(total)
        val gCh = FloatArray(total)
        val bCh = FloatArray(total)
        for (y in 0 until sh) {
            val sy = ((y.toFloat() / max(1, sh - 1)) * (height - 1)).roundToInt().coerceIn(0, height - 1)
            for (x in 0 until sw) {
                val sx = ((x.toFloat() / max(1, sw - 1)) * (width - 1)).roundToInt().coerceIn(0, width - 1)
                val o = (sy * width + sx) * 4
                val r = (rgba[o].toInt() and 0xFF).toFloat()
                val g = (rgba[o + 1].toInt() and 0xFF).toFloat()
                val b = (rgba[o + 2].toInt() and 0xFF).toFloat()
                val idx = y * sw + x
                rCh[idx] = r; gCh[idx] = g; bCh[idx] = b
                luma[idx] = 0.299f * r + 0.587f * g + 0.114f * b
            }
        }

        // Estimate dominant background color from outer border ring
        var bgR = 0f; var bgG = 0f; var bgB = 0f; var bgCnt = 0
        for (x in 0 until sw) {
            bgR += rCh[x] + rCh[(sh - 1) * sw + x]
            bgG += gCh[x] + gCh[(sh - 1) * sw + x]
            bgB += bCh[x] + bCh[(sh - 1) * sw + x]
            bgCnt += 2
        }
        for (y in 1 until sh - 1) {
            bgR += rCh[y * sw] + rCh[y * sw + sw - 1]
            bgG += gCh[y * sw] + gCh[y * sw + sw - 1]
            bgB += bCh[y * sw] + bCh[y * sw + sw - 1]
            bgCnt += 2
        }
        bgR /= max(1, bgCnt); bgG /= max(1, bgCnt); bgB /= max(1, bgCnt)

        // Foreground saliency map (distance from background + preset hue/ring contrast)
        val fgScore = FloatArray(total)
        var maxFg = 1f
        for (i in 0 until total) {
            val dr = rCh[i] - bgR
            val dg = gCh[i] - bgG
            val db = bCh[i] - bgB
            var s = sqrt(dr * dr + dg * dg + db * db)
            if (preset == ObjectCountPreset.TIMBER_LOG) {
                // Boost warm wood cross-section tones (R > G > B)
                if (rCh[i] > gCh[i] && gCh[i] >= bCh[i] - 8f) s *= 1.18f
            }
            fgScore[i] = s
            if (s > maxFg) maxFg = s
        }
        if (maxFg < 18f) return emptyList()

        val sens = sensitivity.coerceIn(0.15f, 0.95f)
        val thresh = maxFg * (0.58f - sens * 0.36f).coerceIn(0.16f, 0.55f)
        val mask = BooleanArray(total) { fgScore[it] >= thresh }

        // Chamfer distance transform inside foreground mask to separate touching circular objects!
        val dist = FloatArray(total)
        val inf = (sw + sh).toFloat()
        for (i in 0 until total) dist[i] = if (mask[i]) inf else 0f
        for (y in 0 until sh) {
            for (x in 0 until sw) {
                val idx = y * sw + x
                if (!mask[idx]) continue
                var best = dist[idx]
                if (x > 0) best = min(best, dist[idx - 1] + 1f)
                else best = min(best, 1f)
                if (y > 0) best = min(best, dist[idx - sw] + 1f)
                else best = min(best, 1f)
                if (x > 0 && y > 0) best = min(best, dist[idx - sw - 1] + 1.414f)
                if (x + 1 < sw && y > 0) best = min(best, dist[idx - sw + 1] + 1.414f)
                dist[idx] = best
            }
        }
        for (y in sh - 1 downTo 0) {
            for (x in sw - 1 downTo 0) {
                val idx = y * sw + x
                if (!mask[idx]) continue
                var best = dist[idx]
                if (x + 1 < sw) best = min(best, dist[idx + 1] + 1f)
                else best = min(best, 1f)
                if (y + 1 < sh) best = min(best, dist[idx + sw] + 1f)
                else best = min(best, 1f)
                if (x + 1 < sw && y + 1 < sh) best = min(best, dist[idx + sw + 1] + 1.414f)
                if (x > 0 && y + 1 < sh) best = min(best, dist[idx + sw - 1] + 1.414f)
                dist[idx] = best
            }
        }

        // Smooth distance field with 3x3 mean so slightly irregular blobs yield a single peak
        val smoothDist = FloatArray(total)
        for (y in 1 until sh - 1) {
            for (x in 1 until sw - 1) {
                var sum = 0f
                for (dy in -1..1) {
                    for (dx in -1..1) sum += dist[(y + dy) * sw + x + dx]
                }
                smoothDist[y * sw + x] = sum / 9f
            }
        }

        // Also detect hollow steel pipe centers (dark hole surrounded by bright circular ring!)
        data class RawPeak(val x: Float, val y: Float, val radius: Float, val score: Float)
        val candidates = mutableListOf<RawPeak>()
        val minRadiusPx = max(2.0f, min(sw, sh) * 0.014f)
        val maxRadiusPx = max(minRadiusPx + 2f, min(sw, sh) * 0.28f)

        for (y in 2 until sh - 2) {
            for (x in 2 until sw - 2) {
                val idx = y * sw + x
                val d = smoothDist[idx]
                if (d < minRadiusPx || d > maxRadiusPx) continue
                var isLocalMax = true
                loop@ for (dy in -2..2) {
                    for (dx in -2..2) {
                        if (dx == 0 && dy == 0) continue
                        val nb = smoothDist[(y + dy) * sw + x + dx]
                        if (nb > d || (nb == d && (dy < 0 || (dy == 0 && dx < 0)))) {
                            isLocalMax = false
                            break@loop
                        }
                    }
                }
                if (isLocalMax) {
                    val conf = (fgScore[idx] / maxFg).coerceIn(0.45f, 0.99f)
                    candidates.add(RawPeak(x.toFloat(), y.toFloat(), d, d * (0.6f + 0.4f * conf)))
                }
            }
        }

        if (preset == ObjectCountPreset.STEEL_PIPE) {
            // Radial ring symmetry scan for hollow pipes whose dark centers match dark background
            val rMin = max(3, (min(sw, sh) * 0.025f).roundToInt())
            val rMax = max(rMin + 2, (min(sw, sh) * 0.14f).roundToInt())
            for (r in rMin..rMax step 2) {
                for (y in r until sh - r step 2) {
                    for (x in r until sw - r step 2) {
                        val centerL = luma[y * sw + x]
                        if (centerL > 135f) continue
                        var ringHits = 0
                        var ringSum = 0f
                        for (k in 0 until 8) {
                            val ang = k * (PI / 4.0)
                            val rx = (x + cos(ang) * r).roundToInt().coerceIn(0, sw - 1)
                            val ry = (y + sin(ang) * r).roundToInt().coerceIn(0, sh - 1)
                            val rl = luma[ry * sw + rx]
                            ringSum += rl
                            if (rl - centerL >= 28f) ringHits++
                        }
                        if (ringHits >= 7) {
                            val contrast = (ringSum / 8f - centerL) / 255f
                            candidates.add(RawPeak(x.toFloat(), y.toFloat(), r.toFloat(), r * (0.7f + contrast)))
                        }
                    }
                }
            }
        }

        // Radius-aware Non-Maximum Suppression (NMS)
        val sortedByScore = candidates.sortedByDescending { it.score }
        val kept = mutableListOf<RawPeak>()
        for (cand in sortedByScore) {
            val overlaps = kept.any { k ->
                val distCenters = hypot((cand.x - k.x).toDouble(), (cand.y - k.y).toDouble()).toFloat()
                distCenters < max(cand.radius, k.radius) * 1.25f
            }
            if (!overlaps) {
                kept.add(cand)
                if (kept.size >= 600) break
            }
        }

        // Order top-to-bottom row bands, then left-to-right
        val avgR = (kept.map { it.radius }.average().toFloat()).coerceAtLeast(4f)
        val ordered = kept.sortedWith(
            compareBy<RawPeak> { (it.y / (avgR * 1.4f)).roundToInt() }.thenBy { it.x }
        )
        val denomW = max(1f, (sw - 1).toFloat())
        val denomH = max(1f, (sh - 1).toFloat())
        val denomMin = min(denomW, denomH)

        return ordered.mapIndexed { idx, p ->
            DetectedObjectMarker(
                index = idx + 1,
                xNorm = (p.x / denomW).coerceIn(0.005f, 0.995f),
                yNorm = (p.y / denomH).coerceIn(0.005f, 0.995f),
                radiusNorm = (p.radius / denomMin).coerceIn(0.012f, 0.25f),
                confidence = 0.92f,
                manual = false
            )
        }
    }

    /**
     * Toggles removal if tap lands inside an existing marker, otherwise adds a new manual marker
     * and re-numbers all markers sequentially 1..N.
     */
    fun toggleOrAddObjectMarker(
        existing: List<DetectedObjectMarker>,
        tapXNorm: Float,
        tapYNorm: Float,
        defaultRadiusNorm: Float = 0.030f
    ): List<DetectedObjectMarker> {
        val tx = tapXNorm.coerceIn(0.005f, 0.995f)
        val ty = tapYNorm.coerceIn(0.005f, 0.995f)
        var hitIdx = -1
        var bestDist = Float.MAX_VALUE
        existing.forEachIndexed { idx, m ->
            val d = hypot((m.xNorm - tx).toDouble(), (m.yNorm - ty).toDouble()).toFloat()
            val hitThresh = max(0.028f, m.radiusNorm * 1.25f)
            if (d <= hitThresh && d < bestDist) {
                bestDist = d
                hitIdx = idx
            }
        }
        val updated = if (hitIdx >= 0) {
            existing.filterIndexed { i, _ -> i != hitIdx }
        } else {
            val estR = existing.map { it.radiusNorm }.average().toFloat()
                .takeIf { it.isFinite() && it > 0.008f } ?: defaultRadiusNorm
            existing + DetectedObjectMarker(
                index = existing.size + 1,
                xNorm = tx,
                yNorm = ty,
                radiusNorm = estR.coerceIn(0.014f, 0.15f),
                confidence = 1.0f,
                manual = true
            )
        }
        return updated.mapIndexed { idx, m -> m.copy(index = idx + 1) }
    }

    // ------------------------------------------------------------------------
    // 6D. Business Card Field Extractor & RFC 2426 vCard 3.0 (.vcf) Builder
    // ------------------------------------------------------------------------
    private val TITLE_KEYWORDS = listOf(
        "董事长", "总经理", "副总经理", "总裁", "副总裁", "创始人", "联合创始人", "合伙人",
        "总监", "架构师", "工程师", "经理", "主管", "主任", "顾问", "律师", "教授", "博士",
        "CEO", "CTO", "CFO", "COO", "VP", "Director", "Manager", "Engineer", "Founder", "Partner"
    )

    private val ORG_KEYWORDS = listOf(
        "有限责任公司", "股份有限公司", "有限公司", "集团", "科技", "网络", "信息", "实业",
        "研究院", "事务所", "工作室", "银行", "证券", "中心", "Inc.", "Ltd", "LLC", "Corp", "Co."
    )

    fun extractBusinessCardProfile(
        text: String,
        lines: List<OcrLineBox> = emptyList()
    ): BusinessCardProfile {
        val cleanLines = text.replace("\r\n", "\n").replace('\r', '\n')
            .split('\n')
            .map { it.trim() }
            .filter { it.isNotEmpty() }

        val emails = Regex("""[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}""")
            .findAll(text).map { it.value }.distinct().toList()

        val mobiles = Regex("""(?<!\d)(?:\+?86[\s\-]?)?(1[3-9]\d[\s\-]?\d{4}[\s\-]?\d{4})(?!\d)""")
            .findAll(text)
            .map { it.groupValues[1].replace(Regex("""[\s\-]"""), "") }
            .filter { it.length == 11 }
            .distinct()
            .toList()

        val workPhones = Regex("""(?<!\d)(0\d{2,3}[\s\-]\d{7,8}|400[\s\-]?\d{3}[\s\-]?\d{4})(?!\d)""")
            .findAll(text)
            .map { it.groupValues[1].trim() }
            .filter { p -> p.filter { it.isDigit() } !in mobiles }
            .distinct()
            .toList()

        val website = Regex("""(?:https?://|www\.)[A-Za-z0-9.-]+\.[A-Za-z]{2,}(?:/[^\s]*)?""", RegexOption.IGNORE_CASE)
            .find(text)?.value?.trimEnd('.', ',', ';', ')').orEmpty()

        var organization = ""
        var title = ""
        var address = ""
        var fullName = ""

        for (line in cleanLines) {
            val stripped = line.replace(Regex("""^(?:公司|单位|企业|Company|Org)[：:\s]+""", RegexOption.IGNORE_CASE), "").trim()
            if (organization.isEmpty() && ORG_KEYWORDS.any { stripped.contains(it, ignoreCase = true) }) {
                organization = stripped
                continue
            }
            if (address.isEmpty() && (
                    Regex("""^(?:地址|Addr|Address)[：:\s]*""", RegexOption.IGNORE_CASE).containsMatchIn(line) ||
                        Regex("""(?:省|市|区|县).*(?:路|街|道|巷|大厦|广场|中心|园|号|室|楼)""").containsMatchIn(line)
                    )
            ) {
                address = line.replace(Regex("""^(?:地址|Addr|Address)[：:\s]*""", RegexOption.IGNORE_CASE), "").trim()
                continue
            }
            if (title.isEmpty() && TITLE_KEYWORDS.any { line.contains(it, ignoreCase = true) }) {
                // Check if name and title share the same line, e.g. "张明 研发总监"
                val parts = line.split(Regex("""[\s|/·,，]+""")).filter { it.isNotBlank() }
                if (parts.size >= 2 && isPlausiblePersonName(parts[0]) && TITLE_KEYWORDS.none { parts[0].contains(it, ignoreCase = true) }) {
                    if (fullName.isEmpty()) fullName = parts[0]
                    title = parts.drop(1).joinToString(" ")
                } else {
                    title = line.replace(Regex("""^(?:职位|职务|头衔|Title)[：:\s]*""", RegexOption.IGNORE_CASE), "").trim()
                }
            }
        }

        // Explicit "姓名：" label check
        Regex("""(?:姓名|Name)[：:\s]*([\u4e00-\u9fa5]{2,4}|[A-Z][a-z]+(?:\s+[A-Z][a-z]+){1,2})""").find(text)?.let {
            fullName = it.groupValues[1].trim()
        }

        // Largest font OcrLineBox heuristic for person name
        if (fullName.isEmpty() && lines.isNotEmpty()) {
            val candidate = lines
                .filter { isPlausiblePersonName(it.text.trim()) }
                .maxByOrNull { it.bottom - it.top }
            if (candidate != null) fullName = candidate.text.trim()
        }

        if (fullName.isEmpty()) {
            fullName = cleanLines.firstOrNull { isPlausiblePersonName(it) }
                ?: cleanLines.firstOrNull()?.take(18).orEmpty()
        }

        return BusinessCardProfile(
            fullName = fullName.ifBlank { "未命名联系人" },
            title = title,
            organization = organization,
            mobilePhones = mobiles,
            workPhones = workPhones,
            emails = emails,
            website = website,
            address = address
        )
    }

    private fun isPlausiblePersonName(s: String): Boolean {
        val t = s.trim()
        if (t.isEmpty() || t.any { it.isDigit() || it == '@' || it == ':' || it == '：' }) return false
        if (ORG_KEYWORDS.any { t.contains(it, ignoreCase = true) }) return false
        if (TITLE_KEYWORDS.any { t.equals(it, ignoreCase = true) }) return false
        val isCnName = t.length in 2..4 && t.all { it.code in 0x4E00..0x9FFF }
        val isEnName = Regex("""^[A-Z][a-z]{1,15}(?:\s+[A-Z][a-z]{1,15}){1,2}$""").matches(t)
        return isCnName || isEnName
    }

    private fun escapeVCardValue(raw: String): String =
        raw.trim()
            .replace("\\", "\\\\")
            .replace("\r\n", "\\n")
            .replace("\n", "\\n")
            .replace(";", "\\;")
            .replace(",", "\\,")

    private fun splitFamilyAndGivenName(fullName: String): Pair<String, String> {
        val t = fullName.trim()
        if (t.isEmpty()) return "" to ""
        if (t.contains(' ')) {
            val parts = t.split(Regex("""\s+"""))
            return parts.last() to parts.dropLast(1).joinToString(" ")
        }
        val compoundSurnames = setOf("欧阳", "司马", "上官", "诸葛", "皇甫", "东方", "令狐", "慕容", "宇文", "长孙")
        return when {
            t.length >= 3 && t.take(2) in compoundSurnames -> t.take(2) to t.substring(2)
            t.length >= 2 && t.all { it.code in 0x4E00..0x9FFF } -> t.take(1) to t.substring(1)
            else -> t to ""
        }
    }

    /**
     * Builds a strict RFC 2426 vCard 3.0 (`.vcf`) payload with CRLF line endings.
     */
    fun buildVCard30(profile: BusinessCardProfile): String {
        val fn = profile.fullName.trim().ifEmpty { "联系人" }
        val (family, given) = splitFamilyAndGivenName(fn)
        val lines = mutableListOf<String>()
        lines.add("BEGIN:VCARD")
        lines.add("VERSION:3.0")
        lines.add("N:${escapeVCardValue(family)};${escapeVCardValue(given)};;;")
        lines.add("FN:${escapeVCardValue(fn)}")
        if (profile.organization.isNotBlank()) {
            lines.add("ORG:${escapeVCardValue(profile.organization)}")
        }
        if (profile.title.isNotBlank()) {
            lines.add("TITLE:${escapeVCardValue(profile.title)}")
        }
        for (mob in profile.mobilePhones) {
            if (mob.isNotBlank()) lines.add("TEL;TYPE=CELL,VOICE:${escapeVCardValue(mob)}")
        }
        for (work in profile.workPhones) {
            if (work.isNotBlank()) lines.add("TEL;TYPE=WORK,VOICE:${escapeVCardValue(work)}")
        }
        for (em in profile.emails) {
            if (em.isNotBlank()) lines.add("EMAIL;TYPE=INTERNET,WORK:${escapeVCardValue(em)}")
        }
        if (profile.website.isNotBlank()) {
            val url = if (profile.website.startsWith("http", ignoreCase = true)) profile.website else "https://${profile.website}"
            lines.add("URL:${escapeVCardValue(url)}")
        }
        if (profile.address.isNotBlank()) {
            lines.add("ADR;TYPE=WORK:;;${escapeVCardValue(profile.address)};;;;")
        }
        if (profile.note.isNotBlank()) {
            lines.add("NOTE:${escapeVCardValue(profile.note)}")
        }
        lines.add("END:VCARD")
        return lines.joinToString("\r\n", postfix = "\r\n")
    }
}
