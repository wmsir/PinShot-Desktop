package cn.fwpt.pinshot.mobile.core

import java.util.Locale
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.roundToLong

data class BilingualSubtitleCue(
    val id: String,
    val startMs: Long,
    val endMs: Long,
    val primaryText: String,
    val secondaryText: String = "",
    val source: String = "external",
    val assStyle: String = ""
)

data class SubtitleWordToken(
    val text: String,
    val clickable: Boolean,
    val normalizedWord: String
)

data class OfflineWordEntry(
    val lemma: String,
    val phonetic: String,
    val pos: String,
    val meaningZh: String
)

data class WordLookupResult(
    val query: String,
    val lemma: String,
    val phonetic: String,
    val pos: String,
    val meaningZh: String,
    val found: Boolean,
    val source: String
)

data class VocabCardItem(
    val id: String,
    val word: String,
    val lemma: String,
    val phonetic: String,
    val pos: String,
    val meaningZh: String,
    val contextSentence: String,
    val contextTranslation: String,
    val mediaTitle: String,
    val timestampMs: Long,
    val createdAtMs: Long = System.currentTimeMillis(),
    val mastered: Boolean = false
)

enum class TouchGestureIntent {
    NONE,
    SEEK,
    BRIGHTNESS,
    VOLUME
}

data class AbLoopState(
    val enabled: Boolean = false,
    val startMs: Long = -1L,
    val endMs: Long = -1L,
    val shadowingPauseMs: Long = 0L,
    val repeatCount: Int = 0
)

object SubtitleStudyEngine {
    private val CJK_REGEX = Regex("""[\u4E00-\u9FFF\u3400-\u4DBF]""")
    private val ASS_OVERRIDE_REGEX = Regex("""\{[^}]*\}""")
    private val HTML_TAG_REGEX = Regex("""<[^>]+>""")
    private val LRC_DETECT_REGEX = Regex("""^\[\d{1,2}:\d{2}(?:\.\d{1,3})?\]""", RegexOption.MULTILINE)
    private val SRT_BLOCK_SPLIT_REGEX = Regex("""\n{2,}""")
    private val LRC_TAG_REGEX = Regex("""\[(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?\]""")
    private val WORD_TOKEN_REGEX = Regex("""([A-Za-z]+(?:['’\-][A-Za-z]+)*)|([^A-Za-z]+)""")

