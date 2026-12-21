package cn.fwpt.pinshot.mobile.core

import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.InetAddress
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.text.SimpleDateFormat
import java.util.Base64
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import java.util.UUID
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sqrt

// ============================================================================
// 1. Offline Smart PII Redaction Engine (GB 11643-1999, Luhn, Phone, Email, IP, API Token, Amount)
// ============================================================================
object PiiRedactionEngine {
    private val ID_WEIGHTS = intArrayOf(7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2)
    private val ID_CHECKSUM = charArrayOf('1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2')
    private val TOKEN_PREFIXES = listOf("sk-", "ghp_", "gho_", "github_pat_", "AKIA", "AIza", "xoxb-", "xoxp-")

    fun isValidCnIdCard(candidate: String): Boolean {
        if (candidate.length != 18) return false
        for (i in 0 until 17) {
            if (candidate[i] !in '0'..'9') return false
        }
        val last = candidate[17].uppercaseChar()
        if (last !in '0'..'9' && last != 'X') return false
        val year = candidate.substring(6, 10).toIntOrNull() ?: return false
        val month = candidate.substring(10, 12).toIntOrNull() ?: return false
        val day = candidate.substring(12, 14).toIntOrNull() ?: return false
        if (year !in 1900..2099 || month !in 1..12 || day !in 1..31) return false
        var sum = 0
        for (i in 0 until 17) {
            sum += (candidate[i] - '0') * ID_WEIGHTS[i]
        }
        return ID_CHECKSUM[sum % 11] == last
    }

    fun isValidLuhnCard(digits: String): Boolean {
        if (digits.length !in 16..19 || digits.any { it !in '0'..'9' }) return false
        val first = digits[0]
        if (digits.all { it == first }) return false
        if (first !in charArrayOf('2', '3', '4', '5', '6')) return false
        var sum = 0
        var dbl = false
        for (i in digits.length - 1 downTo 0) {
            var d = digits[i] - '0'
            if (dbl) {
                d *= 2
                if (d > 9) d -= 9
            }
            sum += d
            dbl = !dbl
        }
        return sum % 10 == 0
    }

    fun maskPreview(raw: String): String {
        val t = raw.trim()
        return if (t.length <= 6) "******" else "${t.take(3)}****${t.takeLast(3)}"
    }

    private data class SpanHit(val start: Int, val end: Int, val cat: PiiCategory, val conf: Float)

    fun detectPiiInOcrBlocks(blocks: List<OcrTextBlock>, imageWidth: Int, imageHeight: Int): List<PiiMatchItem> {
        if (blocks.isEmpty() || imageWidth <= 0 || imageHeight <= 0) return emptyList()
        val out = mutableListOf<PiiMatchItem>()
        for (blk in blocks) {
            val txt = blk.text
            if (txt.isEmpty() || blk.bounds.width <= 0 || blk.bounds.height <= 0) continue
            val spans = mutableListOf<SpanHit>()
            scanApiTokens(txt, spans)
            scanEmails(txt, spans)
            scanIpv4(txt, spans)
            scanIdCards(txt, spans)
            scanBankCards(txt, spans)
            scanCnPhones(txt, spans)
            scanAmounts(txt, spans)

            spans.sortWith(compareBy<SpanHit> { it.start }.thenByDescending { it.end - it.start })
            val accepted = mutableListOf<SpanHit>()
            for (s in spans) {
                if (accepted.none { s.start < it.end && s.end > it.start }) {
                    accepted.add(s)
                }
            }
            for (hit in accepted) {
                val raw = txt.substring(hit.start, hit.end)
                val rect = interpolateSpanRect(blk.bounds, txt.length, hit.start, hit.end, imageWidth, imageHeight)
                out.add(PiiMatchItem(hit.cat, maskPreview(raw), rect, hit.conf))
            }
        }
        return out
    }

    private fun interpolateSpanRect(
        bounds: RectAreaInt,
        totalChars: Int,
        start: Int,
        end: Int,
        imgW: Int,
        imgH: Int
    ): RectAreaInt {
        val len = max(1, totalChars).toFloat()
        val rx0 = (bounds.x + bounds.width * (start / len)).roundToInt() - 4
        val rx1 = (bounds.x + bounds.width * (end / len)).roundToInt() + 4
        val x = rx0.coerceIn(0, max(0, imgW - 1))
        val y = (bounds.y - 2).coerceIn(0, max(0, imgH - 1))
        val w = (rx1 - x).coerceIn(8, max(8, imgW - x))
        val h = (bounds.height + 4).coerceIn(8, max(8, imgH - y))
        return RectAreaInt(x, y, w, h)
    }

    private fun isAsciiAlnum(c: Char): Boolean = c in '0'..'9' || c in 'a'..'z' || c in 'A'..'Z'
    private fun isTokenChar(c: Char): Boolean = isAsciiAlnum(c) || c == '_' || c == '-' || c == '.'

    private fun scanApiTokens(text: String, out: MutableList<SpanHit>) {
        for (prefix in TOKEN_PREFIXES) {
            var idx = text.indexOf(prefix)
            while (idx >= 0) {
                var end = idx + prefix.length
                while (end < text.length && isTokenChar(text[end])) end++
                val minLen = if (prefix == "AKIA") 20 else 18
                if (end - idx >= minLen) {
                    out.add(SpanHit(idx, end, PiiCategory.API_TOKEN, 0.98f))
                }
                idx = text.indexOf(prefix, idx + prefix.length)
            }
        }
    }

    private fun scanEmails(text: String, out: MutableList<SpanHit>) {
        val re = Regex("""[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}""")
        re.findAll(text).forEach { m ->
            out.add(SpanHit(m.range.first, m.range.last + 1, PiiCategory.EMAIL, 0.96f))
        }
    }

    private fun scanIpv4(text: String, out: MutableList<SpanHit>) {
        val re = Regex("""(?<![A-Za-z0-9.])(\d{1,3}(?:\.\d{1,3}){3})(?![A-Za-z0-9.])""")
        re.findAll(text).forEach { m ->
            val parts = m.groupValues[1].split('.')
            if (parts.size == 4 && parts.all { it.toIntOrNull() in 0..255 }) {
                out.add(SpanHit(m.range.first, m.range.last + 1, PiiCategory.IPV4, 0.92f))
            }
        }
    }

    private fun scanIdCards(text: String, out: MutableList<SpanHit>) {
        if (text.length < 18) return
        for (i in 0..text.length - 18) {
            if (i > 0 && isAsciiAlnum(text[i - 1])) continue
            if (i + 18 < text.length && isAsciiAlnum(text[i + 18])) continue
            val sub = text.substring(i, i + 18)
            if (isValidCnIdCard(sub)) {
                out.add(SpanHit(i, i + 18, PiiCategory.ID_CARD, 0.99f))
            }
        }
    }

    private fun scanBankCards(text: String, out: MutableList<SpanHit>) {
        var i = 0
        val n = text.length
        while (i < n) {
            if (text[i] !in '0'..'9' || (i > 0 && isAsciiAlnum(text[i - 1]))) {
                i++
                continue
            }
            var j = i
            val digits = StringBuilder()
            while (j < n && digits.length <= 19) {
                val c = text[j]
                if (c in '0'..'9') {
                    digits.append(c)
                    j++
                } else if ((c == ' ' || c == '-') && j + 1 < n && text[j + 1] in '0'..'9') {
                    j++
                } else {
                    break
                }
            }
            val endOk = j == n || !isAsciiAlnum(text[j])
            if (endOk && isValidLuhnCard(digits.toString())) {
                out.add(SpanHit(i, j, PiiCategory.BANK_CARD, 0.95f))
                i = j
            } else {
                i++
            }
        }
    }

    private fun scanCnPhones(text: String, out: MutableList<SpanHit>) {
        var i = 0
        val n = text.length
        while (i < n) {
            if (text[i] != '1' || (i > 0 && isAsciiAlnum(text[i - 1]))) {
                i++
                continue
            }
            var j = i
            val digits = StringBuilder()
            while (j < n && digits.length < 11) {
                val c = text[j]
                if (c in '0'..'9') {
                    digits.append(c)
                    j++
                } else if ((c == ' ' || c == '-') && (digits.length == 3 || digits.length == 7)) {
                    j++
                } else {
                    break
                }
            }
            val endOk = j == n || !isAsciiAlnum(text[j])
            if (digits.length == 11 && endOk && digits[1] in '3'..'9') {
                out.add(SpanHit(i, j, PiiCategory.PHONE, 0.94f))
                i = j
            } else {
                i++
            }
        }
    }

    private fun scanAmounts(text: String, out: MutableList<SpanHit>) {
        val re = Regex("""[¥￥$]\s*\d[\d,]*(?:\.\d{1,2})?""")
        re.findAll(text).forEach { m ->
            out.add(SpanHit(m.range.first, m.range.last + 1, PiiCategory.AMOUNT, 0.88f))
        }
    }
}

// ============================================================================
// 2. Offline QR Payload Parser (Safe URL validation + Wi-Fi escape decoding)
// ============================================================================
object QrPayloadParser {
    data class WifiQrInfo(
        val ssid: String,
        val password: String,
        val securityType: String = "WPA",
        val hidden: Boolean = false
    )

    fun isSafeHttpUrl(raw: String): Boolean {
        val t = raw.trim()
        if (t.isEmpty() || t.length > 2048) return false
        if (t.any { it.isWhitespace() || it.isISOControl() || it == '\\' }) return false
        val low = t.lowercase(Locale.ROOT)
        val rest = when {
            low.startsWith("https://") -> low.removePrefix("https://")
            low.startsWith("http://") -> low.removePrefix("http://")
            else -> return false
        }
        val authority = rest.substringBefore('/').substringBefore('?').substringBefore('#')
        if (authority.isEmpty() || authority.contains('@')) return false
        if (authority.startsWith('[')) {
            val end = authority.indexOf(']')
            if (end <= 1) return false
            val ipv6 = authority.substring(1, end)
            if (runCatching { InetAddress.getByName(ipv6) }.isFailure) return false
            val after = authority.substring(end + 1)
            if (after.isNotEmpty()) {
                if (!after.startsWith(':')) return false
                val port = after.drop(1).toIntOrNull() ?: return false
                if (port !in 1..65535) return false
            }
            return true
        }
        if (authority.contains('[') || authority.contains(']')) return false
        val host = authority.substringBefore(':')
        if (authority.contains(':')) {
            val port = authority.substringAfter(':').toIntOrNull() ?: return false
            if (port !in 1..65535) return false
        }
        if (host.isEmpty() || host.startsWith('.') || host.endsWith('.') || host.contains("..")) return false
        return host.all { it in 'a'..'z' || it in '0'..'9' || it == '.' || it == '-' }
    }

