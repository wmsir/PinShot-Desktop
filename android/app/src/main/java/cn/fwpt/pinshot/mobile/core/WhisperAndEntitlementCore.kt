package cn.fwpt.pinshot.mobile.core

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.TimeUnit

enum class ProFeatureKey(val wireName: String, val label: String, val isPro: Boolean) {
    UNIVERSAL_MEDIA_PLAYBACK("universal_media_playback", "全格式视频/音频播放与手势逐帧操控", false),
    AI_SUBTITLE_STUDY("ai_subtitle_study", "离线 AI 双语字幕、A-B 精听复读与生词本", true),
    MEDIA_POSTER_WALL("media_poster_wall", "云盘 / NAS 刮削海报墙（WebDAV/SMB/Emby/网盘）", true),
    PRO_VIDEO_ENHANCE("pro_video_enhance", "轻量画质增强与外挂字体深度渲染", true)
}

data class WhisperModelSpec(
    val id: String,
    val label: String,
    val fileName: String,
    val sizeMb: Int,
    val mirrorUrl: String,
    val officialUrl: String,
    val description: String
)

data class EntitlementSnapshot(
    val isPro: Boolean = false,
    val isTrialActive: Boolean = false,
    val trialDaysRemaining: Int = 0,
    val licenseCodeMasked: String = "",
    val tierLabel: String = "免费版"
)

object WhisperAndEntitlementCore {
    const val LICENSE_SERVER_URL = "https://fwpt.cn/pinshot-api"
    const val TRIAL_DURATION_MS = 7L * 24L * 3600L * 1000L

    val WHISPER_MODELS: List<WhisperModelSpec> = listOf(
        WhisperModelSpec(
            id = "tiny",
            label = "Tiny 极速版 (75 MB)",
            fileName = "ggml-tiny-q5_1.bin",
            sizeMb = 32,
            mirrorUrl = "https://hf-mirror.com/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin",
            officialUrl = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin",
            description = "移动端极速实时转录，低内存占用"
        ),
        WhisperModelSpec(
            id = "base",
            label = "Base 均衡版 (142 MB)",
            fileName = "ggml-base-q5_1.bin",
            sizeMb = 60,
            mirrorUrl = "https://hf-mirror.com/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin",
            officialUrl = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin",
            description = "网课与英文剧集推荐默认模型"
        ),
        WhisperModelSpec(
            id = "small",
            label = "Small 精听版 (190 MB)",
            fileName = "ggml-small-q5_1.bin",
            sizeMb = 190,
            mirrorUrl = "https://hf-mirror.com/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
            officialUrl = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
            description = "高准确率双语听力与学术讲座首选"
        ),
        WhisperModelSpec(
            id = "large-v3-turbo-q5_0",
            label = "Large-v3-Turbo Q5 旗舰版 (574 MB)",
            fileName = "ggml-large-v3-turbo-q5_0.bin",
            sizeMb = 574,
            mirrorUrl = "https://hf-mirror.com/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
            officialUrl = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
            description = "旗舰级多语种实时转录（中英日韩混合口音精准识别）"
        )
    )