    private val OFFLINE_DICT: Map<String, OfflineWordEntry> = mapOf(
        "synchronize" to OfflineWordEntry("synchronize", "/ˈsɪŋkrənaɪz/", "v.", "同步；使同时发生"),
        "subtitle" to OfflineWordEntry("subtitle", "/ˈsʌbtaɪtl/", "n./v.", "字幕；副标题；为…加字幕"),
        "transcript" to OfflineWordEntry("transcript", "/ˈtrænskrɪpt/", "n.", "文字稿；成绩单；转录本"),
        "transcribe" to OfflineWordEntry("transcribe", "/trænˈskraɪb/", "v.", "转录；把语音写成文字"),
        "algorithm" to OfflineWordEntry("algorithm", "/ˈælɡərɪðəm/", "n.", "算法；运算法则"),
        "architecture" to OfflineWordEntry("architecture", "/ˈɑːrkɪtektʃər/", "n.", "架构；体系结构；建筑学"),
        "latency" to OfflineWordEntry("latency", "/ˈleɪtənsi/", "n.", "延迟；潜伏期"),
        "bandwidth" to OfflineWordEntry("bandwidth", "/ˈbændwɪdθ/", "n.", "带宽；频宽"),
        "fidelity" to OfflineWordEntry("fidelity", "/fɪˈdeləti/", "n.", "保真度；精确度；忠诚"),
        "inference" to OfflineWordEntry("inference", "/ˈɪnfərəns/", "n.", "推理；推断；AI 模型推理"),
        "quantize" to OfflineWordEntry("quantize", "/ˈkwɑːntaɪz/", "v.", "量化；模型参数压缩量化"),
        "context" to OfflineWordEntry("context", "/ˈkɑːntekst/", "n.", "上下文；语境；背景"),
        "nuance" to OfflineWordEntry("nuance", "/ˈnuːɑːns/", "n.", "细微差别；微妙含义"),
        "articulate" to OfflineWordEntry("articulate", "/ɑːrˈtɪkjuleɪt/", "v./adj.", "清晰表达；口齿伶俐的"),
        "comprehension" to OfflineWordEntry("comprehension", "/ˌkɑːmprɪˈhenʃn/", "n.", "理解力；听力理解"),
        "pronunciation" to OfflineWordEntry("pronunciation", "/prəˌnʌnsiˈeɪʃn/", "n.", "发音；读音"),
        "vocabulary" to OfflineWordEntry("vocabulary", "/vəˈkæbjəleri/", "n.", "词汇；生词表"),
        "idiom" to OfflineWordEntry("idiom", "/ˈɪdiəm/", "n.", "习语；成语；习惯表达"),
        "metaphor" to OfflineWordEntry("metaphor", "/ˈmetəfər/", "n.", "隐喻；暗喻"),
        "paradigm" to OfflineWordEntry("paradigm", "/ˈpærədaɪm/", "n.", "范式；典范；思维模式"),
        "resilient" to OfflineWordEntry("resilient", "/rɪˈzɪliənt/", "adj.", "有弹性的；适应力强的；高容错的"),
        "ambiguous" to OfflineWordEntry("ambiguous", "/æmˈbɪɡjuəs/", "adj.", "模棱两可的；含糊不清的"),
        "inevitable" to OfflineWordEntry("inevitable", "/ɪnˈevɪtəbl/", "adj.", "不可避免的；必然发生的"),
        "ubiquitous" to OfflineWordEntry("ubiquitous", "/juːˈbɪkwɪtəs/", "adj.", "无处不在的；随处可见的"),
        "pragmatic" to OfflineWordEntry("pragmatic", "/præɡˈmætɪk/", "adj.", "务实的；实用主义的"),
        "coherent" to OfflineWordEntry("coherent", "/koʊˈhɪrənt/", "adj.", "连贯的；有条理的"),
        "profound" to OfflineWordEntry("profound", "/prəˈfaʊnd/", "adj.", "深刻的；深远的"),
        "catalyst" to OfflineWordEntry("catalyst", "/ˈkætəlɪst/", "n.", "催化剂；促成因素"),
        "momentum" to OfflineWordEntry("momentum", "/moʊˈmentəm/", "n.", "势头；动量；推动力"),
        "hypothesis" to OfflineWordEntry("hypothesis", "/haɪˈpɑːθəsɪs/", "n.", "假设；假说"),
        "empirical" to OfflineWordEntry("empirical", "/ɪmˈpɪrɪkl/", "adj.", "基于实验或经验的；实证的"),
        "gradient" to OfflineWordEntry("gradient", "/ˈɡreɪdiənt/", "n.", "梯度；渐变；坡度"),
        "optimize" to OfflineWordEntry("optimize", "/ˈɑːptɪmaɪz/", "v.", "优化；使最优化"),
        "iterate" to OfflineWordEntry("iterate", "/ˈɪtəreɪt/", "v.", "迭代；反复改进"),
        "scalable" to OfflineWordEntry("scalable", "/ˈskeɪləbl/", "adj.", "可扩展的；可伸缩的"),
        "concurrent" to OfflineWordEntry("concurrent", "/kənˈkɜːrənt/", "adj.", "并发的；同时发生的"),
        "deterministic" to OfflineWordEntry("deterministic", "/dɪˌtɜːrmɪˈnɪstɪk/", "adj.", "确定性的"),
        "benchmark" to OfflineWordEntry("benchmark", "/ˈbentʃmɑːrk/", "n./v.", "基准测试；标杆"),
        "codec" to OfflineWordEntry("codec", "/ˈkoʊdek/", "n.", "编解码器"),
        "container" to OfflineWordEntry("container", "/kənˈteɪnər/", "n.", "容器格式；封装格式"),
        "bitrate" to OfflineWordEntry("bitrate", "/ˈbɪtreɪt/", "n.", "码率；比特率"),
        "resolution" to OfflineWordEntry("resolution", "/ˌrezəˈluːʃn/", "n.", "分辨率；决心；解决方案"),
        "contrast" to OfflineWordEntry("contrast", "/ˈkɑːntræst/", "n./v.", "对比度；对照"),
        "saturation" to OfflineWordEntry("saturation", "/ˌsætʃəˈreɪʃn/", "n.", "饱和度"),
        "sharpen" to OfflineWordEntry("sharpen", "/ˈʃɑːrpən/", "v.", "锐化；使清晰"),
        "denoise" to OfflineWordEntry("denoise", "/diːˈnɔɪz/", "v.", "降噪；去噪"),
        "immerse" to OfflineWordEntry("immerse", "/ɪˈmɜːrs/", "v.", "沉浸；使专心于"),
        "persist" to OfflineWordEntry("persist", "/pərˈsɪst/", "v.", "持久化；坚持"),
        "authenticate" to OfflineWordEntry("authenticate", "/ɔːˈθentɪkeɪt/", "v.", "身份验证；鉴权"),
        "encrypt" to OfflineWordEntry("encrypt", "/ɪnˈkrɪpt/", "v.", "加密"),
        "protocol" to OfflineWordEntry("protocol", "/ˈproʊtəkɑːl/", "n.", "通信协议；规范"),
        "stream" to OfflineWordEntry("stream", "/striːm/", "n./v.", "流媒体；串流播放"),
        "buffer" to OfflineWordEntry("buffer", "/ˈbʌfər/", "n./v.", "缓冲；缓冲区"),
        "render" to OfflineWordEntry("render", "/ˈrendər/", "v.", "渲染；呈现"),
        "frame" to OfflineWordEntry("frame", "/freɪm/", "n.", "视频帧；画面帧"),
        "audio" to OfflineWordEntry("audio", "/ˈɔːdioʊ/", "n.", "音频；声音"),
        "video" to OfflineWordEntry("video", "/ˈvɪdioʊ/", "n.", "视频；影像"),
        "cinema" to OfflineWordEntry("cinema", "/ˈsɪnəmə/", "n.", "影院；电影艺术"),
        "episode" to OfflineWordEntry("episode", "/ˈepɪsoʊd/", "n.", "一集；插曲"),
        "season" to OfflineWordEntry("season", "/ˈsiːzn/", "n.", "季；剧集季"),
        "shadow" to OfflineWordEntry("shadow", "/ˈʃædoʊ/", "v./n.", "影子跟读；阴影"),
        "repeat" to OfflineWordEntry("repeat", "/rɪˈpiːt/", "v.", "复读；重复"),
        "review" to OfflineWordEntry("review", "/rɪˈvjuː/", "v./n.", "复习；回顾"),
        "master" to OfflineWordEntry("master", "/ˈmæstər/", "v./n.", "掌握；精通"),
        "fluent" to OfflineWordEntry("fluent", "/ˈfluːənt/", "adj.", "流利的；流畅的"),
        "accent" to OfflineWordEntry("accent", "/ˈæksent/", "n.", "口音；重音"),
        "dialogue" to OfflineWordEntry("dialogue", "/ˈdaɪəlɔːɡ/", "n.", "对话；台词"),
        "narrative" to OfflineWordEntry("narrative", "/ˈnærətɪv/", "n.", "叙事；故事线"),
        "perspective" to OfflineWordEntry("perspective", "/pərˈspektɪv/", "n.", "视角；观点"),
        "insight" to OfflineWordEntry("insight", "/ˈɪnsaɪt/", "n.", "洞察力；深刻见解"),
        "fundamental" to OfflineWordEntry("fundamental", "/ˌfʌndəˈmentl/", "adj.", "基础的；根本的"),
        "essential" to OfflineWordEntry("essential", "/ɪˈsenʃl/", "adj.", "必不可少的；核心的"),
        "significant" to OfflineWordEntry("significant", "/sɪɡˈnɪfɪkənt/", "adj.", "显著的；重要的"),
        "crucial" to OfflineWordEntry("crucial", "/ˈkruːʃl/", "adj.", "至关重要的；关键的"),
        "efficient" to OfflineWordEntry("efficient", "/ɪˈfɪʃnt/", "adj.", "高效的；有效率的"),
        "dynamic" to OfflineWordEntry("dynamic", "/daɪˈnæmɪk/", "adj.", "动态的；充满活力的"),
        "implement" to OfflineWordEntry("implement", "/ˈɪmplɪment/", "v.", "实现；贯彻执行"),
        "evaluate" to OfflineWordEntry("evaluate", "/ɪˈvæljueɪt/", "v.", "评估；评价"),
        "demonstrate" to OfflineWordEntry("demonstrate", "/ˈdemənstreɪt/", "v.", "演示；证明；展示"),
        "collaborate" to OfflineWordEntry("collaborate", "/kəˈlæbəreɪt/", "v.", "协作；合作"),
        "navigate" to OfflineWordEntry("navigate", "/ˈnævɪɡeɪt/", "v.", "导航；浏览；驾驭"),
        "leverage" to OfflineWordEntry("leverage", "/ˈlevərɪdʒ/", "v./n.", "充分利用；杠杆作用"),
        "transform" to OfflineWordEntry("transform", "/trænsˈfɔːrm/", "v.", "转变；改造"),
        "accelerate" to OfflineWordEntry("accelerate", "/əkˈseləreɪt/", "v.", "加速；促进"),
        "enhance" to OfflineWordEntry("enhance", "/ɪnˈhæns/", "v.", "增强；提升画质或效果")
    )