    private fun splitEscaped(body: String, sep: Char): List<String> {
        val out = mutableListOf<String>()
        val cur = StringBuilder()
        var esc = false
        for (ch in body) {
            if (esc) {
                cur.append('\\').append(ch)
                esc = false
            } else if (ch == '\\') {
                esc = true
            } else if (ch == sep) {
                out.add(cur.toString())
                cur.setLength(0)
            } else {
                cur.append(ch)
            }
        }
        if (cur.isNotEmpty()) out.add(cur.toString())
        return out
    }

    private fun unescapeWifi(s: String): String {
        val out = StringBuilder()
        var i = 0
        while (i < s.length) {
            if (s[i] == '\\' && i + 1 < s.length) {
                out.append(s[i + 1])
                i += 2
            } else {
                out.append(s[i])
                i++
            }
        }
        return out.toString()
    }

    fun parseWifiQrPayload(raw: String): WifiQrInfo? {
        val t = raw.trim()
        if (!t.startsWith("WIFI:", ignoreCase = true)) return null
        val body = t.substring(5)
        var ssid = ""
        var pass = ""
        var sec = "WPA"
        var hidden = false
        for (tok in splitEscaped(body, ';')) {
            val colonIdx = tok.indexOf(':')
            if (colonIdx <= 0) continue
            val k = tok.substring(0, colonIdx).uppercase(Locale.ROOT)
            val v = unescapeWifi(tok.substring(colonIdx + 1))
            when (k) {
                "S" -> ssid = v
                "P" -> pass = v
                "T" -> if (v.isNotEmpty()) sec = v
                "H" -> hidden = v.equals("true", ignoreCase = true) || v == "1"
            }
        }
        if (ssid.isEmpty()) return null
        return WifiQrInfo(ssid, pass, sec, hidden)
    }

    fun parseQrPayload(rawValue: String, scanTypeLabel: String = "QR Code"): QrDecodedItem {
        val trimmed = rawValue.trim()
        val label = scanTypeLabel.ifBlank { "QR Code" }
        parseWifiQrPayload(trimmed)?.let { wifi ->
            return QrDecodedItem(
                rawValue = trimmed,
                kind = QrPayloadKind.WIFI,
                scanTypeLabel = label,
                displayTitle = "Wi-Fi · ${wifi.ssid}",
                wifiSsid = wifi.ssid,
                wifiPassword = wifi.password
            )
        }
        if (isSafeHttpUrl(trimmed)) {
            return QrDecodedItem(
                rawValue = trimmed,
                kind = QrPayloadKind.URL,
                scanTypeLabel = label,
                displayTitle = "网页链接",
                safeHttpUrl = trimmed
            )
        }
        val low = trimmed.lowercase(Locale.ROOT)
        if (low.startsWith("mailto:") && low.removePrefix("mailto:").let { it.contains('@') && !it.contains(' ') }) {
            return QrDecodedItem(trimmed, QrPayloadKind.EMAIL, label, "电子邮箱")
        }
        if (low.startsWith("tel:") && trimmed.length > 4) {
            return QrDecodedItem(trimmed, QrPayloadKind.PHONE, label, "电话号码")
        }
        return QrDecodedItem(trimmed, QrPayloadKind.TEXT, label, "纯文本内容")
    }
}

// ============================================================================
// 3. Color Picker Toolkit (HEX/RGB/HSL/Tailwind + WCAG 2.1 + Tint/Shade + CSS/JSON Export)
// ============================================================================
object ColorToolkit {
    data class TailwindMatch(val token: String, val className: String, val hex: String, val exact: Boolean)
    data class WcagContrastResult(
        val onWhite: Double,
        val onBlack: Double,
        val preferredTextHex: String,
        val whiteLevel: String,
        val blackLevel: String
    )
    data class TintShadeStep(val label: String, val hex: String)
    data class ColorInfo(
        val r: Int,
        val g: Int,
        val b: Int,
        val hex: String,
        val rgb: String,
        val hsl: String,
        val tailwind: TailwindMatch,
        val wcag: WcagContrastResult,
        val scale: List<TintShadeStep>
    )

    fun analyze(r: Int, g: Int, b: Int): ColorInfo {
        val cr = r.coerceIn(0, 255)
        val cg = g.coerceIn(0, 255)
        val cb = b.coerceIn(0, 255)
        return ColorInfo(
            r = cr,
            g = cg,
            b = cb,
            hex = rgbToHex(cr, cg, cb),
            rgb = "rgb($cr, $cg, $cb)",
            hsl = rgbToHslString(cr, cg, cb),
            tailwind = nearestTailwindColor(cr, cg, cb),
            wcag = computeWcagContrast(cr, cg, cb),
            scale = generateTintShadeScale(cr, cg, cb)
        )
    }

    private val TAILWIND_PALETTE = listOf(
        Triple("white", intArrayOf(255, 255, 255), "#FFFFFF"),
        Triple("black", intArrayOf(0, 0, 0), "#000000"),
        Triple("slate-50", intArrayOf(248, 250, 252), "#F8FAFC"),
        Triple("slate-200", intArrayOf(226, 232, 240), "#E2E8F0"),
        Triple("slate-400", intArrayOf(148, 163, 184), "#94A3B8"),
        Triple("slate-600", intArrayOf(71, 85, 105), "#475569"),
        Triple("slate-800", intArrayOf(30, 41, 59), "#1E293B"),
        Triple("slate-900", intArrayOf(15, 23, 42), "#0F172A"),
        Triple("red-500", intArrayOf(239, 68, 68), "#EF4444"),
        Triple("orange-500", intArrayOf(249, 115, 22), "#F97316"),
        Triple("amber-500", intArrayOf(245, 158, 11), "#F59E0B"),
        Triple("yellow-400", intArrayOf(250, 204, 21), "#FACC15"),
        Triple("emerald-500", intArrayOf(16, 185, 129), "#10B981"),
        Triple("teal-500", intArrayOf(20, 184, 166), "#14B8A6"),
        Triple("cyan-500", intArrayOf(6, 182, 212), "#06B6D4"),
        Triple("sky-400", intArrayOf(56, 189, 248), "#38BDF8"),
        Triple("blue-500", intArrayOf(59, 130, 246), "#3B82F6"),
        Triple("blue-600", intArrayOf(37, 99, 235), "#2563EB"),
        Triple("indigo-500", intArrayOf(99, 102, 241), "#6366F1"),
        Triple("violet-500", intArrayOf(139, 92, 246), "#8B5CF6"),
        Triple("purple-500", intArrayOf(168, 85, 247), "#A855F7"),
        Triple("pink-500", intArrayOf(236, 72, 153), "#EC4899"),
        Triple("rose-500", intArrayOf(244, 63, 94), "#F43F5E")
    )

    fun rgbToHex(r: Int, g: Int, b: Int): String =
        String.format(Locale.ROOT, "#%02X%02X%02X", r.coerceIn(0, 255), g.coerceIn(0, 255), b.coerceIn(0, 255))

    fun parseHexRgb(hex: String): IntArray {
        val c = hex.trim().removePrefix("#")
        return when (c.length) {
            3 -> intArrayOf(
                "${c[0]}${c[0]}".toIntOrNull(16) ?: 0,
                "${c[1]}${c[1]}".toIntOrNull(16) ?: 0,
                "${c[2]}${c[2]}".toIntOrNull(16) ?: 0
            )
            in 6..8 -> intArrayOf(
                c.substring(0, 2).toIntOrNull(16) ?: 0,
                c.substring(2, 4).toIntOrNull(16) ?: 0,
                c.substring(4, 6).toIntOrNull(16) ?: 0
            )
            else -> intArrayOf(0, 0, 0)
        }
    }

    fun rgbToHslString(r: Int, g: Int, b: Int): String {
        val rn = r.coerceIn(0, 255) / 255.0
        val gn = g.coerceIn(0, 255) / 255.0
        val bn = b.coerceIn(0, 255) / 255.0
        val maxV = maxOf(rn, gn, bn)
        val minV = minOf(rn, gn, bn)
        val delta = maxV - minV
        val l = (maxV + minV) / 2.0
        var h = 0.0
        var s = 0.0
        if (delta > 0.0001) {
            s = delta / (1.0 - abs(2.0 * l - 1.0))
            h = when (maxV) {
                rn -> 60.0 * (((gn - bn) / delta) % 6.0)
                gn -> 60.0 * ((bn - rn) / delta + 2.0)
                else -> 60.0 * ((rn - gn) / delta + 4.0)
            }
            if (h < 0.0) h += 360.0
        }
        return "hsl(${h.roundToInt()}, ${(s * 100.0).roundToInt()}%, ${(l * 100.0).roundToInt()}%)"
    }

    fun nearestTailwindColor(r: Int, g: Int, b: Int): TailwindMatch {
        val cr = r.coerceIn(0, 255)
        val cg = g.coerceIn(0, 255)
        val cb = b.coerceIn(0, 255)
        var best = TAILWIND_PALETTE[0]
        var bestDist = Int.MAX_VALUE
        for (item in TAILWIND_PALETTE) {
            val dr = cr - item.second[0]
            val dg = cg - item.second[1]
            val db = cb - item.second[2]
            val d = dr * dr + dg * dg + db * db
            if (d < bestDist) {
                bestDist = d
                best = item
            }
        }
        val hex = rgbToHex(cr, cg, cb)
        return if (bestDist <= 1800) {
            TailwindMatch(best.first, "bg-${best.first}", best.third, bestDist == 0)
        } else {
            TailwindMatch("bg-[$hex]", "bg-[$hex]", hex, false)
        }
    }

    fun relativeLuminance(r: Int, g: Int, b: Int): Double {
        fun ch(v: Int): Double {
            val s = v.coerceIn(0, 255) / 255.0
            return if (s <= 0.03928) s / 12.92 else ((s + 0.055) / 1.055).pow(2.4)
        }
        return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    }

    fun computeWcagContrast(r: Int, g: Int, b: Int): WcagContrastResult {
        val l = relativeLuminance(r, g, b)
        val onWhite = (((1.0 + 0.05) / (l + 0.05)) * 100.0).roundToInt() / 100.0
        val onBlack = (((l + 0.05) / (0.0 + 0.05)) * 100.0).roundToInt() / 100.0
        fun cls(ratio: Double) = when {
            ratio >= 7.0 -> "AAA"
            ratio >= 4.5 -> "AA"
            else -> "FAIL"
        }
        return WcagContrastResult(
            onWhite = onWhite,
            onBlack = onBlack,
            preferredTextHex = if (onWhite >= onBlack) "#FFFFFF" else "#0F172A",
            whiteLevel = cls(onWhite),
            blackLevel = cls(onBlack)
        )
    }

