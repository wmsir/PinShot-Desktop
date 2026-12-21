package cn.fwpt.pinshot.mobile.core

import android.content.Context
import android.content.SharedPreferences
import cn.fwpt.pinshot.mobile.BuildConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.Locale
import java.util.concurrent.TimeUnit
import kotlin.coroutines.coroutineContext

enum class ProFeatureKey(val wireName: String, val label: String, val isPro: Boolean) {
    UNIVERSAL_MEDIA_PLAYBACK("universal_media_playback", "全格式视频/音频播放与手势逐帧操控", false),
    BASIC_CAPTURE_ANNOTATE("basic_capture_annotate", "截屏导入、常用标注、手动马赛克/模糊、取色扫码与 PDF", false),
    UNLIMITED_PIN("unlimited_pin", "无限置顶贴图、分组管理与跨应用悬浮置顶", true),
    LONG_SCREENSHOT("long_screenshot", "智能去重滚动长截图与多图拼图", true),
    ADVANCED_ANNOTATION("advanced_annotation", "高级标注（荧光笔/步骤/聚光灯/放大镜）与渐变美化水印", true),
    OFFLINE_OCR("offline_ocr", "离线文字识别、智能敏感信息脱敏、截图翻译与全文搜字", true),
    SCREEN_RECORD("screen_record", "高清录屏、视频抽帧工坊与循环 GIF 导出", true),
    CLOUD_UPLOAD("cloud_upload", "个人图床一键上传（WebDAV/S3/自定义接口）与云剪贴板同步", true),
    GUIDE_EXPORT("guide_export", "多图一键生成图文 SOP 操作手册（HTML/Markdown/PDF/长图）", true),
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

    private const val MAX_TEXT_RESPONSE_BYTES = 16 * 1024 * 1024
    private const val MIN_MODEL_BYTES = 1 * 1024 * 1024L
    private val NUMBERED_PREFIX_REGEX = Regex("""^\d+[.)、\s]+""")
    private val LICENSE_CODE_REGEX = Regex("""^(PS|FWP|FWPT)-[A-Z0-9-]{8,}$""")

    fun isValidLicenseCode(rawCode: String): Boolean {
        val normalized = rawCode.trim().uppercase(Locale.ROOT)
        return LICENSE_CODE_REGEX.matches(normalized)
    }

    private val httpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(90, TimeUnit.SECONDS)
        .writeTimeout(30, TimeUnit.SECONDS)
        .followRedirects(true)
        .followSslRedirects(false)
        .build()

    private fun readBoundedText(resp: Response, maxBytes: Int = MAX_TEXT_RESPONSE_BYTES): String {
        val body = resp.body ?: return ""
        val declared = body.contentLength()
        if (declared > maxBytes.toLong()) error("服务端返回体超过安全限制")
        val out = ByteArrayOutputStream()
        body.byteStream().use { input ->
            val buf = ByteArray(16 * 1024)
            var total = 0
            while (true) {
                val n = input.read(buf)
                if (n <= 0) break
                total += n
                if (total > maxBytes) error("服务端返回体超过安全限制")
                out.write(buf, 0, n)
            }
        }
        return out.toString(Charsets.UTF_8.name())
    }

    private fun isLoopbackHost(host: String): Boolean {
        val h = host.lowercase(Locale.ROOT)
        return h == "localhost" || h == "127.0.0.1" || h == "::1"
    }

    fun stripUriCredentials(rawUri: String): String {
        val parsed = rawUri.toHttpUrlOrNull()
        if (parsed != null) {
            return parsed.newBuilder()
                .username("")
                .password("")
                .query(null)
                .fragment(null)
                .build()
                .toString()
        }
        return rawUri.substringBefore('?').substringBefore('#')
    }

    private fun hasValidGgmlMagic(file: File): Boolean {
        if (!file.exists() || file.length() < MIN_MODEL_BYTES) return false
        val header = ByteArray(4)
        val n = FileInputStream(file).use { it.read(header) }
        if (n < 4) return false
        val magic = String(header, Charsets.ISO_8859_1)
        return magic == "lmgg" || magic == "ggml" || magic == "ggmf" || magic == "ggjt" || magic == "GGUF"
    }

    fun isFeatureUnlocked(feature: ProFeatureKey, entitlement: EntitlementSnapshot): Boolean {
        return !feature.isPro || entitlement.isPro || entitlement.isTrialActive
    }