    private val IRREGULAR_LEMMAS: Map<String, String> = mapOf(
        "went" to "go",
        "gone" to "go",
        "saw" to "see",
        "seen" to "see",
        "took" to "take",
        "taken" to "take",
        "made" to "make",
        "thought" to "think",
        "understood" to "understand",
        "spoken" to "speak",
        "spoke" to "speak",
        "written" to "write",
        "wrote" to "write",
        "driven" to "drive",
        "drove" to "drive",
        "built" to "build",
        "taught" to "teach",
        "better" to "good",
        "best" to "good"
    )

    fun parseTimestampToMs(raw: String): Long {
        val cleaned = raw.trim().replace(',', '.')
        val parts = cleaned.split(':')
        fun safeSecondsMs(token: String): Long {
            val v = token.toDoubleOrNull() ?: return 0L
            if (!v.isFinite() || v < 0.0) return 0L
            return (min(v, 86_400.0) * 1000.0).roundToLong()
        }
        return when (parts.size) {
            3 -> {
                val h = (parts[0].toLongOrNull() ?: 0L).coerceIn(0L, 999L)
                val m = (parts[1].toLongOrNull() ?: 0L).coerceIn(0L, 5999L)
                ((h * 3600L + m * 60L) * 1000L) + safeSecondsMs(parts[2])
            }
            2 -> {
                val m = (parts[0].toLongOrNull() ?: 0L).coerceIn(0L, 5999L)
                (m * 60L * 1000L) + safeSecondsMs(parts[1])
            }
            else -> safeSecondsMs(cleaned)
        }
    }