    fun generateTintShadeScale(r: Int, g: Int, b: Int): List<TintShadeStep> {
        fun mix(tr: Int, tg: Int, tb: Int, f: Double): String = rgbToHex(
            (r + (tr - r) * f).roundToInt(),
            (g + (tg - g) * f).roundToInt(),
            (b + (tb - b) * f).roundToInt()
        )
        return listOf(
            TintShadeStep("100", mix(255, 255, 255, 0.80)),
            TintShadeStep("200", mix(255, 255, 255, 0.60)),
            TintShadeStep("300", mix(255, 255, 255, 0.40)),
            TintShadeStep("400", mix(255, 255, 255, 0.20)),
            TintShadeStep("500", rgbToHex(r, g, b)),
            TintShadeStep("600", mix(0, 0, 0, 0.18)),
            TintShadeStep("700", mix(0, 0, 0, 0.36)),
            TintShadeStep("800", mix(0, 0, 0, 0.54)),
            TintShadeStep("900", mix(0, 0, 0, 0.72))
        )
    }

    fun makeSwatch(r: Int, g: Int, b: Int): ColorSwatchItem {
        val hex = rgbToHex(r, g, b)
        return ColorSwatchItem(
            id = "sw_${System.currentTimeMillis()}_${r}_${g}_${b}",
            hex = hex,
            rgb = "rgb($r, $g, $b)",
            hsl = rgbToHslString(r, g, b),
            tailwind = nearestTailwindColor(r, g, b).token
        )
    }

    fun formatColorValue(item: ColorSwatchItem, format: ColorCopyFormat): String = when (format) {
        ColorCopyFormat.HEX -> item.hex
        ColorCopyFormat.HEX_NO_HASH -> item.hex.removePrefix("#")
        ColorCopyFormat.RGB -> item.rgb
        ColorCopyFormat.HSL -> item.hsl
        ColorCopyFormat.TAILWIND -> item.tailwind
    }

    fun exportSwatchesCss(swatches: List<ColorSwatchItem>): String = buildString {
        appendLine(":root {")
        swatches.forEachIndexed { idx, s ->
            appendLine("  --pinshot-color-${idx + 1}: ${s.hex}; /* ${s.rgb} · ${s.tailwind} */")
        }
        append("}")
    }

    fun exportSwatchesJson(swatches: List<ColorSwatchItem>): String {
        val arr = JSONArray()
        swatches.forEach { s ->
            arr.put(JSONObject().apply {
                put("hex", s.hex)
                put("rgb", s.rgb)
                put("hsl", s.hsl)
                put("tailwind", s.tailwind)
            })
        }
        return arr.toString(2)
    }
}

// ============================================================================
// 4. Structured Offline OCR Post-Formatter (CJK Smart Unwrap, Code Indent, Excel Table)
// ============================================================================
object OcrPostFormatter {
    data class FormattedOcrTable(
        val rows: List<List<String>>,
        val tsv: String,
        val csv: String,
        val markdown: String
    )

    private fun isCjk(c: Char): Boolean {
        val code = c.code
        return code in 0x4E00..0x9FFF || code in 0x3400..0x4DBF || code in 0x3000..0x303F || code in 0xFF00..0xFFEF
    }

    fun cleanCjkOcrSpaces(text: String): String {
        val out = StringBuilder(text.length)
        var i = 0
        while (i < text.length) {
            val ch = text[i]
            if (ch == ' ' && out.isNotEmpty() && i + 1 < text.length && isCjk(out.last()) && isCjk(text[i + 1])) {
                i++
                continue
            }
            out.append(ch)
            i++
        }
        return out.toString()
    }

    fun smartRemoveNewlines(text: String): String {
        val lines = text.lines().map { it.trim() }.filter { it.isNotEmpty() }
        if (lines.isEmpty()) return ""
        val sb = StringBuilder()
        for (line in lines) {
            if (sb.isNotEmpty()) {
                val prev = sb.last()
                val next = line.first()
                if (prev in "。！？；：.!?;:" ) {
                    sb.append('\n')
                } else if (isCjk(prev) && isCjk(next)) {
                    // join CJK seamlessly
                } else {
                    sb.append(' ')
                }
            }
            sb.append(line)
        }
        return cleanCjkOcrSpaces(sb.toString())
    }

    private data class VisualRow(var avgY: Float, var avgH: Float, val blocks: MutableList<OcrTextBlock>)

    private fun groupRows(blocks: List<OcrTextBlock>): List<VisualRow> {
        val sorted = blocks.filter { it.text.isNotBlank() }
            .sortedWith(compareBy<OcrTextBlock> { it.bounds.y + it.bounds.height * 0.5f }.thenBy { it.bounds.x })
        val rows = mutableListOf<VisualRow>()
        for (b in sorted) {
            val h = max(8, b.bounds.height).toFloat()
            val cy = b.bounds.y + h * 0.5f
            val best = rows.filter { abs(cy - it.avgY) <= max(6f, min(it.avgH, h) * 0.6f) }
                .minByOrNull { abs(cy - it.avgY) }
            if (best != null) {
                val n = best.blocks.size
                best.avgY = (best.avgY * n + cy) / (n + 1)
                best.avgH = (best.avgH * n + h) / (n + 1)
                best.blocks.add(b)
            } else {
                rows.add(VisualRow(cy, h, mutableListOf(b)))
            }
        }
        rows.sortBy { it.avgY }
        rows.forEach { r -> r.blocks.sortBy { it.bounds.x } }
        return rows
    }

    fun formatOcrAsCode(blocks: List<OcrTextBlock>): String {
        val rows = groupRows(blocks)
        if (rows.isEmpty()) return ""
        val minLeft = rows.minOf { it.blocks.first().bounds.x }
        var sumW = 0.0
        var weight = 0.0
        for (b in blocks) {
            val t = b.text.trim()
            if (t.isEmpty() || b.bounds.width <= 0) continue
            val units = t.sumOf { if (it.code > 127) 1.8 else 1.0 }
            val cw = b.bounds.width / units
            if (cw in 3.0..48.0) {
                sumW += cw * units
                weight += units
            }
        }
        val charW = if (weight > 0.0) (sumW / weight).coerceIn(4.0, 28.0) else 8.5
        val lines = mutableListOf<String>()
        var prevRow: VisualRow? = null
        for (row in rows) {
            if (prevRow != null) {
                val gap = row.avgY - prevRow.avgY
                val step = max(10f, (row.avgH + prevRow.avgH) * 0.5f)
                if (gap > step * 2.15f) lines.add("")
            }
            val first = row.blocks.first()
            val rawSpaces = ((max(0, first.bounds.x - minLeft)) / charW).roundToInt()
            val indent = if (rawSpaces <= 1) 0 else min(24, ((rawSpaces / 2.0).roundToInt() * 2))
            val sb = StringBuilder(" ".repeat(indent)).append(first.text.trimEnd())
            var prevRight = first.bounds.x + first.bounds.width
            for (i in 1 until row.blocks.size) {
                val cur = row.blocks[i]
                val gapSpaces = ((max(0, cur.bounds.x - prevRight)) / charW).roundToInt().coerceIn(1, 12)
                sb.append(" ".repeat(gapSpaces)).append(cur.text.trim())
                prevRight = max(prevRight, cur.bounds.x + cur.bounds.width)
            }
            lines.add(sb.toString())
            prevRow = row
        }
        return lines.joinToString("\n")
    }

    fun normalizeSpreadsheetNumber(raw: String): String {
        val t = raw.trim()
        if (t.isEmpty()) return t
        if (Regex("""^\d{4}[-/.年]\d{1,2}[-/.月]\d{1,2}""").containsMatchIn(t) || Regex("""^\d{1,2}:\d{2}""").containsMatchIn(t)) {
            return t
        }
        var work = t
        var neg = false
        if (work.startsWith('(') && work.endsWith(')')) {
            neg = true
            work = work.substring(1, work.length - 1).trim()
        }
        if (work.startsWith('-')) {
            neg = !neg
            work = work.drop(1).trim()
        }
        val curPrefix = Regex("""^(?:RMB|CNY|USD|EUR|HKD|JPY|[¥￥$€£])\s*""", RegexOption.IGNORE_CASE)
        val hadCur = curPrefix.containsMatchIn(work) || work.endsWith("元")
        work = work.replace(curPrefix, "").removeSuffix("元").trim()
        val hadComma = work.contains(',') || work.contains('，')
        val validShape = Regex("""^\d{1,3}(?:[,，]\d{3})+(?:\.\d+)?$""").matches(work) ||
            Regex("""^\d+(?:\.\d+)?$""").matches(work)
        if (!validShape) return t
        val clean = work.replace(",", "").replace("，", "")
        if (!hadCur && !neg && !hadComma && !clean.contains('.')) {
            if (clean.length > 1 && clean.startsWith('0')) return t
            if (clean.length >= 11) return t
        }
        return if (neg) "-$clean" else clean
    }

    fun formatOcrAsTable(blocks: List<OcrTextBlock>, cleanNumbers: Boolean = true): FormattedOcrTable {
        val rows = groupRows(blocks)
        if (rows.isEmpty()) return FormattedOcrTable(emptyList(), "", "", "")
        val splitRows = rows.map { r ->
            if (r.blocks.size == 1 && r.blocks[0].text.contains(Regex("""\s{2,}|\t"""))) {
                r.blocks[0].text.split(Regex("""\s{2,}|\t""")).map { it.trim() }.filter { it.isNotEmpty() }
            } else {
                r.blocks.map { it.text.trim() }
            }
        }.map { cols ->
            if (cleanNumbers) cols.map { normalizeSpreadsheetNumber(it) } else cols
        }
        val colCount = splitRows.maxOfOrNull { it.size } ?: 1
        val normalized = splitRows.map { r -> r + List((colCount - r.size).coerceAtLeast(0)) { "" } }
        val tsv = normalized.joinToString("\n") { row ->
            row.joinToString("\t") { it.replace("\n", " ").trim() }
        }
        val csv = "\uFEFF" + normalized.joinToString("\n") { row ->
            row.joinToString(",") { cell ->
                val c = cell.replace("\n", " ").trim()
                if (c.contains(',') || c.contains('"')) "\"${c.replace("\"", "\"\"")}\"" else c
            }
        }
        val md = buildString {
            val header = normalized.first()
            appendLine("| ${header.joinToString(" | ") { it.replace("|", "\\|") }} |")
            appendLine("| ${List(colCount) { "---" }.joinToString(" | ")} |")
            normalized.drop(1).forEach { row ->
                appendLine("| ${row.joinToString(" | ") { it.replace("|", "\\|") }} |")
            }
        }.trimEnd()
        return FormattedOcrTable(normalized, tsv, csv, md)
    }
}