    fun getInstalledModels(context: Context): Set<String> {
        val dir = File(context.filesDir, "whisper-models")
        if (!dir.exists()) return emptySet()
        return WHISPER_MODELS.filter { File(dir, it.fileName).let { f -> f.exists() && f.length() >= MIN_MODEL_BYTES } }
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
            val tmp = File(dir, "${spec.fileName}.${System.nanoTime()}.part")
            val urls = listOf(spec.mirrorUrl, spec.officialUrl)
            var lastError: Throwable? = null
            for (url in urls) {
                try {
                    val req = Request.Builder().url(url).get().build()
                    httpClient.newCall(req).execute().use { resp ->
                        if (!resp.isSuccessful) error("HTTP ${resp.code}")
                        val body = resp.body ?: error("空响应体")
                        val declaredTotal = body.contentLength()
                        val total = declaredTotal.coerceAtLeast(1L)
                        var lastPct = -1
                        body.byteStream().use { input ->
                            FileOutputStream(tmp).use { output ->
                                val buf = ByteArray(32 * 1024)
                                var downloaded = 0L
                                while (true) {
                                    coroutineContext.ensureActive()
                                    val n = input.read(buf)
                                    if (n <= 0) break
                                    output.write(buf, 0, n)
                                    downloaded += n
                                    val pct = ((downloaded * 100L) / total).toInt().coerceIn(0, 100)
                                    if (pct != lastPct) {
                                        lastPct = pct
                                        onProgress(pct)
                                    }
                                }
                                if (declaredTotal > 0L && downloaded != declaredTotal) {
                                    error("模型下载不完整 ($downloaded/$declaredTotal bytes)")
                                }
                            }
                        }
                    }
                    if (!hasValidGgmlMagic(tmp)) {
                        error("下载的模型文件校验失败（非有效离线语音模型权重）")
                    }
                    if (dest.exists()) dest.delete()
                    if (!tmp.renameTo(dest)) {
                        tmp.copyTo(dest, overwrite = true)
                        tmp.delete()
                    }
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
            if (cleanUrl.isEmpty()) error("请先配置局域网 PinShot PC 或本机离线语音转录服务地址")
            val parsedUrl = cleanUrl.toHttpUrlOrNull()
                ?: error("离线语音转录服务地址无效，请输入合法的 http:// 或 https:// 地址")
            if (parsedUrl.scheme !in setOf("http", "https")) {
                error("离线语音转录服务地址仅支持 http:// 或 https://")
            }
            val safeMediaUri = stripUriCredentials(mediaUri)
            val payload = JSONObject().apply {
                put("mediaUri", safeMediaUri)
                put("title", title)
                put("model", modelId)
                put("bilingual", true)
            }.toString()
            val req = Request.Builder()
                .url(parsedUrl)
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) error("离线语音转录服务返回 HTTP ${resp.code}")
                val body = readBoundedText(resp)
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
                    val startRaw = seg.optDouble("start", 0.0).takeIf { it.isFinite() && it >= 0.0 } ?: 0.0
                    val endRaw = seg.optDouble("end", 0.0).takeIf { it.isFinite() && it >= 0.0 } ?: 0.0
                    val startMs = seg.optLong("startMs", (startRaw * 1000.0).toLong()).coerceAtLeast(0L)
                    val endMs = seg.optLong("endMs", (endRaw * 1000.0).toLong()).coerceAtLeast(0L)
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
                return cues.sortedBy { it.startMs }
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
            val parsedUrl = url.toHttpUrlOrNull()
                ?: error("翻译 API 地址格式无效，请输入合法的 http:// 或 https:// 地址")
            if (parsedUrl.scheme !in setOf("http", "https")) {
                error("翻译 API 地址仅支持 http:// 或 https://")
            }
            val trimmedKey = apiKey.trim()
            if (trimmedKey.isNotEmpty() && parsedUrl.scheme != "https" && !isLoopbackHost(parsedUrl.host)) {
                error("携带 API Key 调用远程翻译服务时必须使用 HTTPS 加密连接")
            }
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
                .url(parsedUrl)
                .post(bodyJson.toRequestBody("application/json; charset=utf-8".toMediaType()))
            if (trimmedKey.isNotEmpty()) {
                reqBuilder.header("Authorization", "Bearer $trimmedKey")
            }
            val reply = httpClient.newCall(reqBuilder.build()).execute().use { resp ->
                if (!resp.isSuccessful) error("翻译接口失败 (HTTP ${resp.code})")
                val root = JSONObject(readBoundedText(resp).ifBlank { "{}" })
                root.optJSONArray("choices")
                    ?.optJSONObject(0)
                    ?.optJSONObject("message")
                    ?.optString("content", "")
                    ?: root.optJSONObject("message")?.optString("content", "")
                    ?: ""
            }
            val translatedLines = reply.lines()
                .map { it.trim().replace(NUMBERED_PREFIX_REGEX, "").trim() }
                .filter { it.isNotEmpty() }
            cues.mapIndexed { idx, cue ->
                val zh = translatedLines.getOrNull(idx) ?: cue.secondaryText
                cue.copy(secondaryText = zh)
            }
        }
    }