    fun formatMsToSrtTimestamp(ms: Long): String {
        val safe = max(0L, ms)
        val hours = safe / 3_600_000L
        val minutes = (safe % 3_600_000L) / 60_000L
        val seconds = (safe % 60_000L) / 1000L
        val millis = safe % 1000L
        return String.format(Locale.ROOT, "%02d:%02d:%02d,%03d", hours, minutes, seconds, millis)
    }

    fun formatMsToClock(ms: Long): String {
        val totalSec = max(0L, ms / 1000L)
        val h = totalSec / 3600L
        val m = (totalSec % 3600L) / 60L
        val s = totalSec % 60L
        return if (h > 0) {
            String.format(Locale.ROOT, "%d:%02d:%02d", h, m, s)
        } else {
            String.format(Locale.ROOT, "%02d:%02d", m, s)
        }
    }

    fun splitBilingualLines(rawText: String): Pair<String, String> {
        val lines = rawText
            .replace("\r\n", "\n")
            .replace("\r", "\n")
            .replace("\\N", "\n")
            .replace("\\n", "\n")
            .replace(ASS_OVERRIDE_REGEX, "")
            .replace(HTML_TAG_REGEX, "")
            .split('\n')
            .map { it.trim() }
            .filter { it.isNotEmpty() }

        if (lines.isEmpty()) return "" to ""
        if (lines.size == 1) return lines[0] to ""

        val cjkLines = lines.filter { CJK_REGEX.containsMatchIn(it) }
        val nonCjkLines = lines.filter { !CJK_REGEX.containsMatchIn(it) }
        return if (nonCjkLines.isNotEmpty() && cjkLines.isNotEmpty()) {
            nonCjkLines.joinToString(" ") to cjkLines.joinToString(" ")
        } else {
            lines.first() to lines.drop(1).joinToString(" ")
        }
    }