// ============================================================================
// 5. Smart Clipboard Engine (Classify, Sensitive Mask/Burn, 10 Transforms, Snippet Vars)
// ============================================================================
object ClipboardStudioEngine {
    fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun computeTextHash(text: String): String =
        sha256Hex(("cb:text:v1:$text").toByteArray(StandardCharsets.UTF_8))

    fun detectColorHex(raw: String): String? {
        val t = raw.trim()
        if (t.isEmpty() || t.length > 48 || t.contains('\n')) return null
        if (t.startsWith('#')) {
            val b = t.drop(1)
            if (b.length == 3 && b.all { it.isDigit() || it.lowercaseChar() in 'a'..'f' }) {
                return "#${b[0]}${b[0]}${b[1]}${b[1]}${b[2]}${b[2]}".uppercase(Locale.ROOT)
            }
            if ((b.length == 6 || b.length == 8) && b.all { it.isDigit() || it.lowercaseChar() in 'a'..'f' }) {
                return "#${b.take(6).uppercase(Locale.ROOT)}"
            }
            return null
        }
        val low = t.lowercase(Locale.ROOT)
        val inner = when {
            low.startsWith("rgb(") && low.endsWith(")") -> low.removePrefix("rgb(").removeSuffix(")")
            low.startsWith("rgba(") && low.endsWith(")") -> low.removePrefix("rgba(").removeSuffix(")")
            else -> null
        }
        if (inner != null) {
            val p = inner.split(',').map { it.trim() }
            if (p.size == 3 || p.size == 4) {
                val r = p[0].toIntOrNull() ?: return null
                val g = p[1].toIntOrNull() ?: return null
                val b = p[2].toIntOrNull() ?: return null
                if (r in 0..255 && g in 0..255 && b in 0..255) return ColorToolkit.rgbToHex(r, g, b)
            }
        }
        return null
    }

    fun classifyText(text: String): Pair<ClipboardItemKind, String> {
        val t = text.trim()
        detectColorHex(t)?.let { return ClipboardItemKind.COLOR to it }
        if (!t.any { it.isWhitespace() } && t.length in 10..2048 && (t.startsWith("https://") || t.startsWith("http://"))) {
            return ClipboardItemKind.LINK to ""
        }
        val codeMarkers = listOf("function ", "const ", "import ", "fn ", "pub ", "class ", "SELECT ", "def ", "=>", "::")
        val looksCode = codeMarkers.any { t.contains(it) } ||
            (t.startsWith("{") && t.endsWith("}") && t.contains(":")) ||
            (t.startsWith("[") && t.endsWith("]") && t.contains("{")) ||
            (t.startsWith("<") && t.contains("</"))
        if (looksCode && (t.lines().size >= 2 || t.length >= 24)) {
            return ClipboardItemKind.CODE to ""
        }
        return ClipboardItemKind.TEXT to ""
    }

    fun detectSensitiveText(text: String): String? {
        val t = text.trim()
        if (t.isEmpty()) return null
        if (t.contains("-----BEGIN ") && t.contains("PRIVATE KEY-----")) return "私钥凭据"
        val prefixes = listOf("sk-", "ghp_", "gho_", "github_pat_", "AKIA", "AIza", "xoxb-", "xoxp-", "Bearer ")
        for (p in prefixes) {
            val idx = t.indexOf(p)
            if (idx >= 0) {
                val tail = t.substring(idx + p.length).takeWhile { it.isLetterOrDigit() || it in "_-." }
                if (tail.length >= 14) return "API 密钥"
            }
        }
        val compact = t.filter { it.isLetterOrDigit() }
        if (t.length <= 32) {
            if (PiiRedactionEngine.isValidCnIdCard(compact)) return "身份证号"
            if (PiiRedactionEngine.isValidLuhnCard(compact)) return "银行卡号"
        }
        if (!t.contains('\n')) {
            val words = t.split(Regex("""\s+""")).filter { it.isNotEmpty() }
            if ((words.size == 12 || words.size == 24) && words.all { it.length in 3..8 && it.all { c -> c in 'a'..'z' } }) {
                return "助记词"
            }
        }
        return null
    }

    fun maskSensitivePreview(text: String): String {
        val t = text.trim()
        return if (t.length <= 8) "••••••••" else "${t.take(4)}••••••••${t.takeLast(4)}"
    }

    fun makePreview(text: String, maxChars: Int = 200): String {
        val t = text.trim()
        return if (t.length <= maxChars) t else "${t.take(maxChars - 1)}…"
    }

    fun createTextEntry(
        rawText: String,
        autoBurnSec: Int = 300,
        nowMs: Long = System.currentTimeMillis()
    ): ClipboardEntryItem {
        val (kind, colorHex) = classifyText(rawText)
        val sensLabel = detectSensitiveText(rawText)
        val isSens = sensLabel != null
        val expiresAt = if (isSens && autoBurnSec > 0) nowMs + autoBurnSec * 1000L else 0L
        return ClipboardEntryItem(
            id = "cb_${nowMs}_${UUID.randomUUID().toString().take(6)}",
            kind = kind,
            contentHash = computeTextHash(rawText),
            textContent = rawText,
            previewText = if (isSens) maskSensitivePreview(rawText) else makePreview(rawText),
            colorHex = colorHex,
            isSensitive = isSens,
            sensitiveLabel = sensLabel.orEmpty(),
            expiresAtMs = expiresAt,
            createdAt = nowMs
        )
    }

    fun purgeExpiredSensitive(
        entries: List<ClipboardEntryItem>,
        nowMs: Long = System.currentTimeMillis()
    ): List<ClipboardEntryItem> = entries.filter { e ->
        !e.isSensitive || e.expiresAtMs <= 0L || e.expiresAtMs > nowMs
    }

    fun expandSnippetVariables(text: String, nowMs: Long = System.currentTimeMillis()): String {
        val d = Date(nowMs)
        val dateStr = SimpleDateFormat("yyyy-MM-dd", Locale.ROOT).format(d)
        val timeStr = SimpleDateFormat("HH:mm:ss", Locale.ROOT).format(d)
        val dtStr = "$dateStr $timeStr"
        return text
            .replace("{{date}}", dateStr)
            .replace("{{time}}", timeStr)
            .replace("{{datetime}}", dtStr)
            .replace("{{uuid}}", UUID.randomUUID().toString())
    }

    fun transformText(raw: String, mode: ClipboardTextTransform): Result<String> = runCatching {
        when (mode) {
            ClipboardTextTransform.PLAIN_TEXT -> raw.replace("\r\n", "\n").lines().joinToString("\n") { it.trimEnd() }.trim()
            ClipboardTextTransform.PDF_MERGE_LINES -> OcrPostFormatter.smartRemoveNewlines(raw)
            ClipboardTextTransform.JSON_PRETTY -> {
                val t = raw.trim()
                if (t.startsWith("[")) JSONArray(t).toString(2) else JSONObject(t).toString(2)
            }
            ClipboardTextTransform.JSON_MINIFY -> {
                val t = raw.trim()
                if (t.startsWith("[")) JSONArray(t).toString() else JSONObject(t).toString()
            }
            ClipboardTextTransform.REMOVE_EMPTY_LINES -> raw.lines().filter { it.isNotBlank() }.joinToString("\n")
            ClipboardTextTransform.UPPERCASE -> raw.uppercase(Locale.ROOT)
            ClipboardTextTransform.LOWERCASE -> raw.lowercase(Locale.ROOT)
            ClipboardTextTransform.BASE64_ENCODE -> Base64.getEncoder().encodeToString(raw.toByteArray(StandardCharsets.UTF_8))
            ClipboardTextTransform.BASE64_DECODE -> String(Base64.getDecoder().decode(raw.trim()), StandardCharsets.UTF_8)
            ClipboardTextTransform.TIMESTAMP_CONVERT -> {
                val t = raw.trim()
                val num = t.toLongOrNull()
                if (num != null) {
                    val ms = if (abs(num) < 10_000_000_000L) num * 1000L else num
                    SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.ROOT).format(Date(ms))
                } else {
                    val fmt = if (t.length <= 10) "yyyy-MM-dd" else "yyyy-MM-dd HH:mm:ss"
                    val parsed = SimpleDateFormat(fmt, Locale.ROOT).parse(t) ?: error("无法识别日期或时间戳格式")
                    (parsed.time / 1000L).toString()
                }
            }
        }
    }
}

// ============================================================================
// 6. Export Filename Template Engine
// ============================================================================
object FilenameTemplateEngine {
    fun sanitizeSegment(raw: String): String {
        val out = StringBuilder()
        var prevSep = false
        for (ch in raw) {
            val bad = ch in "\\/:*?\"<>|\u0000" || ch.isISOControl() || ch.isWhitespace()
            if (bad) {
                if (!prevSep && out.isNotEmpty()) {
                    out.append('_')
                    prevSep = true
                }
            } else {
                out.append(ch)
                prevSep = (ch == '_')
            }
        }
        return out.toString().trim('.', '_', ' ').take(96)
    }

    fun formatExportFileName(template: String, typeTag: String, nowMs: Long = System.currentTimeMillis(), seq: Int = 1): String {
        val d = Date(nowMs)
        val yyyy = SimpleDateFormat("yyyy", Locale.ROOT).format(d)
        val mm = SimpleDateFormat("MM", Locale.ROOT).format(d)
        val dd = SimpleDateFormat("dd", Locale.ROOT).format(d)
        val hh = SimpleDateFormat("HH", Locale.ROOT).format(d)
        val min = SimpleDateFormat("mm", Locale.ROOT).format(d)
        val ss = SimpleDateFormat("ss", Locale.ROOT).format(d)
        val cleanType = sanitizeSegment(typeTag).ifEmpty { "Shot" }
        val tpl = template.trim().ifEmpty { "PinShot_{type}_{yyyyMMdd}_{HHmmss}" }
        val expanded = tpl
            .replace("{type}", cleanType)
            .replace("{yyyyMMdd}", "$yyyy$mm$dd")
            .replace("{HHmmss}", "$hh$min$ss")
            .replace("{yyyy}", yyyy)
            .replace("{MM}", mm)
            .replace("{dd}", dd)
            .replace("{HH}", hh)
            .replace("{mm}", min)
            .replace("{ss}", ss)
            .replace("{seq}", String.format(Locale.ROOT, "%03d", seq.coerceAtLeast(1)))
        return sanitizeSegment(expanded).ifEmpty { "PinShot_${cleanType}_$yyyy$mm${dd}_$hh$min$ss" }
    }
}