    private val httpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(90, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()

    fun isFeatureUnlocked(feature: ProFeatureKey, entitlement: EntitlementSnapshot): Boolean {
        return !feature.isPro || entitlement.isPro || entitlement.isTrialActive
    }

    fun getInstalledModels(context: Context): Set<String> {
        val dir = File(context.filesDir, "whisper-models")
        if (!dir.exists()) return emptySet()
        return WHISPER_MODELS.filter { File(dir, it.fileName).let { f -> f.exists() && f.length() > 1024L } }
            .map { it.id }
            .toSet()
    }

    suspend fun downloadWhisperModel(
        context: Context,
        spec: WhisperModelSpec,
        onProgress: (Int) -> Unit
    ): Result<File> = withContext(Dispatchers.IO) {
        runCatching {
            val dir = File(context.filesDir, "whisper-models").apply { mkdirs() }
            val dest = File(dir, spec.fileName)
            val tmp = File(dir, "${spec.fileName}.part")
            val urls = listOf(spec.mirrorUrl, spec.officialUrl)
            var lastError: Throwable? = null
            for (url in urls) {
                try {
                    val req = Request.Builder().url(url).get().build()
                    httpClient.newCall(req).execute().use { resp ->
                        if (!resp.isSuccessful) error("HTTP ${resp.code}")
                        val body = resp.body ?: error("空响应体")
                        val total = body.contentLength().coerceAtLeast(1L)
                        body.byteStream().use { input ->
                            FileOutputStream(tmp).use { output ->
                                val buf = ByteArray(32 * 1024)
                                var downloaded = 0L
                                while (true) {
                                    val n = input.read(buf)
                                    if (n <= 0) break
                                    output.write(buf, 0, n)
                                    downloaded += n
                                    onProgress(((downloaded * 100L) / total).toInt().coerceIn(0, 100))
                                }
                            }
                        }
                    }
                    if (dest.exists()) dest.delete()
                    tmp.renameTo(dest)
                    return@runCatching dest
                } catch (t: Throwable) {
                    lastError = t
                    tmp.delete()
                }
            }
            throw lastError ?: IllegalStateException("模型下载失败")
        }
    }

    suspend fun transcribeViaWhisperBridge(
        bridgeUrl: String,
        mediaUri: String,
        title: String,
        modelId: String
    ): Result<List<BilingualSubtitleCue>> = withContext(Dispatchers.IO) {
        runCatching {
            val cleanUrl = bridgeUrl.trim()
            if (cleanUrl.isEmpty()) error("请先配置局域网 PinShot PC 或本机 Whisper 服务地址")
            val payload = JSONObject().apply {
                put("mediaUri", mediaUri)
                put("title", title)
                put("model", modelId)
                put("bilingual", true)
            }.toString()
            val req = Request.Builder()
                .url(cleanUrl)
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) error("Whisper 服务返回 HTTP ${resp.code}")
                val body = resp.body?.string() ?: ""
                parseWhisperBridgeResponse(body)
            }
        }
    }

    fun parseWhisperBridgeResponse(body: String): List<BilingualSubtitleCue> {
        val trimmed = body.trim()
        if (trimmed.startsWith("{")) {
            val json = JSONObject(trimmed)
            val segments = json.optJSONArray("transcription") ?: json.optJSONArray("segments")
            if (segments != null) {
                val cues = mutableListOf<BilingualSubtitleCue>()
                for (i in 0 until segments.length()) {
                    val seg = segments.optJSONObject(i) ?: continue
                    val startMs = seg.optLong("startMs", (seg.optDouble("start", 0.0) * 1000.0).toLong())
                    val endMs = seg.optLong("endMs", (seg.optDouble("end", 0.0) * 1000.0).toLong())
                    val text = seg.optString("text", "").trim()
                    val trans = seg.optString("translation", "").trim()
                    if (text.isNotEmpty()) {
                        cues.add(
                            BilingualSubtitleCue(
                                id = "wh_${i + 1}",
                                startMs = startMs,
                                endMs = maxOf(endMs, startMs + 400L),
                                primaryText = text,
                                secondaryText = trans,
                                source = "whisper"
                            )
                        )
                    }
                }
                return cues
            }
            val srtText = json.optString("srt", "")
            if (srtText.isNotEmpty()) {
                return SubtitleStudyEngine.parseSubtitleText(srtText, "srt")
            }
        }
        return SubtitleStudyEngine.parseSubtitleText(trimmed, "srt")
    }

    suspend fun translateSubtitleBatch(
        endpointUrl: String,
        apiKey: String,
        modelName: String,
        cues: List<BilingualSubtitleCue>
    ): Result<List<BilingualSubtitleCue>> = withContext(Dispatchers.IO) {
        runCatching {
            val url = endpointUrl.trim()
            if (url.isEmpty()) error("请先填写翻译 API 地址（兼容本地 Ollama / OpenAI / DeepSeek / 通义千问）")
            val numbered = cues.mapIndexed { idx, c -> "${idx + 1}. ${c.primaryText}" }.joinToString("\n")
            val bodyJson = JSONObject().apply {
                put("model", modelName.ifBlank { "qwen2.5:7b" })
                put("temperature", 0.2)
                put(
                    "messages",
                    JSONArray().apply {
                        put(
                            JSONObject().apply {
                                put("role", "system")
                                put("content", "你是专业影视与网课字幕翻译助手。请逐行将英文字幕翻译为自然流畅的简体中文，严格保持编号 1. 2. 3. 一一对应，仅输出译文。")
                            }
                        )
                        put(
                            JSONObject().apply {
                                put("role", "user")
                                put("content", numbered)
                            }
                        )
                    }
                )
            }.toString()
            val reqBuilder = Request.Builder()
                .url(url)
                .post(bodyJson.toRequestBody("application/json; charset=utf-8".toMediaType()))
            if (apiKey.isNotBlank()) {
                reqBuilder.header("Authorization", "Bearer ${apiKey.trim()}")
            }
            val reply = httpClient.newCall(reqBuilder.build()).execute().use { resp ->
                if (!resp.isSuccessful) error("翻译接口失败 (HTTP ${resp.code})")
                val root = JSONObject(resp.body?.string() ?: "{}")
                root.optJSONArray("choices")
                    ?.optJSONObject(0)
                    ?.optJSONObject("message")
                    ?.optString("content", "")
                    ?: root.optJSONObject("message")?.optString("content", "")
                    ?: ""
            }
            val translatedLines = reply.lines()
                .map { it.trim().replace(Regex("""^\d+[.)、\s]+"""), "").trim() }
                .filter { it.isNotEmpty() }
            cues.mapIndexed { idx, cue ->
                val zh = translatedLines.getOrNull(idx) ?: cue.secondaryText
                cue.copy(secondaryText = zh)
            }
        }
    }

    fun loadEntitlement(prefs: SharedPreferences): EntitlementSnapshot {
        val code = prefs.getString("pro_license_code", "") ?: ""
        val isPro = prefs.getBoolean("pro_unlocked", false)
        val trialStart = prefs.getLong("trial_started_at", 0L)
        val now = System.currentTimeMillis()
        val trialRemainingMs = if (trialStart > 0L) (trialStart + TRIAL_DURATION_MS) - now else 0L
        val trialActive = trialRemainingMs > 0L
        val trialDays = if (trialActive) ((trialRemainingMs + 86_399_999L) / 86_400_000L).toInt() else 0
        val masked = if (code.length >= 8) "${code.take(4)}****${code.takeLast(4)}" else code
        val label = when {
            isPro -> "Pro 专业版"
            trialActive -> "Pro 7天体验中（剩余 ${trialDays} 天）"
            else -> "免费版"
        }
        return EntitlementSnapshot(
            isPro = isPro,
            isTrialActive = trialActive,
            trialDaysRemaining = trialDays,
            licenseCodeMasked = masked,
            tierLabel = label
        )
    }

    fun startSevenDayTrial(prefs: SharedPreferences): EntitlementSnapshot {
        if (prefs.getLong("trial_started_at", 0L) == 0L) {
            prefs.edit().putLong("trial_started_at", System.currentTimeMillis()).apply()
        }
        return loadEntitlement(prefs)
    }

    suspend fun activateLicenseCode(
        prefs: SharedPreferences,
        rawCode: String,
        deviceId: String
    ): Result<EntitlementSnapshot> = withContext(Dispatchers.IO) {
        runCatching {
            val code = rawCode.trim().uppercase()
            if (!Regex("""^PS-[A-Z0-9-]{8,}$""").matches(code)) {
                error("激活码格式无效，应为 PS-XXXX-XXXX-XXXX")
            }
            val payload = JSONObject().apply {
                put("code", code)
                put("device_id", deviceId)
                put("platform", "android")
                put("app_version", "1.12.0")
            }.toString()
            val req = Request.Builder()
                .url("$LICENSE_SERVER_URL/v1/licenses/activate")
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                val bodyStr = resp.body?.string() ?: "{}"
                if (!resp.isSuccessful) {
                    val msg = runCatching { JSONObject(bodyStr).optString("error", "") }.getOrDefault("")
                    error(msg.ifEmpty { "激活验证失败 (HTTP ${resp.code})" })
                }
                prefs.edit()
                    .putBoolean("pro_unlocked", true)
                    .putString("pro_license_code", code)
                    .apply()
                loadEntitlement(prefs)
            }
        }
    }
}