    fun parseSubtitleText(content: String, formatHint: String = "srt"): List<BilingualSubtitleCue> {
        val text = content.removePrefix("\uFEFF")
        val ext = formatHint.lowercase(Locale.ROOT)
        return when {
            ext == "ass" || ext == "ssa" || "[Events]" in text -> parseAss(text)
            ext == "lrc" || LRC_DETECT_REGEX.containsMatchIn(text) -> parseLrc(text)
            else -> parseSrtOrVtt(text)
        }
    }

    private fun parseSrtOrVtt(text: String): List<BilingualSubtitleCue> {
        val blocks = text.replace("\r\n", "\n").replace("\r", "\n").split(SRT_BLOCK_SPLIT_REGEX)
        val result = mutableListOf<BilingualSubtitleCue>()
        var idx = 0
        for (block in blocks) {
            val lines = block.trim().split('\n').map { it.trim() }.filter { it.isNotEmpty() }
            if (lines.isEmpty()) continue
            val arrowIndex = lines.indexOfFirst { "-->" in it }
            if (arrowIndex < 0) continue
            val tsParts = lines[arrowIndex].split("-->")
            if (tsParts.size < 2) continue
            val startMs = parseTimestampToMs(tsParts[0].trim().substringBefore(' '))
            val endMs = parseTimestampToMs(tsParts[1].trim().substringBefore(' '))
            val body = lines.drop(arrowIndex + 1).joinToString("\n")
            val (primary, secondary) = splitBilingualLines(body)
            if (primary.isEmpty() && secondary.isEmpty()) continue
            idx++
            result.add(
                BilingualSubtitleCue(
                    id = "cue_$idx",
                    startMs = startMs,
                    endMs = max(endMs, startMs + 250L),
                    primaryText = primary,
                    secondaryText = secondary
                )
            )
        }
        return result.sortedBy { it.startMs }
    }

    private fun parseAss(text: String): List<BilingualSubtitleCue> {
        val result = mutableListOf<BilingualSubtitleCue>()
        var idx = 0
        for (line in text.replace("\r\n", "\n").split('\n')) {
            val trimmed = line.trim()
            if (!trimmed.startsWith("Dialogue:", ignoreCase = true)) continue
            val payload = trimmed.substringAfter(':').trim()
            val fields = payload.split(',', limit = 10)
            if (fields.size < 10) continue
            val startMs = parseTimestampToMs(fields[1])
            val endMs = parseTimestampToMs(fields[2])
            val style = fields[3].trim()
            val (primary, secondary) = splitBilingualLines(fields[9])
            if (primary.isEmpty() && secondary.isEmpty()) continue
            idx++
            result.add(
                BilingualSubtitleCue(
                    id = "ass_$idx",
                    startMs = startMs,
                    endMs = max(endMs, startMs + 250L),
                    primaryText = primary,
                    secondaryText = secondary,
                    assStyle = style
                )
            )
        }
        return result.sortedBy { it.startMs }
    }

    private fun parseLrc(text: String): List<BilingualSubtitleCue> {
        val rawEntries = mutableListOf<Pair<Long, String>>()
        for (line in text.replace("\r\n", "\n").split('\n')) {
            val matches = LRC_TAG_REGEX.findAll(line).toList()
            if (matches.isEmpty()) continue
            val lyric = line.replace(LRC_TAG_REGEX, "").trim()
            if (lyric.isEmpty()) continue
            for (m in matches) {
                val mins = m.groupValues[1].toLongOrNull() ?: 0L
                val secs = m.groupValues[2].toLongOrNull() ?: 0L
                val fracStr = m.groupValues[3]
                val ms = when (fracStr.length) {
                    1 -> (fracStr.toLongOrNull() ?: 0L) * 100L
                    2 -> (fracStr.toLongOrNull() ?: 0L) * 10L
                    3 -> fracStr.toLongOrNull() ?: 0L
                    else -> 0L
                }
                rawEntries.add((mins * 60_000L + secs * 1000L + ms) to lyric)
            }
        }
        rawEntries.sortBy { it.first }
        val result = mutableListOf<BilingualSubtitleCue>()
        for (i in rawEntries.indices) {
            val (startMs, lyric) = rawEntries[i]
            val nextStart = if (i + 1 < rawEntries.size) rawEntries[i + 1].first else startMs + 4000L
            val (primary, secondary) = splitBilingualLines(lyric)
            result.add(
                BilingualSubtitleCue(
                    id = "lrc_${i + 1}",
                    startMs = startMs,
                    endMs = max(startMs + 500L, nextStart),
                    primaryText = primary,
                    secondaryText = secondary
                )
            )
        }
        return result
    }