// ============================================================================
// 7. Pinyin Initials & Full-Text History Search Engine
// ============================================================================
object PinyinSearchEngine {
    // GB2312 boundary table for fast zero-dependency CJK pinyin initial lookup (covers 3,755 level-1 Hanzi)
    private val GB2312_BOUNDARIES = intArrayOf(
        1601, 1637, 1833, 2078, 2274, 2302, 2433, 2594, 2787,
        3106, 3212, 3472, 3635, 3722, 3730, 3858, 4027, 4086,
        4390, 4558, 4684, 4925, 5249, 5590
    )
    private val GB2312_LETTERS = "abcdefghjklmnopqrstwxyz"

    fun cjkPinyinInitial(ch: Char): Char? {
        if (ch in 'a'..'z' || ch in 'A'..'Z' || ch in '0'..'9') return ch.lowercaseChar()
        if (ch.code !in 0x4E00..0x9FFF) return null
        val bytes = runCatching { ch.toString().toByteArray(charset("GBK")) }.getOrNull() ?: return null
        if (bytes.size != 2) return null
        val b0 = (bytes[0].toInt() and 0xFF) - 160
        val b1 = (bytes[1].toInt() and 0xFF) - 160
        if (b0 < 16 || b0 > 55) return null
        val secPos = b0 * 100 + b1
        for (i in 0 until GB2312_LETTERS.length) {
            if (secPos >= GB2312_BOUNDARIES[i] && secPos < GB2312_BOUNDARIES[i + 1]) {
                return GB2312_LETTERS[i]
            }
        }
        return null
    }

    fun extractPinyinInitials(text: String): String {
        val sb = StringBuilder(text.length)
        for (ch in text) {
            cjkPinyinInitial(ch)?.let { sb.append(it) }
        }
        return sb.toString()
    }

    fun extractSearchSnippet(text: String, query: String, radius: Int = 28): String {
        val collapsed = text.replace(Regex("""\s+"""), " ").trim()
        if (collapsed.isEmpty()) return ""
        val terms = query.trim().lowercase(Locale.ROOT).split(Regex("""\s+""")).filter { it.isNotEmpty() }
        val low = collapsed.lowercase(Locale.ROOT)
        var bestPos = -1
        var bestLen = 0
        for (t in terms) {
            val p = low.indexOf(t)
            if (p >= 0 && (bestPos == -1 || p < bestPos)) {
                bestPos = p
                bestLen = t.length
            }
        }
        if (bestPos < 0) return if (collapsed.length <= radius * 2) collapsed else "${collapsed.take(radius * 2)}…"
        val s = (bestPos - radius).coerceAtLeast(0)
        val e = (bestPos + bestLen + radius).coerceAtMost(collapsed.length)
        return buildString {
            if (s > 0) append('…')
            append(collapsed.substring(s, e))
            if (e < collapsed.length) append('…')
        }
    }

    fun matchHistoryItem(item: HistoryRecordItem, query: String, includeOcr: Boolean): Pair<Int, String>? {
        val q = query.trim()
        if (q.isEmpty()) return 1 to item.ocrText.take(64)
        val terms = q.lowercase(Locale.ROOT).split(Regex("""\s+""")).filter { it.isNotEmpty() }
        val titleLow = item.title.lowercase(Locale.ROOT)
        val titlePy = extractPinyinInitials(item.title)
        val ocrLow = if (includeOcr) item.ocrText.lowercase(Locale.ROOT) else ""
        val ocrPy = if (includeOcr) extractPinyinInitials(item.ocrText) else ""
        var score = 0
        var ocrHit = false
        for (term in terms) {
            val inTitle = titleLow.contains(term) || (term.all { it in 'a'..'z' } && titlePy.contains(term))
            val inOcr = includeOcr && (ocrLow.contains(term) || (term.all { it in 'a'..'z' } && ocrPy.contains(term)))
            if (!inTitle && !inOcr) return null
            if (inOcr) {
                score += 30
                ocrHit = true
            }
            if (inTitle) score += 20
        }
        val snippet = if (ocrHit) extractSearchSnippet(item.ocrText, q) else item.title
        return score to snippet
    }
}

// ============================================================================
// 8. Pure Kotlin Multi-Page PDF 1.4 Image Exporter (FitImage / A4Portrait)
// ============================================================================
enum class PdfPageSizeMode(val id: String, val label: String) {
    FIT_IMAGE("fit_image", "原图自适应"),
    A4_PORTRAIT("a4_portrait", "A4 纵向排版")
}

data class PdfPageInput(val widthPx: Int, val heightPx: Int, val jpegBytes: ByteArray)

data class PdfPageGeometry(
    val pageWidthPt: Double,
    val pageHeightPt: Double,
    val drawXPt: Double,
    val drawYPt: Double,
    val drawWidthPt: Double,
    val drawHeightPt: Double
)

object Pdf14Exporter {
    const val MAX_PDF_PAGES = 50
    const val A4_WIDTH_PT = 595.28
    const val A4_HEIGHT_PT = 841.89
    private const val MAX_DIM_PT = 14_400.0

    fun computePageGeometry(widthPx: Int, heightPx: Int, mode: PdfPageSizeMode, marginPt: Double = 24.0): PdfPageGeometry {
        val m = marginPt.coerceIn(0.0, 144.0)
        val w = max(1, widthPx).toDouble()
        val h = max(1, heightPx).toDouble()
        return when (mode) {
            PdfPageSizeMode.FIT_IMAGE -> {
                val rawW = w * 0.75
                val rawH = h * 0.75
                val maxC = max(72.0, MAX_DIM_PT - m * 2.0)
                val fit = min(1.0, min(maxC / rawW, maxC / rawH))
                val dw = max(1.0, rawW * fit)
                val dh = max(1.0, rawH * fit)
                PdfPageGeometry(dw + m * 2.0, dh + m * 2.0, m, m, dw, dh)
            }
            PdfPageSizeMode.A4_PORTRAIT -> {
                val availW = max(36.0, A4_WIDTH_PT - m * 2.0)
                val availH = max(36.0, A4_HEIGHT_PT - m * 2.0)
                val scale = min(availW / w, availH / h)
                val dw = max(1.0, w * scale)
                val dh = max(1.0, h * scale)
                PdfPageGeometry(A4_WIDTH_PT, A4_HEIGHT_PT, (A4_WIDTH_PT - dw) * 0.5, (A4_HEIGHT_PT - dh) * 0.5, dw, dh)
            }
        }
    }

    fun buildPdfFromJpegs(pages: List<PdfPageInput>, mode: PdfPageSizeMode = PdfPageSizeMode.FIT_IMAGE, marginPt: Double = 24.0): Result<ByteArray> = runCatching {
        if (pages.isEmpty()) error("PDF 导出需要至少 1 张图片")
        if (pages.size > MAX_PDF_PAGES) error("单次最多支持导出 $MAX_PDF_PAGES 页 PDF")
        pages.forEachIndexed { idx, p ->
            if (p.widthPx <= 0 || p.heightPx <= 0) error("第 ${idx + 1} 页图片尺寸无效")
            if (p.jpegBytes.size < 4 || (p.jpegBytes[0].toInt() and 0xFF) != 0xFF || (p.jpegBytes[1].toInt() and 0xFF) != 0xD8) {
                error("第 ${idx + 1} 页不是有效的 JPEG 图像数据")
            }
        }
        val totalObjects = 2 + pages.size * 3
        val offsets = IntArray(totalObjects + 1)
        val out = ByteArrayOutputStream(pages.sumOf { it.jpegBytes.size + 512 } + 2048)
        fun writeAscii(s: String) = out.write(s.toByteArray(StandardCharsets.ISO_8859_1))

        out.write(byteArrayOf('%'.code.toByte(), 'P'.code.toByte(), 'D'.code.toByte(), 'F'.code.toByte(), '-'.code.toByte(), '1'.code.toByte(), '.'.code.toByte(), '4'.code.toByte(), '\n'.code.toByte(), '%'.code.toByte(), 0xE2.toByte(), 0xE3.toByte(), 0xCF.toByte(), 0xD3.toByte(), '\n'.code.toByte()))
        offsets[1] = out.size()
        writeAscii("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")

        offsets[2] = out.size()
        val kids = (pages.indices).joinToString(" ") { "${3 + it * 3} 0 R" }
        writeAscii("2 0 obj\n<< /Type /Pages /Kids [$kids] /Count ${pages.size} >>\nendobj\n")

        pages.forEachIndexed { idx, p ->
            val pageId = 3 + idx * 3
            val imgId = pageId + 1
            val contentId = pageId + 2
            val g = computePageGeometry(p.widthPx, p.heightPx, mode, marginPt)

            offsets[pageId] = out.size()
            writeAscii(String.format(
                Locale.ROOT,
                "%d 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.2f %.2f] /Resources << /XObject << /Im0 %d 0 R >> /ProcSet [/PDF /ImageC] >> /Contents %d 0 R >>\nendobj\n",
                pageId, g.pageWidthPt, g.pageHeightPt, imgId, contentId
            ))

            offsets[imgId] = out.size()
            writeAscii("$imgId 0 obj\n<< /Type /XObject /Subtype /Image /Width ${p.widthPx} /Height ${p.heightPx} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${p.jpegBytes.size} >>\nstream\n")
            out.write(p.jpegBytes)
            writeAscii("\nendstream\nendobj\n")

            val content = String.format(Locale.ROOT, "q\n%.2f 0 0 %.2f %.2f %.2f cm\n/Im0 Do\nQ\n", g.drawWidthPt, g.drawHeightPt, g.drawXPt, g.drawYPt)
            offsets[contentId] = out.size()
            writeAscii("$contentId 0 obj\n<< /Length ${content.length} >>\nstream\n${content}endstream\nendobj\n")
        }

        val xrefOffset = out.size()
        writeAscii("xref\n0 ${totalObjects + 1}\n")
        writeAscii("0000000000 65535 f \n")
        for (i in 1..totalObjects) {
            writeAscii(String.format(Locale.ROOT, "%010d 00000 n \n", offsets[i]))
        }
        writeAscii("trailer\n<< /Size ${totalObjects + 1} /Root 1 0 R >>\nstartxref\n$xrefOffset\n%%EOF\n")
        out.toByteArray()
    }
}

// ============================================================================
// 9. SOP Operation Guide Exporter (HTML5 + Markdown)
// ============================================================================
object SopGuideExporter {
    data class GuideStepInput(
        val stepNumber: Int,
        val title: String,
        val note: String,
        val imageSrc: String,
        val width: Int = 0,
        val height: Int = 0
    )

    fun escapeHtml(raw: String): String = buildString(raw.length) {
        for (c in raw) {
            when (c) {
                '&' -> append("&amp;")
                '<' -> append("&lt;")
                '>' -> append("&gt;")
                '"' -> append("&quot;")
                '\'' -> append("&#39;")
                else -> append(c)
            }
        }
    }

