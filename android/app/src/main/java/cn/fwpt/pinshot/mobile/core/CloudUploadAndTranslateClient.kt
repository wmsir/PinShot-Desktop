package cn.fwpt.pinshot.mobile.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Credentials
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.TimeUnit

data class CloudUploadResult(
    val url: String,
    val formattedLink: String,
    val providerLabel: String
)

object CloudUploadAndTranslateClient {
    private val http = OkHttpClient.Builder()
        .connectTimeout(18, TimeUnit.SECONDS)
        .readTimeout(45, TimeUnit.SECONDS)
        .writeTimeout(45, TimeUnit.SECONDS)
        .build()

    suspend fun uploadImageBytes(
        config: CloudUploadConfig,
        bytes: ByteArray,
        fileName: String,
        mimeType: String,
        altTitle: String = "PinShot"
    ): Result<CloudUploadResult> = withContext(Dispatchers.IO) {
        runCatching {
            if (!config.enabled || config.provider == ImageUploadProvider.NONE) {
                error("请先在「设置 → 个人图床与云同步」中启用并配置图床服务")
            }
            when (config.provider) {
                ImageUploadProvider.WEBDAV -> uploadWebDav(config, bytes, fileName, mimeType, altTitle)
                ImageUploadProvider.S3_COMPATIBLE -> uploadS3(config, bytes, fileName, mimeType, altTitle)
                ImageUploadProvider.CUSTOM_HTTP -> uploadCustomHttp(config, bytes, fileName, mimeType, altTitle)
                ImageUploadProvider.NONE -> error("图床未启用")
            }
        }
    }

    private fun uploadWebDav(
        config: CloudUploadConfig,
        bytes: ByteArray,
        fileName: String,
        mimeType: String,
        altTitle: String
    ): CloudUploadResult {
        val auth = if (config.accessKeyOrUser.isNotBlank()) {
            Credentials.basic(config.accessKeyOrUser.trim(), config.secretKeyOrPass)
        } else null

        for (dirUrl in CloudUploadCore.buildWebDavMkcolUrls(config.endpoint, config.pathPrefix)) {
            val req = Request.Builder()
                .url(dirUrl)
                .method("MKCOL", ByteArray(0).toRequestBody(null))
                .apply { if (auth != null) header("Authorization", auth) }
                .build()
            runCatching { http.newCall(req).execute().close() }
        }

        val putUrl = CloudUploadCore.buildWebDavPutUrl(config.endpoint, config.pathPrefix, fileName).getOrThrow()
        val putReq = Request.Builder()
            .url(putUrl)
            .put(bytes.toRequestBody(mimeType.toMediaType()))
            .apply { if (auth != null) header("Authorization", auth) }
            .build()
        http.newCall(putReq).execute().use { resp ->
            if (!resp.isSuccessful && resp.code != 201 && resp.code != 204) {
                error("WebDAV 上传失败 (HTTP ${resp.code})")
            }
        }
        val publicUrl = resolvePublicUrl(config, CloudUploadCore.normalizeObjectKey(config.pathPrefix, fileName), putUrl)
        return CloudUploadResult(
            url = publicUrl,
            formattedLink = CloudUploadCore.formatUploadedLink(publicUrl, altTitle, config.linkFormat),
            providerLabel = "WebDAV / NAS"
        )
    }