    fun mergeWhisperChunkCues(
        existing: List<BilingualSubtitleCue>,
        incoming: List<BilingualSubtitleCue>,
        chunkOffsetMs: Long
    ): List<BilingualSubtitleCue> {
        val merged = existing.toMutableList()
        for (cue in incoming) {
            val shifted = cue.copy(
                id = "wh_${merged.size + 1}_${cue.startMs + chunkOffsetMs}",
                startMs = cue.startMs + chunkOffsetMs,
                endMs = cue.endMs + chunkOffsetMs,
                source = "whisper"
            )
            val duplicate = merged.any {
                abs(it.startMs - shifted.startMs) < 350L &&
                    it.primaryText.equals(shifted.primaryText, ignoreCase = true)
            }
            if (!duplicate && shifted.primaryText.isNotBlank()) {
                merged.add(shifted)
            }
        }
        return merged.sortedBy { it.startMs }
    }

    fun findActiveCueAtMs(
        cues: List<BilingualSubtitleCue>,
        positionMs: Long,
        offsetMs: Long = 0L
    ): BilingualSubtitleCue? {
        if (cues.isEmpty()) return null
        val target = positionMs - offsetMs
        // Binary search for rightmost cue with startMs <= target
        var lo = 0
        var hi = cues.size - 1
        var rightmost = -1
        while (lo <= hi) {
            val mid = (lo + hi) ushr 1
            if (cues[mid].startMs <= target) {
                rightmost = mid
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }
        if (rightmost < 0) return null
        // Scan backwards across up to 32 overlapping cues to find an active cue
        val minIdx = max(0, rightmost - 32)
        for (i in rightmost downTo minIdx) {
            val cue = cues[i]
            if (target in cue.startMs..cue.endMs) {
                return cue
            }
        }
        return null
    }

    fun tokenizeSubtitleSentence(sentence: String): List<SubtitleWordToken> {
        val tokens = mutableListOf<SubtitleWordToken>()
        for (m in WORD_TOKEN_REGEX.findAll(sentence)) {
            val wordGroup = m.groups[1]?.value
            if (wordGroup != null) {
                tokens.add(
                    SubtitleWordToken(
                        text = wordGroup,
                        clickable = wordGroup.length >= 2,
                        normalizedWord = wordGroup.lowercase(Locale.ROOT)
                    )
                )
            } else {
                tokens.add(SubtitleWordToken(text = m.value, clickable = false, normalizedWord = ""))
            }
        }
        return tokens
    }

    fun lemmatizeWord(rawWord: String): String {
        val w = rawWord.trim().lowercase(Locale.ROOT).trim('\'', '"', '.', ',', '!', '?', ';', ':')
        if (w.isEmpty()) return ""
        IRREGULAR_LEMMAS[w]?.let { return it }
        if (OFFLINE_DICT.containsKey(w)) return w

        val candidates = mutableListOf<String>()
        if (w.endsWith("ies") && w.length > 4) candidates.add(w.dropLast(3) + "y")
        if (w.endsWith("ied") && w.length > 4) candidates.add(w.dropLast(3) + "y")
        if (w.endsWith("ing") && w.length > 5) {
            val stem = w.dropLast(3)
            candidates.add(stem)
            candidates.add(stem + "e")
            if (stem.length >= 2 && stem.last() == stem[stem.length - 2]) {
                candidates.add(stem.dropLast(1))
            }
        }
        if (w.endsWith("ed") && w.length > 4) {
            val stem = w.dropLast(2)
            candidates.add(stem)
            candidates.add(stem + "e")
            if (stem.length >= 2 && stem.last() == stem[stem.length - 2]) {
                candidates.add(stem.dropLast(1))
            }
        }
        if (w.endsWith("es") && w.length > 4) candidates.add(w.dropLast(2))
        if (w.endsWith("s") && !w.endsWith("ss") && w.length > 3) candidates.add(w.dropLast(1))

        for (c in candidates) {
            if (OFFLINE_DICT.containsKey(c)) return c
        }
        return candidates.firstOrNull() ?: w
    }

    fun lookupWordOffline(rawWord: String): WordLookupResult {
        val clean = rawWord.trim().trim('\'', '"', '.', ',', '!', '?', ';', ':')
        val lower = clean.lowercase(Locale.ROOT)
        val lemma = lemmatizeWord(lower)
        val hit = OFFLINE_DICT[lower] ?: OFFLINE_DICT[lemma]
        return if (hit != null) {
            WordLookupResult(
                query = clean,
                lemma = hit.lemma,
                phonetic = hit.phonetic,
                pos = hit.pos,
                meaningZh = hit.meaningZh,
                found = true,
                source = "offline_dict"
            )
        } else {
            WordLookupResult(
                query = clean,
                lemma = lemma,
                phonetic = "",
                pos = "word",
                meaningZh = "本地词库未收录该生词，可点击「AI 语境释义」或直接加入精听生词本",
                found = false,
                source = "offline_fallback"
            )
        }
    }

    fun clampPlaybackSpeed(speed: Float): Float {
        if (!speed.isFinite()) return 1.0f
        val clamped = max(0.1f, min(4.0f, speed))
        return (clamped * 20f).roundToInt() / 20f
    }

    fun stepFrameMs(currentMs: Long, durationMs: Long, fps: Double = 24.0, deltaFrames: Int): Long {
        val safeFps = if (fps in 1.0..240.0) fps else 24.0
        val frameMs = (1000.0 / safeFps).roundToLong()
        val next = currentMs + deltaFrames * frameMs
        val cap = max(0L, durationMs)
        return max(0L, min(cap, next))
    }

    fun classifyTouchGesture(deltaX: Float, deltaY: Float, startXRatio: Float): TouchGestureIntent {
        val ax = abs(deltaX)
        val ay = abs(deltaY)
        if (ax < 14f && ay < 14f) return TouchGestureIntent.NONE
        return if (ax > ay * 1.15f) {
            TouchGestureIntent.SEEK
        } else if (startXRatio < 0.5f) {
            TouchGestureIntent.BRIGHTNESS
        } else {
            TouchGestureIntent.VOLUME
        }
    }

    fun exportBilingualSrt(cues: List<BilingualSubtitleCue>): String {
        val sb = StringBuilder()
        cues.forEachIndexed { idx, cue ->
            sb.append(idx + 1).append('\n')
            sb.append(formatMsToSrtTimestamp(cue.startMs))
                .append(" --> ")
                .append(formatMsToSrtTimestamp(cue.endMs))
                .append('\n')
            sb.append(cue.primaryText).append('\n')
            if (cue.secondaryText.isNotBlank()) {
                sb.append(cue.secondaryText).append('\n')
            }
            sb.append('\n')
        }
        return sb.toString()
    }

    fun exportVocabToAnkiTsv(cards: List<VocabCardItem>): String {
        val sb = StringBuilder()
        for (c in cards) {
            val front = "${c.word} ${c.phonetic}".trim()
            val back = "${c.pos} ${c.meaningZh}<br><i>${c.contextSentence}</i><br>${c.contextTranslation}"
            sb.append(front.replace('\t', ' ').replace('\r', ' ').replace('\n', ' '))
                .append('\t')
                .append(back.replace('\t', ' ').replace('\r', ' ').replace('\n', ' '))
                .append('\t')
                .append("PinShot_Android_Study")
                .append('\n')
        }
        return sb.toString()
    }

    fun exportVocabToMarkdown(cards: List<VocabCardItem>): String {
        val sb = StringBuilder("# PinShot 精听生词本\n\n")
        for (c in cards) {
            sb.append("- **${c.word}** ${c.phonetic} `${c.pos}` — ${c.meaningZh}\n")
            if (c.contextSentence.isNotBlank()) {
                sb.append("  > ${c.contextSentence}\n")
            }
            if (c.contextTranslation.isNotBlank()) {
                sb.append("  > ${c.contextTranslation}\n")
            }
            sb.append("  - 来源：${c.mediaTitle} (${formatMsToClock(c.timestampMs)})\n\n")
        }
        return sb.toString()
    }
}