    private fun sanitizeImageSrc(raw: String): String? {
        val t = raw.trim()
        if (t.isEmpty() || t.any { it.isISOControl() }) return null
        val low = t.lowercase(Locale.ROOT)
        val ok = (low.startsWith("data:image/") && !low.startsWith("data:image/svg")) ||
            low.startsWith("https://") || low.startsWith("http://") ||
            (t.startsWith("./") && !t.contains(".."))
        return if (ok) t else null
    }

    fun renderGuideHtml(docTitle: String, subtitle: String, dateStr: String, steps: List<GuideStepInput>): String {
        val title = escapeHtml(docTitle.ifBlank { "操作指南" })
        val sub = escapeHtml(subtitle.trim())
        val dt = escapeHtml(dateStr.trim())
        return buildString(4096) {
            appendLine("<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\"/>")
            appendLine("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1.0\"/>")
            appendLine("<title>$title</title>")
            appendLine("<style>body{margin:0;padding:24px 16px;background:#f8fafc;color:#0f172a;font-family:-apple-system,BlinkMacSystemFont,'PingFang SC',sans-serif;line-height:1.65}.page{max-width:900px;margin:0 auto}.card{background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:20px 24px;margin-bottom:18px}.badge{display:inline-block;background:#2563eb;color:#fff;font-size:12px;font-weight:700;padding:3px 10px;border-radius:8px;margin-right:10px}.note{background:#f8fafc;border-left:3px solid #2563eb;padding:10px 14px;color:#334155}figure{margin:12px 0 0;border:1px solid #e2e8f0;border-radius:10px;overflow:hidden;text-align:center}img{max-width:100%;height:auto;display:block;margin:0 auto}footer{text-align:center;color:#64748b;font-size:12px;margin-top:24px}</style></head><body><main class=\"page\">")
            appendLine("<header class=\"card\"><h1>$title</h1>")
            if (sub.isNotEmpty()) appendLine("<p>$sub</p>")
            appendLine("<p>共 ${steps.size} 步${if (dt.isNotEmpty()) " · 生成日期：$dt" else ""}</p></header>")
            steps.forEachIndexed { idx, s ->
                val num = if (s.stepNumber > 0) s.stepNumber else idx + 1
                val st = escapeHtml(s.title.ifBlank { "步骤 $num" })
                appendLine("<section class=\"card\" id=\"step-$num\"><h2><span class=\"badge\">步骤 ${"%02d".format(num)}</span>$st</h2>")
                if (s.note.isNotBlank()) {
                    appendLine("<p class=\"note\">${escapeHtml(s.note.trim()).replace("\n", "<br/>")}</p>")
                }
                val safeSrc = sanitizeImageSrc(s.imageSrc)
                if (safeSrc != null) {
                    appendLine("<figure><img src=\"${escapeHtml(safeSrc)}\" alt=\"步骤 $num：$st\"/></figure>")
                }
                appendLine("</section>")
            }
            appendLine("<footer>由 瞬贴 PinShot 生成</footer></main></body></html>")
        }
    }

    fun renderGuideMarkdown(docTitle: String, subtitle: String, dateStr: String, steps: List<GuideStepInput>): String = buildString {
        appendLine("# ${docTitle.ifBlank { "操作指南" }}")
        appendLine()
        if (subtitle.isNotBlank()) appendLine("> ${subtitle.trim()}")
        appendLine("> ${if (dateStr.isNotBlank()) "生成日期：${dateStr.trim()} · " else ""}共 ${steps.size} 步")
        appendLine()
        steps.forEachIndexed { idx, s ->
            val num = if (s.stepNumber > 0) s.stepNumber else idx + 1
            val st = s.title.ifBlank { "步骤 $num" }
            appendLine("## 步骤 $num：$st")
            appendLine()
            if (s.note.isNotBlank()) {
                appendLine(s.note.trim())
                appendLine()
            }
            val safeSrc = sanitizeImageSrc(s.imageSrc)
            if (safeSrc != null) {
                appendLine("![步骤 $num：$st]($safeSrc)")
                appendLine()
            }
        }
    }
}

// ============================================================================
// 10. Pure Kotlin Adaptive 256-Color LZW GIF89a Encoder (Looping, 32 MB OOM cap)
// ============================================================================
object Gif89aEncoder {
    const val MAX_GIF_OUTPUT_BYTES = 32 * 1024 * 1024
    private const val HIST_SIZE = 32_768

    private class ColorBox(var bins: MutableList<Pair<Int, Long>>) {
        fun ranges(): IntArray {
            var r0 = 31; var r1 = 0; var g0 = 31; var g1 = 0; var b0 = 31; var b1 = 0
            for ((k, _) in bins) {
                val r = (k ushr 10) and 31
                val g = (k ushr 5) and 31
                val b = k and 31
                if (r < r0) r0 = r; if (r > r1) r1 = r
                if (g < g0) g0 = g; if (g > g1) g1 = g
                if (b < b0) b0 = b; if (b > b1) b1 = b
            }
            return intArrayOf(r0, r1, g0, g1, b0, b1)
        }
        fun maxSpan(): Int {
            if (bins.size <= 1) return 0
            val rg = ranges()
            return maxOf(rg[1] - rg[0], rg[3] - rg[2], rg[5] - rg[4])
        }
        fun totalWeight(): Long = bins.sumOf { it.second }
        fun avgRgb(): ByteArray {
            var sr = 0L; var sg = 0L; var sb = 0L; var sw = 0L
            for ((k, w) in bins) {
                sr += (((k ushr 10) and 31) * 255 / 31) * w
                sg += (((k ushr 5) and 31) * 255 / 31) * w
                sb += ((k and 31) * 255 / 31) * w
                sw += w
            }
            if (sw == 0L) return byteArrayOf(0, 0, 0)
            return byteArrayOf((sr / sw).toByte(), (sg / sw).toByte(), (sb / sw).toByte())
        }
        fun split(): Pair<ColorBox, ColorBox> {
            val rg = ranges()
            val dr = rg[1] - rg[0]; val dg = rg[3] - rg[2]; val db = rg[5] - rg[4]
            when {
                dr >= dg && dr >= db -> bins.sortBy { (it.first ushr 10) and 31 }
                dg >= db -> bins.sortBy { (it.first ushr 5) and 31 }
                else -> bins.sortBy { it.first and 31 }
            }
            val half = totalWeight() / 2L
            var acc = 0L
            var idx = 1
            for (i in bins.indices) {
                acc += bins[i].second
                if (acc >= half && i + 1 < bins.size) {
                    idx = i + 1
                    break
                }
            }
            return ColorBox(bins.subList(0, idx).toMutableList()) to ColorBox(bins.subList(idx, bins.size).toMutableList())
        }
    }

    private fun rgb555(r: Int, g: Int, b: Int): Int = ((r ushr 3) shl 10) or ((g ushr 3) shl 5) or (b ushr 3)

    fun encodeGif89a(framesRgba: List<ByteArray>, width: Int, height: Int, fps: Int): Result<ByteArray> = runCatching {
        if (framesRgba.isEmpty() || width <= 0 || height <= 0 || width > 65535 || height > 65535) {
            error("GIF 编码需要至少 1 帧有效图像")
        }
        val pixelCount = width * height
        val expected = pixelCount * 4
        framesRgba.forEachIndexed { idx, f ->
            if (f.size < expected) error("第 ${idx + 1} 帧像素缓冲区不足")
        }
        val delayCs = max(2, (100.0 / fps.coerceIn(1, 30)).roundToInt())
        val hist = LongArray(HIST_SIZE)
        for (f in framesRgba) {
            var i = 0
            while (i < expected) {
                val k = rgb555(f[i].toInt() and 0xFF, f[i + 1].toInt() and 0xFF, f[i + 2].toInt() and 0xFF)
                hist[k]++
                i += 4
            }
        }
        val initial = mutableListOf<Pair<Int, Long>>()
        for (k in 0 until HIST_SIZE) if (hist[k] > 0) initial.add(k to hist[k])
        val boxes = mutableListOf(if (initial.isEmpty()) ColorBox(mutableListOf(0 to 1L)) else ColorBox(initial))
        while (boxes.size < 256) {
            val bestIdx = boxes.indices
                .filter { boxes[it].bins.size > 1 && boxes[it].maxSpan() > 0 }
                .maxByOrNull { (boxes[it].maxSpan().toLong() shl 32) or (boxes[it].totalWeight() and 0xFFFFFFFFL) }
                ?: break
            val target = boxes.removeAt(bestIdx)
            val (l, r) = target.split()
            boxes.add(l); boxes.add(r)
        }
        val palette = Array(256) { byteArrayOf(0, 0, 0) }
        val palLen = min(256, boxes.size)
        for (i in 0 until palLen) palette[i] = boxes[i].avgRgb()
        val lut = IntArray(HIST_SIZE) { -1 }

        val out = ByteArrayOutputStream(max(1024, pixelCount / 2))
        fun u16le(v: Int) { out.write(v and 0xFF); out.write((v ushr 8) and 0xFF) }
        out.write("GIF89a".toByteArray(StandardCharsets.ISO_8859_1))
        u16le(width); u16le(height)
        out.write(0xF7); out.write(0x00); out.write(0x00)
        for (rgb in palette) out.write(rgb)
        out.write(byteArrayOf(0x21, 0xFF.toByte(), 0x0B, 'N'.code.toByte(), 'E'.code.toByte(), 'T'.code.toByte(), 'S'.code.toByte(), 'C'.code.toByte(), 'A'.code.toByte(), 'P'.code.toByte(), 'E'.code.toByte(), '2'.code.toByte(), '.'.code.toByte(), '0'.code.toByte(), 0x03, 0x01, 0x00, 0x00, 0x00))

        val indices = ByteArray(pixelCount)
        for (f in framesRgba) {
            var pi = 0
            var bi = 0
            while (pi < pixelCount) {
                val key = rgb555(f[bi].toInt() and 0xFF, f[bi + 1].toInt() and 0xFF, f[bi + 2].toInt() and 0xFF)
                var mapped = lut[key]
                if (mapped < 0) {
                    val r = ((key ushr 10) and 31) * 255 / 31
                    val g = ((key ushr 5) and 31) * 255 / 31
                    val b = (key and 31) * 255 / 31
                    var bestI = 0
                    var bestD = Int.MAX_VALUE
                    for (ci in 0 until palLen) {
                        val dr = r - (palette[ci][0].toInt() and 0xFF)
                        val dg = g - (palette[ci][1].toInt() and 0xFF)
                        val db = b - (palette[ci][2].toInt() and 0xFF)
                        val d = dr * dr + dg * dg + db * db
                        if (d < bestD) { bestD = d; bestI = ci; if (d == 0) break }
                    }
                    mapped = bestI
                    lut[key] = mapped
                }
                indices[pi] = mapped.toByte()
                pi++; bi += 4
            }
            out.write(byteArrayOf(0x21, 0xF9.toByte(), 0x04, 0x04))
            u16le(delayCs)
            out.write(0x00); out.write(0x00)
            out.write(0x2C); u16le(0); u16le(0); u16le(width); u16le(height); out.write(0x00)
            lzwEncodeFrame(indices, out)
            if (out.size() > MAX_GIF_OUTPUT_BYTES) error("GIF 输出体积超过 32 MB 安全上限")
        }
        out.write(0x3B)
        out.toByteArray()
    }