    private fun uploadS3(
        config: CloudUploadConfig,
        bytes: ByteArray,
        fileName: String,
        mimeType: String,
        altTitle: String
    ): CloudUploadResult {
        val objectKey = CloudUploadCore.normalizeObjectKey(config.pathPrefix, fileName)
        val payloadHash = CloudUploadCore.sha256Hex(bytes)
        val signed = CloudUploadCore.signS3PutRequest(
            endpoint = config.endpoint,
            bucket = config.bucket,
            objectKey = objectKey,
            region = config.region,
            accessKey = config.accessKeyOrUser,
            secretKey = config.secretKeyOrPass,
            payloadSha256Hex = payloadHash,
            amzDate = CloudUploadCore.currentAmzDate(),
            pathStyle = config.pathStyle,
            method = "PUT"
        ).getOrThrow()

        val req = Request.Builder()
            .url(signed.url)
            .put(bytes.toRequestBody(mimeType.toMediaType()))
            .header("Host", signed.host)
            .header("x-amz-date", signed.amzDate)
            .header("x-amz-content-sha256", signed.payloadHash)
            .header("Authorization", signed.authorization)
            .build()
        http.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) {
                error("S3 对象存储上传失败 (HTTP ${resp.code})")
            }
        }
        val publicUrl = resolvePublicUrl(config, objectKey, signed.url)
        return CloudUploadResult(
            url = publicUrl,
            formattedLink = CloudUploadCore.formatUploadedLink(publicUrl, altTitle, config.linkFormat),
            providerLabel = "S3 对象存储"
        )
    }

    private fun uploadCustomHttp(
        config: CloudUploadConfig,
        bytes: ByteArray,
        fileName: String,
        mimeType: String,
        altTitle: String
    ): CloudUploadResult {
        val ep = config.endpoint.trim()
        if (!QrPayloadParser.isSafeHttpUrl(ep)) error("自定义图床地址必须是有效的 http/https URL")
        val body = MultipartBody.Builder()
            .setType(MultipartBody.FORM)
            .addFormDataPart(
                config.customFormField.ifBlank { "file" },
                fileName,
                bytes.toRequestBody(mimeType.toMediaType())
            )
            .build()
        val req = Request.Builder()
            .url(ep)
            .post(body)
            .apply {
                if (config.secretKeyOrPass.isNotBlank()) {
                    header(config.customHeaderName.ifBlank { "Authorization" }, config.secretKeyOrPass.trim())
                }
            }
            .build()
        val respText = http.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) error("自定义图床返回 HTTP ${resp.code}")
            resp.body?.string().orEmpty()
        }
        val extracted = CloudUploadCore.extractJsonDotPath(respText, config.customResponsePath.ifBlank { "data.url" })
            ?: respText.trim().takeIf { QrPayloadParser.isSafeHttpUrl(it) }
            ?: error("未能按路径 ${config.customResponsePath} 解析返回的公开链接")
        return CloudUploadResult(
            url = extracted,
            formattedLink = CloudUploadCore.formatUploadedLink(extracted, altTitle, config.linkFormat),
            providerLabel = "自定义 HTTP 图床"
        )
    }

    private fun resolvePublicUrl(config: CloudUploadConfig, objectKey: String, fallbackUrl: String): String {
        val base = config.publicBaseUrl.trim().trimEnd('/')
        return if (base.isNotEmpty()) "$base/$objectKey" else fallbackUrl
    }

    suspend fun testConnection(config: CloudUploadConfig): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val ep = config.endpoint.trim()
            if (!QrPayloadParser.isSafeHttpUrl(ep)) error("请填写有效的 http:// 或 https:// 地址")
            when (config.provider) {
                ImageUploadProvider.WEBDAV -> {
                    val auth = if (config.accessKeyOrUser.isNotBlank()) {
                        Credentials.basic(config.accessKeyOrUser.trim(), config.secretKeyOrPass)
                    } else null
                    val req = Request.Builder()
                        .url(ep)
                        .method("OPTIONS", null)
                        .apply { if (auth != null) header("Authorization", auth) }
                        .build()
                    http.newCall(req).execute().use { resp ->
                        if (resp.code in 200..299 || resp.code == 405) {
                            "WebDAV 连接正常 (HTTP ${resp.code})"
                        } else {
                            error("WebDAV 连通性检查失败 (HTTP ${resp.code})")
                        }
                    }
                }
                ImageUploadProvider.S3_COMPATIBLE -> {
                    val signed = CloudUploadCore.signS3PutRequest(
                        endpoint = ep,
                        bucket = config.bucket,
                        objectKey = "pinshot_probe.txt",
                        region = config.region,
                        accessKey = config.accessKeyOrUser,
                        secretKey = config.secretKeyOrPass,
                        payloadSha256Hex = CloudUploadCore.sha256Hex(ByteArray(0)),
                        amzDate = CloudUploadCore.currentAmzDate(),
                        pathStyle = config.pathStyle,
                        method = "HEAD"
                    ).getOrThrow()
                    val req = Request.Builder()
                        .url(signed.url)
                        .head()
                        .header("Host", signed.host)
                        .header("x-amz-date", signed.amzDate)
                        .header("x-amz-content-sha256", signed.payloadHash)
                        .header("Authorization", signed.authorization)
                        .build()
                    http.newCall(req).execute().use { resp ->
                        if (resp.code in listOf(200, 204, 404)) {
                            "S3 签名鉴权正常 (HTTP ${resp.code})"
                        } else {
                            error("S3 鉴权或存储桶异常 (HTTP ${resp.code})")
                        }
                    }
                }
                ImageUploadProvider.CUSTOM_HTTP -> "自定义图床配置格式已校验（将在上传时验证接口响应）"
                ImageUploadProvider.NONE -> error("请先选择图床协议")
            }
        }
    }

    suspend fun syncClipboardToWebDav(config: CloudUploadConfig, entries: List<ClipboardEntryItem>): Result<Int> =
        withContext(Dispatchers.IO) {
            runCatching {
                if (config.provider != ImageUploadProvider.WEBDAV || config.endpoint.isBlank()) {
                    error("云剪贴板同步需要配置 WebDAV / NAS 地址")
                }
                val arr = JSONArray()
                entries.filterNot { it.isSensitive }.take(60).forEach { e ->
                    arr.put(
                        JSONObject().apply {
                            put("id", e.id)
                            put("kind", e.kind.id)
                            put("textContent", e.textContent)
                            put("previewText", e.previewText)
                            put("note", e.note)
                            put("pinned", e.pinned)
                            put("createdAt", e.createdAt)
                        }
                    )
                }
                val payload = JSONObject().apply {
                    put("version", 1)
                    put("updatedAt", System.currentTimeMillis())
                    put("entries", arr)
                }.toString().toByteArray(Charsets.UTF_8)
                uploadWebDav(config, payload, "pinshot_clipboard_sync.json", "application/json", "ClipboardSync")
                arr.length()
            }
        }

    suspend fun pullClipboardFromWebDav(config: CloudUploadConfig): Result<List<ClipboardEntryItem>> =
        withContext(Dispatchers.IO) {
            runCatching {
                if (config.provider != ImageUploadProvider.WEBDAV || config.endpoint.isBlank()) {
                    error("云剪贴板同步需要配置 WebDAV / NAS 地址")
                }
                val getUrl = CloudUploadCore.buildWebDavPutUrl(config.endpoint, config.pathPrefix, "pinshot_clipboard_sync.json").getOrThrow()
                val auth = if (config.accessKeyOrUser.isNotBlank()) {
                    Credentials.basic(config.accessKeyOrUser.trim(), config.secretKeyOrPass)
                } else null
                val req = Request.Builder()
                    .url(getUrl)
                    .get()
                    .apply { if (auth != null) header("Authorization", auth) }
                    .build()
                val raw = http.newCall(req).execute().use { resp ->
                    if (!resp.isSuccessful) error("拉取云端剪贴板失败 (HTTP ${resp.code})")
                    resp.body?.string().orEmpty()
                }
                val arr = JSONObject(raw).optJSONArray("entries") ?: return@runCatching emptyList()
                buildList {
                    for (i in 0 until arr.length()) {
                        val o = arr.optJSONObject(i) ?: continue
                        val txt = o.optString("textContent", "")
                        if (txt.isBlank()) continue
                        add(ClipboardStudioEngine.createTextEntry(txt).copy(
                            pinned = o.optBoolean("pinned", false),
                            note = o.optString("note", "")
                        ))
                    }
                }
            }
        }

    suspend fun translateOcrText(
        endpointUrl: String,
        apiKey: String,
        modelName: String,
        text: String,
        targetLanguage: String = "中文"
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val ep = endpointUrl.trim()
            if (!QrPayloadParser.isSafeHttpUrl(ep)) {
                error("请先在「设置 → AI 翻译配置」中填写 Ollama 或大模型接口地址")
            }
            val clean = text.trim()
            if (clean.isEmpty()) error("没有需要翻译的文本")
            val chatUrl = if (ep.endsWith("/chat/completions")) ep else "${ep.trimEnd('/')}/chat/completions"
            val bodyJson = JSONObject().apply {
                put("model", modelName.ifBlank { "qwen2.5:7b" })
                put("temperature", 0.2)
                put("messages", JSONArray().apply {
                    put(JSONObject().apply {
                        put("role", "system")
                        put("content", "你是精准的专业文档与屏幕文字翻译助手，请将用户输入忠实翻译为${targetLanguage}，保留换行与段落结构，仅输出译文。")
                    })
                    put(JSONObject().apply {
                        put("role", "user")
                        put("content", clean.take(6000))
                    })
                })
            }
            val req = Request.Builder()
                .url(chatUrl)
                .post(bodyJson.toString().toRequestBody("application/json; charset=utf-8".toMediaType()))
                .apply {
                    if (apiKey.isNotBlank()) header("Authorization", "Bearer ${apiKey.trim()}")
                }
                .build()
            val respText = http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) error("翻译接口返回 HTTP ${resp.code}")
                resp.body?.string().orEmpty()
            }
            val root = JSONObject(respText)
            root.optJSONArray("choices")
                ?.optJSONObject(0)
                ?.optJSONObject("message")
                ?.optString("content")
                ?.trim()
                ?.takeIf { it.isNotEmpty() }
                ?: error("翻译服务未返回有效译文")
        }
    }
}