    fun loadEntitlement(prefs: SharedPreferences, secretStore: SecureSecretStore? = null): EntitlementSnapshot {
        var code = secretStore?.getSecret("pro_license_code").orEmpty()
        if (code.isEmpty()) {
            val legacy = prefs.getString("pro_license_code", "") ?: ""
            if (legacy.isNotEmpty() && legacy != "GOOGLE_PLAY" && secretStore != null) {
                secretStore.putSecret("pro_license_code", legacy)
                prefs.edit().remove("pro_license_code").apply()
                code = legacy
            } else {
                code = legacy
            }
        }
        val isPro = prefs.getBoolean("pro_unlocked", false)
        val trialStart = prefs.getLong("trial_started_at", 0L)
        val now = System.currentTimeMillis()
        val trialRemainingMs = if (trialStart > 0L) (trialStart + TRIAL_DURATION_MS) - now else 0L
        val trialActive = trialRemainingMs > 0L
        val trialDays = if (trialActive) ((trialRemainingMs + 86_399_999L) / 86_400_000L).toInt() else 0
        val masked = if (code.length >= 8) "${code.take(4)}****${code.takeLast(4)}" else code
        val isSuitePass = code.startsWith("FWP-", ignoreCase = true) || code.startsWith("FWPT-", ignoreCase = true)
        val label = when {
            isPro && isSuitePass -> "Pro 专业版 · 全家桶通票"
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

    fun startSevenDayTrial(prefs: SharedPreferences, secretStore: SecureSecretStore? = null): EntitlementSnapshot {
        if (prefs.getLong("trial_started_at", 0L) == 0L) {
            prefs.edit().putLong("trial_started_at", System.currentTimeMillis()).apply()
        }
        return loadEntitlement(prefs, secretStore)
    }

    suspend fun activateLicenseCode(
        prefs: SharedPreferences,
        rawCode: String,
        deviceId: String,
        secretStore: SecureSecretStore? = null
    ): Result<EntitlementSnapshot> = withContext(Dispatchers.IO) {
        runCatching {
            if (!BuildConfig.ALLOW_EXTERNAL_ACTIVATION_CODE) {
                error("当前 Google Play 版本请通过 Google Play 订阅或买断解锁 Pro")
            }
            val code = rawCode.trim().uppercase(Locale.ROOT)
            if (!isValidLicenseCode(code)) {
                error("激活码格式无效，应为 PS-XXXX-... 或 FWPT 全家桶通票 FWP-XXXX-...")
            }
            val payload = JSONObject().apply {
                put("licenseCode", code)
                put("code", code)
                put("deviceId", deviceId)
                put("device_id", deviceId)
                put("platform", "android")
                put("appVersion", BuildConfig.VERSION_NAME)
                put("app_version", BuildConfig.VERSION_NAME)
            }.toString()
            val req = Request.Builder()
                .url("$LICENSE_SERVER_URL/api/v1/license/activate")
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                val bodyStr = readBoundedText(resp, 1024 * 1024).ifBlank { "{}" }
                if (!resp.isSuccessful) {
                    val msg = runCatching { JSONObject(bodyStr).optString("error", "") }.getOrDefault("")
                    error(msg.ifEmpty { "激活验证失败 (HTTP ${resp.code})" })
                }
                if (secretStore != null) {
                    secretStore.putSecret("pro_license_code", code)
                    prefs.edit()
                        .putBoolean("pro_unlocked", true)
                        .remove("pro_license_code")
                        .apply()
                } else {
                    prefs.edit()
                        .putBoolean("pro_unlocked", true)
                        .putString("pro_license_code", code)
                        .apply()
                }
                loadEntitlement(prefs, secretStore)
            }
        }
    }
}