    private fun lzwEncodeFrame(indices: ByteArray, out: ByteArrayOutputStream) {
        val minCodeSize = 8
        out.write(minCodeSize)
        val clearCode = 1 shl minCodeSize
        val eoiCode = clearCode + 1
        var nextCode = eoiCode + 1
        var codeSize = minCodeSize + 1

        val subBlock = ByteArray(255)
        var subLen = 0
        var bitBuf = 0
        var bitCount = 0

        fun flushSub() {
            if (subLen > 0) {
                out.write(subLen)
                out.write(subBlock, 0, subLen)
                subLen = 0
            }
        }
        fun emitCode(code: Int) {
            bitBuf = bitBuf or (code shl bitCount)
            bitCount += codeSize
            while (bitCount >= 8) {
                subBlock[subLen++] = (bitBuf and 0xFF).toByte()
                if (subLen == 255) flushSub()
                bitBuf = bitBuf ushr 8
                bitCount -= 8
            }
        }

        val tableSize = 8192
        val keys = IntArray(tableSize) { -1 }
        val vals = IntArray(tableSize)

        emitCode(clearCode)
        if (indices.isEmpty()) {
            emitCode(eoiCode)
            if (bitCount > 0) {
                subBlock[subLen++] = (bitBuf and 0xFF).toByte()
            }
            flushSub()
            out.write(0x00)
            return
        }

        var prefix = indices[0].toInt() and 0xFF
        for (i in 1 until indices.size) {
            val k = indices[i].toInt() and 0xFF
            val key = (prefix shl 8) or k
            var slot = ((key * 2654435761L).toInt() ushr 19) and (tableSize - 1)
            var found = -1
            while (keys[slot] != -1) {
                if (keys[slot] == key) {
                    found = vals[slot]
                    break
                }
                slot = (slot + 1) and (tableSize - 1)
            }
            if (found >= 0) {
                prefix = found
            } else {
                emitCode(prefix)
                if (nextCode < 4096) {
                    keys[slot] = key
                    vals[slot] = nextCode
                    if (nextCode == (1 shl codeSize) && codeSize < 12) codeSize++
                    nextCode++
                } else {
                    emitCode(clearCode)
                    keys.fill(-1)
                    nextCode = eoiCode + 1
                    codeSize = minCodeSize + 1
                }
                prefix = k
            }
        }
        emitCode(prefix)
        emitCode(eoiCode)
        if (bitCount > 0) {
            subBlock[subLen++] = (bitBuf and 0xFF).toByte()
            if (subLen == 255) flushSub()
        }
        flushSub()
        out.write(0x00)
    }
}

// ============================================================================
// 11. Scroll Long-Screenshot Overlap Detector (NCC+SAD + Sticky Header/Footer)
// ============================================================================
object ScrollStitchCore {
    const val STATUS_STATIC = 0
    const val STATUS_MATCHED = 1
    const val STATUS_BLANK = 2
    const val STATUS_ROLLED_BACK = 3
    const val STATUS_UNMATCHED = 4
    private const val SIG_COLS = 64

    data class ScrollMatchResult(
        val statusCode: Int,
        val deltaY: Int,
        val stickyHeaderPx: Int,
        val stickyFooterPx: Int,
        val confidence: Float
    )

    private fun buildRowSigs(rgba: ByteArray, w: Int, h: Int): Array<FloatArray> {
        return Array(h) { y ->
            val rowOff = y * w * 4
            FloatArray(SIG_COLS) { c ->
                val x = (c * w) / SIG_COLS
                val idx = rowOff + x * 4
                0.299f * (rgba[idx].toInt() and 0xFF) +
                    0.587f * (rgba[idx + 1].toInt() and 0xFF) +
                    0.114f * (rgba[idx + 2].toInt() and 0xFF)
            }
        }
    }

    private fun sigVariance(sigs: Array<FloatArray>): Float {
        val total = sigs.size * SIG_COLS.toDouble()
        if (total == 0.0) return 0f
        var sum = 0.0; var sumSq = 0.0
        for (row in sigs) for (v in row) { sum += v; sumSq += v * v }
        val mean = sum / total
        return max(0.0, sumSq / total - mean * mean).toFloat()
    }

    private fun rowSad(a: FloatArray, b: FloatArray): Float {
        var s = 0f
        for (i in 0 until SIG_COLS) s += abs(a[i] - b[i])
        return s / SIG_COLS
    }

    private fun searchShift(prev: Array<FloatArray>, curr: Array<FloatArray>, top: Int, bottom: Int, minDy: Int, maxDy: Int, down: Boolean): Pair<Int, Float> {
        val activeH = bottom - top
        var bestDy = 0
        var bestScore = -1f
        val step = if (activeH > 400) 2 else 1
        var dy = minDy
        while (dy <= maxDy) {
            val overlap = activeH - dy
            if (overlap < 16) break
            var sadSum = 0f
            var samples = 0
            var dot = 0.0; var nA = 0.0; var nB = 0.0; var mA = 0.0; var mB = 0.0
            val rStep = max(1, overlap / 48)
            var r = 0
            while (r < overlap) {
                val pRow = prev[top + if (down) r + dy else r]
                val cRow = curr[top + if (down) r else r + dy]
                sadSum += rowSad(pRow, cRow)
                for (k in 0 until SIG_COLS step 4) { mA += pRow[k]; mB += cRow[k] }
                samples++
                r += rStep
            }
            if (samples == 0) { dy += step; continue }
            val cnt = samples * (SIG_COLS / 4)
            mA /= cnt; mB /= cnt
            r = 0
            while (r < overlap) {
                val pRow = prev[top + if (down) r + dy else r]
                val cRow = curr[top + if (down) r else r + dy]
                for (k in 0 until SIG_COLS step 4) {
                    val da = pRow[k] - mA; val db = cRow[k] - mB
                    dot += da * db; nA += da * da; nB += db * db
                }
                r += rStep
            }
            val sadScore = (1f - (sadSum / samples) / 60f).coerceIn(0f, 1f)
            val ncc = if (nA > 1e-3 && nB > 1e-3) (dot / sqrt(nA * nB)).toFloat().coerceIn(-1f, 1f) else 0f
            val score = 0.55f * sadScore + 0.45f * max(0f, ncc)
            if (score > bestScore) { bestScore = score; bestDy = dy }
            dy += step
        }
        return bestDy to bestScore
    }

    fun analyzeScrollFrame(prevRgba: ByteArray, currRgba: ByteArray, width: Int, height: Int, minDeltaPx: Int = 8): ScrollMatchResult {
        val expected = width * height * 4
        if (width < 16 || height < 32 || prevRgba.size < expected || currRgba.size < expected) {
            return ScrollMatchResult(STATUS_UNMATCHED, 0, 0, 0, 0f)
        }
        val pSig = buildRowSigs(prevRgba, width, height)
        val cSig = buildRowSigs(currRgba, width, height)
        if (sigVariance(pSig) < 12f || sigVariance(cSig) < 12f) {
            return ScrollMatchResult(STATUS_BLANK, 0, 0, 0, 0f)
        }
        val rowDiffs = FloatArray(height) { rowSad(pSig[it], cSig[it]) }
        if (rowDiffs.average() < 1.2) return ScrollMatchResult(STATUS_STATIC, 0, 0, 0, 1f)
        var sh = 0; val maxH = (height * 30) / 100
        while (sh < maxH && rowDiffs[sh] < 1.5f) sh++
        if (sh < 8) sh = 0
        var sf = 0; val maxF = (height * 25) / 100
        while (sf < maxF && rowDiffs[height - 1 - sf] < 1.5f) sf++
        if (sf < 8) sf = 0
        val bottom = height - sf
        if (bottom <= sh + 24) return ScrollMatchResult(STATUS_STATIC, 0, sh, sf, 0f)
        val activeH = bottom - sh
        val minDy = minDeltaPx.coerceIn(4, max(4, activeH / 2))
        val maxDy = max(minDy + 1, (activeH * 82) / 100)
        val (downDy, downScore) = searchShift(pSig, cSig, sh, bottom, minDy, maxDy, true)
        val (_, upScore) = searchShift(pSig, cSig, sh, bottom, minDy, maxDy, false)
        if (upScore >= 0.82f && upScore > downScore + 0.05f) {
            return ScrollMatchResult(STATUS_ROLLED_BACK, 0, sh, sf, upScore)
        }
        if (downDy >= minDy && downScore >= 0.78f) {
            return ScrollMatchResult(STATUS_MATCHED, downDy, sh, sf, downScore)
        }
        return ScrollMatchResult(STATUS_UNMATCHED, 0, sh, sf, downScore)
    }

    fun composeScrollRgba(
        frames: List<Pair<ByteArray, Int>>,
        width: Int,
        frameHeight: Int,
        stickyHeaderPx: Int,
        stickyFooterPx: Int,
        maxHeightPx: Int = 16_000
    ): Result<Triple<ByteArray, Int, Int>> = runCatching {
        if (frames.isEmpty() || width <= 0 || frameHeight <= 0) error("没有可拼接的帧数据")
        val rowBytes = width * 4
        val frameBytes = rowBytes * frameHeight
        val sh = min(stickyHeaderPx, frameHeight / 3)
        val sf = min(stickyFooterPx, frameHeight / 4)
        val contentEnd = frameHeight - sf
        if (contentEnd <= sh) error("有效滚动内容高度不足")
        val out = ByteArrayOutputStream()
        val baseRows = min(contentEnd, maxHeightPx)
        out.write(frames[0].first, 0, baseRows * rowBytes)
        var curH = baseRows
        for (i in 1 until frames.size) {
            val (rgba, rawDy) = frames[i]
            val dy = min(rawDy, contentEnd - sh)
            if (dy <= 0) continue
            val avail = (maxHeightPx - sf - curH).coerceAtLeast(0)
            val take = min(dy, avail)
            if (take <= 0) break
            val srcStart = contentEnd - dy
            out.write(rgba, srcStart * rowBytes, take * rowBytes)
            curH += take
        }
        if (sf > 0 && curH < maxHeightPx) {
            val takeSf = min(sf, maxHeightPx - curH)
            val last = frames.last().first
            out.write(last, (frameHeight - takeSf) * rowBytes, takeSf * rowBytes)
            curH += takeSf
        }
        Triple(out.toByteArray(), width, curH)
    }
}

// ============================================================================
// 12. Personal Cloud Image Host Core (AWS SigV4, WebDAV MKCOL/PUT, Link Formatter)
// ============================================================================
object CloudUploadCore {
    data class CloudPreset(
        val id: String,
        val name: String,
        val provider: ImageUploadProvider,
        val endpointHint: String,
        val defaultRegion: String = "auto",
        val defaultPathPrefix: String = "PinShot",
        val defaultPathStyle: Boolean = true
    )

    val PRESETS: List<CloudPreset> = listOf(
        CloudPreset("synology_nas", "群晖 Synology NAS", ImageUploadProvider.WEBDAV, "https://nas.example.com:5006"),
        CloudPreset("fnos_nas", "飞牛 fnOS NAS", ImageUploadProvider.WEBDAV, "http://192.168.1.100:5005"),
        CloudPreset("qnap_nas", "威联通 QNAP NAS", ImageUploadProvider.WEBDAV, "https://192.168.1.100:8081/Public"),
        CloudPreset("jianguoyun", "坚果云 WebDAV", ImageUploadProvider.WEBDAV, "https://dav.jianguoyun.com/dav"),
        CloudPreset("nextcloud", "Nextcloud / OwnCloud", ImageUploadProvider.WEBDAV, "https://cloud.example.com/remote.php/dav/files/user"),
        CloudPreset("aliyun_oss", "阿里云 OSS (S3)", ImageUploadProvider.S3_COMPATIBLE, "https://oss-cn-hangzhou.aliyuncs.com", "cn-hangzhou", "PinShot", false),
        CloudPreset("tencent_cos", "腾讯云 COS (S3)", ImageUploadProvider.S3_COMPATIBLE, "https://cos.ap-shanghai.myqcloud.com", "ap-shanghai", "PinShot", false),
        CloudPreset("cloudflare_r2", "Cloudflare R2", ImageUploadProvider.S3_COMPATIBLE, "https://<account>.r2.cloudflarestorage.com", "auto", "PinShot", true),
        CloudPreset("minio", "MinIO 私有对象存储", ImageUploadProvider.S3_COMPATIBLE, "https://minio.example.com", "us-east-1", "PinShot", true),
        CloudPreset("custom_http", "自定义 HTTP 图床", ImageUploadProvider.CUSTOM_HTTP, "https://img.example.com/api/upload")
    )

    data class S3SignedRequest(
        val url: String,
        val host: String,
        val authorization: String,
        val amzDate: String,
        val payloadHash: String
    )

    fun sha256Hex(data: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(data).joinToString("") { "%02x".format(it) }

    fun hmacSha256(key: ByteArray, data: ByteArray): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        return mac.doFinal(data)
    }

    private fun percentEncode(seg: String): String = buildString {
        for (b in seg.toByteArray(StandardCharsets.UTF_8)) {
            val ub = b.toInt() and 0xFF
            val c = ub.toChar()
            if (c in 'A'..'Z' || c in 'a'..'z' || c in '0'..'9' || c in "-_.~") {
                append(c)
            } else {
                append(String.format(Locale.ROOT, "%%%02X", ub))
            }
        }
    }

    fun normalizeObjectKey(prefix: String, fileName: String): String {
        val segs = (prefix.split('/', '\\') + fileName.split('/', '\\'))
            .map { it.filter { c -> !c.isISOControl() }.trim() }
            .filter { it.isNotEmpty() && it != "." && it != ".." }
        return if (segs.isEmpty()) "pinshot_image.png" else segs.joinToString("/")
    }

    private fun parseEndpoint(endpoint: String): Triple<String, String, List<String>> {
        val t = endpoint.trim()
        val idx = t.indexOf("://")
        if (idx <= 0) error("图床服务地址必须以 https:// 或 http:// 开头")
        val scheme = t.substring(0, idx).lowercase(Locale.ROOT)
        if (scheme != "http" && scheme != "https") error("仅支持 http:// 或 https:// 地址")
        val rest = t.substring(idx + 3)
        if (rest.contains('?') || rest.contains('#')) error("服务地址不能包含查询参数或片段")
        val slash = rest.indexOf('/')
        val rawAuth = (if (slash >= 0) rest.substring(0, slash) else rest).trim().lowercase(Locale.ROOT)
        if (rawAuth.isEmpty() || rawAuth.startsWith(':') || rawAuth.contains('@') || rawAuth.any { it.isWhitespace() }) {
            error("服务地址主机名格式无效")
        }
        val auth = when (scheme) {
            "https" -> rawAuth.removeSuffix(":443")
            "http" -> rawAuth.removeSuffix(":80")
            else -> rawAuth
        }
        val pathPart = if (slash >= 0) rest.substring(slash) else ""
        val segs = pathPart.split('/', '\\').map { it.trim() }.filter { it.isNotEmpty() && it != "." && it != ".." }
        return Triple(scheme, auth, segs)
    }

    fun signS3PutRequest(
        endpoint: String,
        bucket: String,
        objectKey: String,
        region: String,
        accessKey: String,
        secretKey: String,
        payloadSha256Hex: String,
        amzDate: String,
        pathStyle: Boolean = true,
        method: String = "PUT"
    ): Result<S3SignedRequest> = runCatching {
        val (scheme, authority, baseSegs) = parseEndpoint(endpoint)
        val bkt = bucket.trim()
        if (bkt.isEmpty() || bkt.contains('/') || bkt.contains("..")) error("S3 存储桶名称无效")
        if (accessKey.isBlank() || secretKey.isBlank()) error("请填写完整的 Access Key 与 Secret Key")
        val dt = amzDate.trim()
        if (dt.length != 16 || dt[8] != 'T' || dt[15] != 'Z') error("amzDate 格式必须为 YYYYMMDDTHHMMSSZ")
        val dateStamp = dt.substring(0, 8)
        val reg = region.trim().ifEmpty { "auto" }
        val payloadHash = if (payloadSha256Hex.equals("UNSIGNED-PAYLOAD", true)) "UNSIGNED-PAYLOAD" else payloadSha256Hex.lowercase(Locale.ROOT)
        val normKey = normalizeObjectKey("", objectKey)
        val segs = baseSegs.toMutableList()
        val host = if (pathStyle) {
            segs.add(bkt)
            authority
        } else {
            "${bkt.lowercase(Locale.ROOT)}.$authority"
        }
        normKey.split('/').filter { it.isNotEmpty() }.forEach { segs.add(it) }
        val canonicalUri = "/" + segs.joinToString("/") { percentEncode(it) }
        val url = "$scheme://$host$canonicalUri"
        val signedHeaders = "host;x-amz-content-sha256;x-amz-date"
        val canonicalHeaders = "host:$host\nx-amz-content-sha256:$payloadHash\nx-amz-date:$dt\n"
        val canonicalRequest = "${method.uppercase(Locale.ROOT)}\n$canonicalUri\n\n$canonicalHeaders\n$signedHeaders\n$payloadHash"
        val scope = "$dateStamp/$reg/s3/aws4_request"
        val stringToSign = "AWS4-HMAC-SHA256\n$dt\n$scope\n${sha256Hex(canonicalRequest.toByteArray(StandardCharsets.UTF_8))}"
        val kDate = hmacSha256("AWS4${secretKey.trim()}".toByteArray(StandardCharsets.UTF_8), dateStamp.toByteArray(StandardCharsets.UTF_8))
        val kReg = hmacSha256(kDate, reg.toByteArray(StandardCharsets.UTF_8))
        val kSvc = hmacSha256(kReg, "s3".toByteArray(StandardCharsets.UTF_8))
        val kSign = hmacSha256(kSvc, "aws4_request".toByteArray(StandardCharsets.UTF_8))
        val sig = hmacSha256(kSign, stringToSign.toByteArray(StandardCharsets.UTF_8)).joinToString("") { "%02x".format(it) }
        S3SignedRequest(
            url = url,
            host = host,
            authorization = "AWS4-HMAC-SHA256 Credential=${accessKey.trim()}/$scope, SignedHeaders=$signedHeaders, Signature=$sig",
            amzDate = dt,
            payloadHash = payloadHash
        )
    }

    fun buildWebDavPutUrl(endpoint: String, pathPrefix: String, fileName: String): Result<String> = runCatching {
        val (scheme, auth, baseSegs) = parseEndpoint(endpoint)
        val key = normalizeObjectKey(pathPrefix, fileName)
        val segs = baseSegs + key.split('/').filter { it.isNotEmpty() }
        "$scheme://$auth/${segs.joinToString("/") { percentEncode(it) }}"
    }

    fun buildWebDavMkcolUrls(endpoint: String, pathPrefix: String): List<String> {
        val parsed = runCatching { parseEndpoint(endpoint) }.getOrNull() ?: return emptyList()
        val (scheme, auth, baseSegs) = parsed
        val prefixSegs = pathPrefix.split('/', '\\').map { it.trim() }.filter { it.isNotEmpty() && it != "." && it != ".." }
        val out = mutableListOf<String>()
        val cur = baseSegs.toMutableList()
        for (p in prefixSegs) {
            cur.add(p)
            out.add("$scheme://$auth/${cur.joinToString("/") { percentEncode(it) }}/")
        }
        return out
    }

    fun formatUploadedLink(url: String, altTitle: String, format: UploadLinkFormat): String {
        val safeAlt = altTitle.ifBlank { "PinShot" }.replace("[", "").replace("]", "").replace("\"", "")
        return when (format) {
            UploadLinkFormat.MARKDOWN -> "![$safeAlt]($url)"
            UploadLinkFormat.HTML -> "<img src=\"$url\" alt=\"$safeAlt\" />"
            UploadLinkFormat.URL -> url
        }
    }

    fun extractJsonDotPath(jsonText: String, dotPath: String): String? {
        val root = runCatching { JSONObject(jsonText) }.getOrNull() ?: return null
        var cur: Any? = root
        for (part in dotPath.split('.').filter { it.isNotBlank() }) {
            cur = when (cur) {
                is JSONObject -> cur.opt(part)
                is JSONArray -> part.toIntOrNull()?.let { cur.opt(it) }
                else -> null
            }
            if (cur == null) return null
        }
        return cur?.toString()?.takeIf { it.isNotBlank() }
    }

    fun currentAmzDate(nowMs: Long = System.currentTimeMillis()): String {
        val sdf = SimpleDateFormat("yyyyMMdd'T'HHmmss'Z'", Locale.ROOT)
        sdf.timeZone = TimeZone.getTimeZone("UTC")
        return sdf.format(Date(nowMs))
    }
}
