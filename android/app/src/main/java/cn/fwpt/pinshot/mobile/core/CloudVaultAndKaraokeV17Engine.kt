package cn.fwpt.pinshot.mobile.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.URLEncoder
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.util.Base64
import java.util.Locale
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt

// ============================================================================
// 1. 4 MB Chunked Resumable Cloud Vault + SHA-256 Instant Upload & Sync Models
// ============================================================================

const val VAULT_CHUNK_SIZE_BYTES = 4 * 1024 * 1024 // 4 MB per chunk

data class VaultChunkDescriptor(
    val chunkIndex: Int,
    val offsetBytes: Int,
    val lengthBytes: Int,
    val sha256Hex: String
)

data class VaultChunkPlan(
    val fileName: String,
    val totalSizeBytes: Int,
    val fileSha256Hex: String,
    val chunkSizeBytes: Int,
    val chunks: List<VaultChunkDescriptor>
)

data class VaultVersionItem(
    val versionId: String,
    val versionNumber: Int,
    val sizeBytes: Long,
    val sha256: String,
    val createdAtMs: Long,
    val note: String = ""
)

data class VaultShareLinkInfo(
    val shareId: String,
    val url: String,
    val extractCode: String,
    val expiresAtMs: Long
)

data class VaultCollectionShareInfo(
    val shareId: String,
    val shareUrl: String,
    val title: String,
    val folderPath: String,
    val hasPassword: Boolean,
    val expiresAtMs: Long,
    val itemCount: Int
)

data class VaultCollectionPublicItem(
    val itemId: String,
    val name: String,
    val sizeBytes: Long,
    val mimeType: String,
    val extension: String
)

data class VaultCollectionPublicView(
    val shareId: String,
    val title: String,
    val folderPath: String,
    val requiresPassword: Boolean,
    val unlocked: Boolean,
    val expiresAtMs: Long,
    val items: List<VaultCollectionPublicItem>
)

data class DecodedWavAudio(
    val sampleRateHz: Int,
    val channels: Int,
    val bitsPerSample: Int,
    val isFloat: Boolean,
    val stereoPcm16: ShortArray
)

val VAULT_ALLOWED_EXT_MIMES_V18: Map<String, String> = mapOf(
    // Archives
    "zip" to "application/zip",
    "cbz" to "application/vnd.comicbook+zip",
    "7z" to "application/x-7z-compressed",
    "cb7" to "application/x-cb7",
    "rar" to "application/vnd.rar",
    "cbr" to "application/vnd.comicbook-rar",
    "tar" to "application/x-tar",
    "gz" to "application/gzip",
    "tgz" to "application/gzip",
    "zst" to "application/zstd",
    "tzst" to "application/zstd",
    // Design / CAD / RAW / Photo
    "jpg" to "image/jpeg", "jpeg" to "image/jpeg", "png" to "image/png",
    "webp" to "image/webp", "gif" to "image/gif", "bmp" to "image/bmp",
    "psd" to "image/vnd.adobe.photoshop", "psb" to "image/vnd.adobe.photoshop",
    "dwg" to "image/vnd.dwg", "dxf" to "image/vnd.dxf",
    "heic" to "image/heic", "heif" to "image/heif", "avif" to "image/avif", "jxl" to "image/jxl",
    "svg" to "image/svg+xml", "ico" to "image/x-icon", "cur" to "image/x-icon",
    "tif" to "image/tiff", "tiff" to "image/tiff",
    "exr" to "image/x-exr", "hdr" to "image/vnd.radiance",
    "dng" to "image/x-adobe-dng", "cr2" to "image/x-canon-cr2", "cr3" to "image/x-canon-cr3",
    "nef" to "image/x-nikon-nef", "arw" to "image/x-sony-arw", "orf" to "image/x-olympus-orf",
    "rw2" to "image/x-panasonic-rw2", "raf" to "image/x-fuji-raf",
    // Docs & Books
    "pdf" to "application/pdf", "ofd" to "application/ofd",
    "docx" to "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "xlsx" to "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "pptx" to "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "doc" to "application/msword", "xls" to "application/vnd.ms-excel", "ppt" to "application/vnd.ms-powerpoint",
    "wps" to "application/vnd.ms-works", "et" to "application/vnd.ms-excel", "dps" to "application/vnd.ms-powerpoint",
    "rtf" to "application/rtf", "epub" to "application/epub+zip",
    "html" to "text/html; charset=utf-8", "htm" to "text/html; charset=utf-8",
    "txt" to "text/plain; charset=utf-8", "md" to "text/markdown; charset=utf-8",
    "csv" to "text/csv; charset=utf-8", "vcf" to "text/vcard; charset=utf-8",
    // Audio & Video
    "mp3" to "audio/mpeg", "flac" to "audio/flac", "m4a" to "audio/mp4", "aac" to "audio/aac",
    "wav" to "audio/wav", "ogg" to "audio/ogg", "opus" to "audio/opus",
    "ape" to "audio/x-ape", "wv" to "audio/x-wavpack",
    "mp4" to "video/mp4", "webm" to "video/webm", "mov" to "video/quicktime", "mkv" to "video/x-matroska"
)

data class VaultOcrSearchHit(
    val itemId: String,
    val fileName: String,
    val folderPath: String,
    val snippet: String,
    val score: Float
)

data class VaultSyncEvent(
    val seq: Long,
    val eventType: String, // "upsert" | "rename" | "move" | "trash" | "restore" | "purge"
    val itemId: String,
    val name: String,
    val folderPath: String,
    val timestampMs: Long
)

data class VaultChunkedUploadOutcome(
    val instantHit: Boolean,
    val itemId: String,
    val fileName: String,
    val uploadedChunks: Int,
    val totalChunks: Int,
    val fileSha256Hex: String
)

// ============================================================================
// 2. Vocal Isolation DSP, Word-Level Karaoke Sweep & Audio Tag Editor Models
// ============================================================================

enum class VocalIsolationMode(val label: String) {
    ORIGINAL("原声模式"),
    KARAOKE_ACCOMPANIMENT("人声消除 · 伴奏模式"),
    VOCAL_SOLO("人声提取 · 清唱精听")
}

data class KaraokeWordSpan(
    val text: String,
    val startMs: Long,
    val endMs: Long
)

data class KaraokeLyricLine(
    val id: String,
    val startMs: Long,
    val endMs: Long,
    val fullText: String,
    val translation: String = "",
    val words: List<KaraokeWordSpan>
)

data class KaraokeSweepState(
    val activeLineIndex: Int,
    val activeWordIndex: Int,
    val lineProgress: Float,
    val wordProgress: Float,
    val effectiveTimeMs: Long
)

data class AudioMetadataTags(
    val format: String, // "MP3" | "FLAC" | "M4A"
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val year: String = "",
    val lyrics: String = ""
)

// ============================================================================
// 3. Blu-ray PGS .sup Subtitle & HDR10/HLG-to-SDR Tone Mapping Models
// ============================================================================

data class PgsSubtitleFrame(
    val ptsMs: Long,
    val width: Int,
    val height: Int,
    val x: Int,
    val y: Int,
    val rgba: ByteArray,
    val isClearScreen: Boolean = false
)

enum class HdrTransferMode(val label: String) {
    HDR10_PQ("HDR10 (ST.2084 PQ)"),
    HLG("HLG (BT.2100)")
}

enum class ToneMapCurvePreset(val label: String) {
    ACES_FILMIC("电影 ACES 曲线"),
    HABLE_UNCHARTED("Hable 柔和压制"),
    REINHARD_BALANCED("Reinhard 均衡")
}

// ============================================================================
// Part A: 4 MB Chunked Resumable Cloud Vault Client + Offline Sync Reducers
// ============================================================================

object CloudVaultV17Client {
    const val DEFAULT_API_BASE = "https://fwpt.cn"

    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(45, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .build()

    fun sha256Hex(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    fun planChunkedUpload(
        fileName: String,
        bytes: ByteArray,
        chunkSizeBytes: Int = VAULT_CHUNK_SIZE_BYTES
    ): VaultChunkPlan {
        val safeChunk = max(64 * 1024, chunkSizeBytes)
        val chunks = mutableListOf<VaultChunkDescriptor>()
        var off = 0
        var idx = 0
        while (off < bytes.size) {
            val len = min(safeChunk, bytes.size - off)
            val slice = bytes.copyOfRange(off, off + len)
            chunks.add(VaultChunkDescriptor(idx++, off, len, sha256Hex(slice)))
            off += len
        }
        return VaultChunkPlan(
            fileName = fileName,
            totalSizeBytes = bytes.size,
            fileSha256Hex = sha256Hex(bytes),
            chunkSizeBytes = safeChunk,
            chunks = chunks
        )
    }

    /**
     * Filters local chunk list against already-uploaded indices for resumable transfer after network interruption.
     */
    fun computeRemainingChunks(plan: VaultChunkPlan, uploadedIndices: Set<Int>): List<VaultChunkDescriptor> =
        plan.chunks.filter { it.chunkIndex !in uploadedIndices }

    /**
     * Applies incremental sync events to local cached vault list & caps version history at 5 versions.
     */
    fun applySyncEventsLocally(
        existingNamesById: Map<String, Pair<String, String>>, // id -> (name, folderPath)
        events: List<VaultSyncEvent>
    ): Map<String, Pair<String, String>> {
        val out = LinkedHashMap(existingNamesById)
        for (ev in events.sortedBy { it.seq }) {
            when (ev.eventType.lowercase(Locale.ROOT)) {
                "upsert", "rename", "move", "restore" -> out[ev.itemId] = ev.name to ev.folderPath
                "trash", "purge" -> out.remove(ev.itemId)
            }
        }
        return out
    }

    fun pruneToMaxFiveVersions(versions: List<VaultVersionItem>): List<VaultVersionItem> =
        versions.sortedByDescending { it.versionNumber }.take(5)

    suspend fun uploadChunkedWithInstantCheck(
        accessToken: String,
        folderPath: String,
        fileName: String,
        mimeType: String,
        bytes: ByteArray,
        apiBase: String = DEFAULT_API_BASE,
        onProgress: (uploadedChunks: Int, totalChunks: Int) -> Unit = { _, _ -> }
    ): Result<VaultChunkedUploadOutcome> = withContext(Dispatchers.IO) {
        runCatching {
            require(bytes.isNotEmpty()) { "上传文件不能为空" }
            val plan = planChunkedUpload(fileName, bytes)
            val base = apiBase.trimEnd('/')

            // Step 1: SHA-256 instant upload ("秒传") check
            val checkBody = JSONObject().apply {
                put("fileName", fileName)
                put("folderPath", folderPath)
                put("mimeType", mimeType)
                put("sizeBytes", bytes.size)
                put("sha256", plan.fileSha256Hex)
            }.toString()
            val checkReq = Request.Builder()
                .url("$base/api/v1/vault/upload/check")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(checkBody.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            val checkJson = httpClient.newCall(checkReq).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "秒传校验")
            }
            if (checkJson.optBoolean("instantHit", false) || checkJson.optBoolean("exists", false)) {
                onProgress(plan.chunks.size, plan.chunks.size)
                return@runCatching VaultChunkedUploadOutcome(
                    instantHit = true,
                    itemId = checkJson.optString("itemId", checkJson.optJSONObject("item")?.optString("id", "").orEmpty()),
                    fileName = fileName,
                    uploadedChunks = 0,
                    totalChunks = plan.chunks.size,
                    fileSha256Hex = plan.fileSha256Hex
                )
            }

            // Step 2: Init resumable upload session (returns uploadId + already uploaded chunk indices)
            val initBody = JSONObject().apply {
                put("fileName", fileName)
                put("folderPath", folderPath)
                put("mimeType", mimeType)
                put("sizeBytes", bytes.size)
                put("sha256", plan.fileSha256Hex)
                put("chunkSize", plan.chunkSizeBytes)
                put("totalChunks", plan.chunks.size)
            }.toString()
            val initReq = Request.Builder()
                .url("$base/api/v1/vault/upload/init")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(initBody.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            val initJson = httpClient.newCall(initReq).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "初始化分片上传")
            }
            val uploadId = initJson.optString("uploadId", "")
            require(uploadId.isNotEmpty()) { "云空间未返回有效 uploadId" }
            val alreadyDone = mutableSetOf<Int>()
            val doneArr = initJson.optJSONArray("uploadedChunks")
            if (doneArr != null) {
                for (i in 0 until doneArr.length()) alreadyDone.add(doneArr.optInt(i, -1))
            }

            // Step 3: Upload only missing chunks
            val pending = computeRemainingChunks(plan, alreadyDone)
            var doneCount = alreadyDone.size
            for (chunk in pending) {
                val slice = bytes.copyOfRange(chunk.offsetBytes, chunk.offsetBytes + chunk.lengthBytes)
                val chunkReqBody = JSONObject().apply {
                    put("uploadId", uploadId)
                    put("chunkIndex", chunk.chunkIndex)
                    put("chunkSha256", chunk.sha256Hex)
                    put("dataBase64", Base64.getEncoder().encodeToString(slice))
                }.toString()
                val req = Request.Builder()
                    .url("$base/api/v1/vault/upload/chunk")
                    .header("Authorization", "Bearer ${accessToken.trim()}")
                    .post(chunkReqBody.toRequestBody("application/json; charset=utf-8".toMediaType()))
                    .build()
                httpClient.newCall(req).execute().use { resp ->
                    parseApiJson(resp.code, resp.body?.string().orEmpty(), "上传分片 #${chunk.chunkIndex + 1}")
                }
                doneCount++
                onProgress(doneCount, plan.chunks.size)
            }

            // Step 4: Complete chunked upload
            val completeBody = JSONObject().apply {
                put("uploadId", uploadId)
                put("sha256", plan.fileSha256Hex)
            }.toString()
            val completeReq = Request.Builder()
                .url("$base/api/v1/vault/upload/complete")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(completeBody.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            val doneJson = httpClient.newCall(completeReq).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "合并云端分片")
            }
            VaultChunkedUploadOutcome(
                instantHit = false,
                itemId = doneJson.optString("itemId", doneJson.optJSONObject("item")?.optString("id", "").orEmpty()),
                fileName = fileName,
                uploadedChunks = pending.size,
                totalChunks = plan.chunks.size,
                fileSha256Hex = plan.fileSha256Hex
            )
        }
    }

    suspend fun renameItem(
        accessToken: String,
        itemId: String,
        newName: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().apply {
                put("itemId", itemId)
                put("name", newName.trim())
            }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/rename")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(body.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "重命名云空间文件")
                Unit
            }
        }
    }

    suspend fun moveItems(
        accessToken: String,
        itemIds: List<String>,
        targetFolderPath: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().apply {
                put("itemIds", JSONArray(itemIds))
                put("targetFolder", targetFolderPath)
            }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/move")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(body.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "移动云空间文件")
                Unit
            }
        }
    }

    suspend fun batchZipDownload(
        accessToken: String,
        itemIds: List<String>,
        apiBase: String = DEFAULT_API_BASE
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().apply { put("itemIds", JSONArray(itemIds)) }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/batch-zip")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(body.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) parseApiJson(resp.code, resp.body?.string().orEmpty(), "批量打包下载")
                resp.body?.bytes() ?: error("空压缩流")
            }
        }
    }

    suspend fun listVersions(
        accessToken: String,
        itemId: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<List<VaultVersionItem>> = withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(itemId.trim(), "UTF-8")
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/versions/$enc")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .get()
                .build()
            val json = httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "获取 5 版本历史")
            }
            val arr = json.optJSONArray("versions") ?: JSONArray()
            val out = mutableListOf<VaultVersionItem>()
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                out.add(
                    VaultVersionItem(
                        versionId = o.optString("versionId", o.optString("id", "v$i")),
                        versionNumber = o.optInt("versionNumber", i + 1),
                        sizeBytes = o.optLong("sizeBytes", 0L),
                        sha256 = o.optString("sha256", ""),
                        createdAtMs = o.optLong("createdAt", 0L),
                        note = o.optString("note", "")
                    )
                )
            }
            pruneToMaxFiveVersions(out)
        }
    }

    suspend fun createShareLink(
        accessToken: String,
        itemId: String,
        password: String = "",
        expireHours: Int = 72,
        apiBase: String = DEFAULT_API_BASE
    ): Result<VaultShareLinkInfo> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().apply {
                put("itemId", itemId)
                put("password", password)
                put("expireHours", expireHours.coerceIn(1, 720))
            }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/share")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(body.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            val json = httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "创建云文档分享链接")
            }
            VaultShareLinkInfo(
                shareId = json.optString("shareId", ""),
                url = json.optString("url", ""),
                extractCode = json.optString("extractCode", password),
                expiresAtMs = json.optLong("expiresAt", System.currentTimeMillis() + expireHours * 3_600_000L)
            )
        }
    }

    suspend fun searchOcrFullText(
        accessToken: String,
        query: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<List<VaultOcrSearchHit>> = withContext(Dispatchers.IO) {
        runCatching {
            val url = "${apiBase.trimEnd('/')}/api/v1/vault/search".toHttpUrlOrNull()!!
                .newBuilder()
                .addQueryParameter("q", query.trim())
                .build()
            val req = Request.Builder()
                .url(url)
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .get()
                .build()
            val json = httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "云端全文 OCR 检索")
            }
            val arr = json.optJSONArray("hits") ?: json.optJSONArray("items") ?: JSONArray()
            buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    add(
                        VaultOcrSearchHit(
                            itemId = o.optString("itemId", o.optString("id", "")),
                            fileName = o.optString("name", o.optString("fileName", "")),
                            folderPath = o.optString("folderPath", "/"),
                            snippet = o.optString("snippet", ""),
                            score = o.optDouble("score", 1.0).toFloat()
                        )
                    )
                }
            }
        }
    }

    suspend fun pollSyncEvents(
        accessToken: String,
        sinceSeq: Long,
        apiBase: String = DEFAULT_API_BASE
    ): Result<List<VaultSyncEvent>> = withContext(Dispatchers.IO) {
        runCatching {
            val url = "${apiBase.trimEnd('/')}/api/v1/vault/events".toHttpUrlOrNull()!!
                .newBuilder()
                .addQueryParameter("since", sinceSeq.toString())
                .build()
            val req = Request.Builder()
                .url(url)
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .get()
                .build()
            val json = httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "拉取云端增量同步事件")
            }
            val arr = json.optJSONArray("events") ?: JSONArray()
            buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    add(
                        VaultSyncEvent(
                            seq = o.optLong("seq", sinceSeq + i + 1),
                            eventType = o.optString("type", "upsert"),
                            itemId = o.optString("itemId", ""),
                            name = o.optString("name", ""),
                            folderPath = o.optString("folderPath", "/"),
                            timestampMs = o.optLong("timestamp", System.currentTimeMillis())
                        )
                    )
                }
            }
        }
    }

    fun isVaultFileExtensionAllowed(fileName: String): Boolean {
        val ext = fileName.substringAfterLast('.', "").lowercase(Locale.ROOT)
        return ext.isNotEmpty() && ext in VAULT_ALLOWED_EXT_MIMES_V18
    }

    fun guessVaultMimeType(fileName: String): String {
        val ext = fileName.substringAfterLast('.', "").lowercase(Locale.ROOT)
        return VAULT_ALLOWED_EXT_MIMES_V18[ext] ?: "application/octet-stream"
    }

    fun parseCollectionShareInfoJson(json: JSONObject, fallbackFolder: String = "/"): VaultCollectionShareInfo =
        VaultCollectionShareInfo(
            shareId = json.optString("shareId", json.optString("id", "")),
            shareUrl = json.optString("shareUrl", json.optString("url", "")),
            title = json.optString("title", fallbackFolder.trim('/').ifBlank { "文件夹合集" }),
            folderPath = json.optString("folderPath", fallbackFolder),
            hasPassword = json.optBoolean("hasPassword", false),
            expiresAtMs = json.optLong("expiresAt", 0L),
            itemCount = json.optInt("itemCount", 0)
        )

    fun parseCollectionPublicViewJson(json: JSONObject): VaultCollectionPublicView {
        val arr = json.optJSONArray("items") ?: JSONArray()
        val items = buildList {
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val nm = o.optString("name", o.optString("fileName", ""))
                add(
                    VaultCollectionPublicItem(
                        itemId = o.optString("itemId", o.optString("id", "")),
                        name = nm,
                        sizeBytes = o.optLong("sizeBytes", o.optLong("size", 0L)),
                        mimeType = o.optString("mimeType", guessVaultMimeType(nm)),
                        extension = nm.substringAfterLast('.', "").lowercase(Locale.ROOT)
                    )
                )
            }
        }
        return VaultCollectionPublicView(
            shareId = json.optString("shareId", ""),
            title = json.optString("title", "云文档合集"),
            folderPath = json.optString("folderPath", "/"),
            requiresPassword = json.optBoolean("requiresPassword", json.optBoolean("hasPassword", false)),
            unlocked = json.optBoolean("unlocked", items.isNotEmpty()),
            expiresAtMs = json.optLong("expiresAt", 0L),
            items = items
        )
    }

    suspend fun createFolderCollectionShare(
        accessToken: String,
        folderPath: String,
        itemIds: List<String> = emptyList(),
        title: String = "",
        password: String = "",
        expiresInHours: Int = 72,
        apiBase: String = DEFAULT_API_BASE
    ): Result<VaultCollectionShareInfo> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().apply {
                put("folderPath", folderPath.ifBlank { "/" })
                if (itemIds.isNotEmpty()) put("itemIds", JSONArray(itemIds))
                if (title.isNotBlank()) put("title", title.trim())
                if (password.isNotBlank()) put("password", password.trim())
                put("expiresInHours", expiresInHours.coerceIn(1, 720))
            }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/collections/share")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .post(body.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            val json = httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "创建文件夹合集分享")
            }
            parseCollectionShareInfoJson(json, folderPath)
        }
    }

    suspend fun listFolderCollectionShares(
        accessToken: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<List<VaultCollectionShareInfo>> = withContext(Dispatchers.IO) {
        runCatching {
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/collections")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .get()
                .build()
            val json = httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "获取合集分享列表")
            }
            val arr = json.optJSONArray("collections") ?: json.optJSONArray("shares") ?: JSONArray()
            buildList {
                for (i in 0 until arr.length()) {
                    arr.optJSONObject(i)?.let { add(parseCollectionShareInfoJson(it)) }
                }
            }
        }
    }

    suspend fun revokeFolderCollectionShare(
        accessToken: String,
        shareId: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(shareId.trim(), "UTF-8")
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/collections/$enc")
                .header("Authorization", "Bearer ${accessToken.trim()}")
                .delete()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "撤销合集分享")
                Unit
            }
        }
    }

    suspend fun unlockFolderCollectionShare(
        shareId: String,
        password: String,
        apiBase: String = DEFAULT_API_BASE
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(shareId.trim(), "UTF-8")
            val body = JSONObject().apply { put("password", password) }.toString()
            val req = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/collections/$enc/unlock")
                .post(body.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            val json = httpClient.newCall(req).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "解锁合集分享")
            }
            json.optString("unlockToken", json.optString("token", ""))
                .also { require(it.isNotEmpty()) { "未返回有效的解锁令牌" } }
        }
    }

    suspend fun getPublicCollectionShare(
        shareId: String,
        unlockToken: String = "",
        apiBase: String = DEFAULT_API_BASE
    ): Result<VaultCollectionPublicView> = withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(shareId.trim(), "UTF-8")
            val reqBuilder = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/collections/$enc")
                .get()
            if (unlockToken.isNotBlank()) reqBuilder.header("X-Collection-Unlock", unlockToken.trim())
            val json = httpClient.newCall(reqBuilder.build()).execute().use { resp ->
                parseApiJson(resp.code, resp.body?.string().orEmpty(), "获取合集分享详情")
            }
            parseCollectionPublicViewJson(json)
        }
    }

    suspend fun downloadCollectionItemContent(
        shareId: String,
        itemId: String,
        unlockToken: String = "",
        apiBase: String = DEFAULT_API_BASE
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val encShare = URLEncoder.encode(shareId.trim(), "UTF-8")
            val encItem = URLEncoder.encode(itemId.trim(), "UTF-8")
            val reqBuilder = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/collections/$encShare/items/$encItem/content")
                .get()
            if (unlockToken.isNotBlank()) reqBuilder.header("X-Collection-Unlock", unlockToken.trim())
            httpClient.newCall(reqBuilder.build()).execute().use { resp ->
                if (!resp.isSuccessful) parseApiJson(resp.code, resp.body?.string().orEmpty(), "下载合集内文件")
                resp.body?.bytes() ?: error("空文件流")
            }
        }
    }

    suspend fun downloadCollectionArchiveZip(
        shareId: String,
        unlockToken: String = "",
        apiBase: String = DEFAULT_API_BASE
    ): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(shareId.trim(), "UTF-8")
            val reqBuilder = Request.Builder()
                .url("${apiBase.trimEnd('/')}/api/v1/vault/collections/$enc/archive.zip")
                .get()
            if (unlockToken.isNotBlank()) reqBuilder.header("X-Collection-Unlock", unlockToken.trim())
            httpClient.newCall(reqBuilder.build()).execute().use { resp ->
                if (!resp.isSuccessful) parseApiJson(resp.code, resp.body?.string().orEmpty(), "打包下载合集 ZIP")
                resp.body?.bytes() ?: error("空压缩流")
            }
        }
    }

    private fun parseApiJson(statusCode: Int, rawBody: String, action: String): JSONObject {
        val trimmed = rawBody.trim()
        val parsed = if (trimmed.startsWith("{")) runCatching { JSONObject(trimmed) }.getOrNull() else null
        if (statusCode !in 200..299) {
            val msg = parsed?.optString("message")?.ifBlank { parsed.optString("error") }?.takeIf { it.isNotBlank() }
                ?: "HTTP $statusCode"
            error("${action}失败：$msg")
        }
        return parsed ?: JSONObject()
    }
}

// ============================================================================
// Part B: Vocal Isolation PCM DSP Engine
// ============================================================================

object VocalIsolationDspEngine {
    /**
     * Processes interleaved 16-bit stereo PCM frames (`[L0, R0, L1, R1, ...]`).
     * - KARAOKE_ACCOMPANIMENT: suppresses center-panned vocals via mid-side cancellation while retaining punchy low bass (<180 Hz)
     * - VOCAL_SOLO: isolates center-panned vocal band (160 Hz..5.5 kHz) with side-energy correlation gating
     */
    fun processStereoPcm16(
        interleaved: ShortArray,
        sampleRateHz: Int = 44100,
        mode: VocalIsolationMode,
        strength: Float = 0.92f
    ): ShortArray {
        if (mode == VocalIsolationMode.ORIGINAL || interleaved.size < 2) return interleaved.copyOf()
        val k = strength.coerceIn(0f, 1f)
        val out = ShortArray(interleaved.size)

        // 1-pole lowpass coefficients for bass retention (<180 Hz) & vocal upper cutoff (~5.5 kHz)
        val dt = 1f / max(8000, sampleRateHz).toFloat()
        val rcBass = 1f / (2f * Math.PI.toFloat() * 180f)
        val alphaBass = dt / (rcBass + dt)
        val rcHigh = 1f / (2f * Math.PI.toFloat() * 5500f)
        val alphaHigh = dt / (rcHigh + dt)

        var bassMid = 0f
        var highMid = 0f
        var i = 0
        while (i + 1 < interleaved.size) {
            val l = interleaved[i].toFloat()
            val r = interleaved[i + 1].toFloat()
            val mid = (l + r) * 0.5f
            val side = (l - r) * 0.5f

            bassMid += alphaBass * (mid - bassMid)
            highMid += alphaHigh * (mid - highMid)
            val vocalBandMid = highMid - bassMid
            val airMid = mid - highMid

            val (outL, outR) = when (mode) {
                VocalIsolationMode.KARAOKE_ACCOMPANIMENT -> {
                    val suppressedMid = bassMid + airMid + vocalBandMid * (1f - k)
                    (suppressedMid + side) to (suppressedMid - side)
                }
                VocalIsolationMode.VOCAL_SOLO -> {
                    val energyMid = abs(vocalBandMid)
                    val energySide = abs(side)
                    val centerWeight = if (energyMid + energySide > 1f) {
                        (energyMid / (energyMid + energySide * 1.4f)).coerceIn(0f, 1f)
                    } else 0f
                    val vocal = vocalBandMid * (0.25f + 0.75f * centerWeight) * (1f + 0.25f * k)
                    val dryMix = 1f - k
                    (vocal * k + l * dryMix) to (vocal * k + r * dryMix)
                }
                VocalIsolationMode.ORIGINAL -> l to r
            }
            out[i] = outL.roundToInt().coerceIn(-32768, 32767).toShort()
            out[i + 1] = outR.roundToInt().coerceIn(-32768, 32767).toShort()
            i += 2
        }
        return out
    }

    /**
     * Universal WAV decoder supporting 8/16/24/32-bit PCM (`formatTag == 1`),
     * 32-bit IEEE Float (`formatTag == 3`), and `WAVE_FORMAT_EXTENSIBLE` (`0xFFFE`).
     */
    fun decodeUniversalWav(wavBytes: ByteArray): Result<DecodedWavAudio> = runCatching {
        require(wavBytes.size >= 44 &&
            String(wavBytes, 0, 4, StandardCharsets.US_ASCII) == "RIFF" &&
            String(wavBytes, 8, 4, StandardCharsets.US_ASCII) == "WAVE"
        ) { "无效的 WAV RIFF 容器" }

        var formatTag = 1
        var channels = 2
        var sampleRate = 44100
        var bitsPerSample = 16
        var isFloat = false
        var dataOffset = -1
        var dataSize = 0

        var pos = 12
        while (pos + 8 <= wavBytes.size) {
            val id = String(wavBytes, pos, 4, StandardCharsets.US_ASCII)
            val sz = readLe32Int(wavBytes, pos + 4)
            pos += 8
            if (sz < 0 || pos + sz > wavBytes.size) break
            when (id) {
                "fmt " -> if (sz >= 16) {
                    formatTag = (wavBytes[pos].toInt() and 0xFF) or ((wavBytes[pos + 1].toInt() and 0xFF) shl 8)
                    channels = ((wavBytes[pos + 2].toInt() and 0xFF) or ((wavBytes[pos + 3].toInt() and 0xFF) shl 8)).coerceIn(1, 8)
                    sampleRate = readLe32Int(wavBytes, pos + 4).coerceIn(8000, 384000)
                    bitsPerSample = (wavBytes[pos + 14].toInt() and 0xFF) or ((wavBytes[pos + 15].toInt() and 0xFF) shl 8)
                    isFloat = formatTag == 3
                    if (formatTag == 0xFFFE && sz >= 40) {
                        val subTag = (wavBytes[pos + 24].toInt() and 0xFF) or ((wavBytes[pos + 25].toInt() and 0xFF) shl 8)
                        isFloat = subTag == 3
                        formatTag = subTag
                    }
                    require(formatTag == 1 || formatTag == 3) { "不支持的 WAV 编码格式: 0x${formatTag.toString(16)}" }
                }
                "data" -> {
                    dataOffset = pos
                    dataSize = sz
                    break
                }
            }
            pos += sz + (sz and 1)
        }
        require(dataOffset >= 0 && dataSize > 0) { "WAV 文件缺少有效音频数据块" }

        val bytesPerSample = max(1, bitsPerSample / 8)
        val frameStride = bytesPerSample * channels
        val totalFrames = dataSize / frameStride
        val stereo = ShortArray(totalFrames * 2)

        fun readSampleNorm(byteIdx: Int): Float = when {
            isFloat && bitsPerSample == 32 -> ByteBuffer.wrap(wavBytes, byteIdx, 4).order(ByteOrder.LITTLE_ENDIAN).float.coerceIn(-1f, 1f)
            bitsPerSample == 8 -> (((wavBytes[byteIdx].toInt() and 0xFF) - 128) / 128f).coerceIn(-1f, 1f)
            bitsPerSample == 16 -> {
                val s = ((wavBytes[byteIdx].toInt() and 0xFF) or ((wavBytes[byteIdx + 1].toInt() and 0xFF) shl 8)).toShort()
                s / 32768f
            }
            bitsPerSample == 24 -> {
                var v = (wavBytes[byteIdx].toInt() and 0xFF) or
                    ((wavBytes[byteIdx + 1].toInt() and 0xFF) shl 8) or
                    ((wavBytes[byteIdx + 2].toInt() and 0xFF) shl 16)
                if ((v and 0x800000) != 0) v = v or 0xFF000000.toInt()
                (v / 8388608f).coerceIn(-1f, 1f)
            }
            bitsPerSample == 32 -> (readLe32Int(wavBytes, byteIdx) / 2147483648f).coerceIn(-1f, 1f)
            else -> 0f
        }

        for (f in 0 until totalFrames) {
            val base = dataOffset + f * frameStride
            val l = readSampleNorm(base)
            val r = if (channels >= 2) readSampleNorm(base + bytesPerSample) else l
            stereo[f * 2] = (l * 32767f).roundToInt().coerceIn(-32768, 32767).toShort()
            stereo[f * 2 + 1] = (r * 32767f).roundToInt().coerceIn(-32768, 32767).toShort()
        }
        DecodedWavAudio(sampleRate, channels, bitsPerSample, isFloat, stereo)
    }

    fun encodeStereoWav16(interleavedStereo: ShortArray, sampleRateHz: Int = 44100): ByteArray {
        val dataBytes = interleavedStereo.size * 2
        val out = ByteArrayOutputStream(44 + dataBytes)
        out.write("RIFF".toByteArray(StandardCharsets.US_ASCII))
        out.write(le32Bytes(36 + dataBytes))
        out.write("WAVE".toByteArray(StandardCharsets.US_ASCII))
        out.write("fmt ".toByteArray(StandardCharsets.US_ASCII))
        out.write(le32Bytes(16))
        out.write(byteArrayOf(1, 0, 2, 0)) // PCM, 2ch
        out.write(le32Bytes(sampleRateHz))
        out.write(le32Bytes(sampleRateHz * 4))
        out.write(byteArrayOf(4, 0, 16, 0))
        out.write("data".toByteArray(StandardCharsets.US_ASCII))
        out.write(le32Bytes(dataBytes))
        val bb = ByteBuffer.allocate(dataBytes).order(ByteOrder.LITTLE_ENDIAN)
        for (s in interleavedStereo) bb.putShort(s)
        out.write(bb.array())
        return out.toByteArray()
    }

    fun isolateVocalsFromWavBytes(
        wavBytes: ByteArray,
        mode: VocalIsolationMode,
        strength: Float = 0.92f
    ): Result<ByteArray> = runCatching {
        val decoded = decodeUniversalWav(wavBytes).getOrThrow()
        val processed = processStereoPcm16(decoded.stereoPcm16, decoded.sampleRateHz, mode, strength)
        encodeStereoWav16(processed, decoded.sampleRateHz)
    }
}

// ============================================================================
// Part C: Word-Level Karaoke Sweep + ±0.1s Lyrics Offset Engine
// ============================================================================

object KaraokeWordSweepEngine {
    const val OFFSET_STEP_MS: Long = 100L
    const val MAX_OFFSET_MS: Long = 30_000L

    private val LINE_TS_REGEX = Regex("""\[(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?\]""")
    private val WORD_TS_REGEX = Regex("""<(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?>([^<\n]*)""")
    private val ASS_K_REGEX = Regex("""\{\\[kK][fo]?(\d+)\}([^{]*)""")

    fun adjustLyricsOffsetMs(currentOffsetMs: Long, deltaStepsOf100Ms: Int): Long =
        (currentOffsetMs + deltaStepsOf100Ms * OFFSET_STEP_MS).coerceIn(-MAX_OFFSET_MS, MAX_OFFSET_MS)

    fun formatOffsetBadge(offsetMs: Long): String {
        val sec = offsetMs / 1000.0
        val sign = if (offsetMs > 0) "+" else ""
        return String.format(Locale.US, "%s%.1fs", sign, sec)
    }

    fun parseEnhancedKaraokeLyrics(raw: String): List<KaraokeLyricLine> {
        val lines = raw.replace("\r\n", "\n").split('\n')
        val parsed = mutableListOf<KaraokeLyricLine>()

        for ((lineNo, rawLine) in lines.withIndex()) {
            val trimmed = rawLine.trim()
            if (trimmed.isEmpty()) continue

            // ASS karaoke format: Dialogue: ...,{\k35}Hel{\k40}lo
            if (trimmed.startsWith("Dialogue:", ignoreCase = true) && ASS_K_REGEX.containsMatchIn(trimmed)) {
                val fields = trimmed.substringAfter(':').trim().split(',', limit = 10)
                if (fields.size >= 10) {
                    val startMs = SubtitleStudyEngine.parseTimestampToMs(fields[1])
                    val endMs = SubtitleStudyEngine.parseTimestampToMs(fields[2])
                    val words = mutableListOf<KaraokeWordSpan>()
                    var curMs = startMs
                    val fullSb = StringBuilder()
                    for (m in ASS_K_REGEX.findAll(fields[9])) {
                        val cs = m.groupValues[1].toLongOrNull() ?: 20L
                        val txt = m.groupValues[2]
                        val durMs = max(30L, cs * 10L)
                        words.add(KaraokeWordSpan(txt, curMs, curMs + durMs))
                        fullSb.append(txt)
                        curMs += durMs
                    }
                    if (words.isNotEmpty()) {
                        parsed.add(KaraokeLyricLine("ass_k_$lineNo", startMs, max(endMs, curMs), fullSb.toString().trim(), "", words))
                    }
                }
                continue
            }

            // Enhanced LRC: [00:12.30]<00:12.30>Hello <00:12.80>World
            val lineMatch = LINE_TS_REGEX.find(trimmed) ?: continue
            val lineStartMs = parseTagMs(lineMatch)
            val body = trimmed.substring(lineMatch.range.last + 1).trim()
            if (body.isEmpty()) continue

            val wordMatches = WORD_TS_REGEX.findAll(body).toList()
            if (wordMatches.isNotEmpty()) {
                val words = mutableListOf<KaraokeWordSpan>()
                val sb = StringBuilder()
                for (i in wordMatches.indices) {
                    val m = wordMatches[i]
                    val wStart = parseAngleTagMs(m)
                    val wEnd = if (i + 1 < wordMatches.size) parseAngleTagMs(wordMatches[i + 1]) else wStart + 600L
                    val txt = m.groupValues[4]
                    if (txt.isNotEmpty()) {
                        words.add(KaraokeWordSpan(txt, wStart, max(wStart + 50L, wEnd)))
                        sb.append(txt)
                    }
                }
                parsed.add(
                    KaraokeLyricLine(
                        id = "elrc_$lineNo",
                        startMs = lineStartMs,
                        endMs = words.lastOrNull()?.endMs ?: (lineStartMs + 3000L),
                        fullText = sb.toString().trim(),
                        words = words
                    )
                )
            } else {
                // Standard LRC -> synthesize proportional syllable/character spans once next line start is known
                parsed.add(
                    KaraokeLyricLine(
                        id = "lrc_$lineNo",
                        startMs = lineStartMs,
                        endMs = lineStartMs + 3500L,
                        fullText = body,
                        words = emptyList()
                    )
                )
            }
        }

        val sorted = parsed.sortedBy { it.startMs }
        return sorted.mapIndexed { idx, line ->
            val nextStart = if (idx + 1 < sorted.size) sorted[idx + 1].startMs else line.startMs + 3500L
            val resolvedEnd = if (line.words.isNotEmpty()) max(line.endMs, line.startMs + 250L) else max(line.startMs + 400L, nextStart)
            val finalWords = if (line.words.isNotEmpty()) {
                line.words
            } else {
                synthesizeWordSpans(line.fullText, line.startMs, resolvedEnd)
            }
            line.copy(endMs = resolvedEnd, words = finalWords)
        }
    }

    fun evaluateKaraokeSweep(
        lines: List<KaraokeLyricLine>,
        playbackPositionMs: Long,
        lyricsOffsetMs: Long
    ): KaraokeSweepState {
        val effMs = playbackPositionMs - lyricsOffsetMs
        if (lines.isEmpty()) return KaraokeSweepState(-1, -1, 0f, 0f, effMs)
        val lineIdx = lines.indexOfLast { effMs >= it.startMs }
        if (lineIdx < 0) return KaraokeSweepState(-1, -1, 0f, 0f, effMs)
        val line = lines[lineIdx]
        val lineDur = max(1L, line.endMs - line.startMs).toFloat()
        val lineProg = ((effMs - line.startMs).toFloat() / lineDur).coerceIn(0f, 1f)

        val wordIdx = line.words.indexOfLast { effMs >= it.startMs }
        if (wordIdx < 0) return KaraokeSweepState(lineIdx, 0, lineProg, 0f, effMs)
        val word = line.words[wordIdx]
        val wordDur = max(1L, word.endMs - word.startMs).toFloat()
        val wordProg = ((effMs - word.startMs).toFloat() / wordDur).coerceIn(0f, 1f)
        return KaraokeSweepState(lineIdx, wordIdx, lineProg, wordProg, effMs)
    }

    private fun synthesizeWordSpans(text: String, startMs: Long, endMs: Long): List<KaraokeWordSpan> {
        val tokens = Regex("""[A-Za-z0-9'’-]+\s*|[^\sA-Za-z0-9]\s*""").findAll(text).map { it.value }.toList()
        if (tokens.isEmpty()) return listOf(KaraokeWordSpan(text, startMs, endMs))
        val totalSpan = max(100L, endMs - startMs)
        val weights = tokens.map { max(1, it.trim().length) }
        val totalWeight = weights.sum().coerceAtLeast(1)
        var cursor = startMs
        return tokens.mapIndexed { i, tok ->
            val wDur = if (i == tokens.lastIndex) max(40L, endMs - cursor) else max(40L, (totalSpan * weights[i]) / totalWeight)
            val sp = KaraokeWordSpan(tok, cursor, cursor + wDur)
            cursor += wDur
            sp
        }
    }

    private fun parseTagMs(m: MatchResult): Long = computeTagMs(m.groupValues[1], m.groupValues[2], m.groupValues[3])
    private fun parseAngleTagMs(m: MatchResult): Long = computeTagMs(m.groupValues[1], m.groupValues[2], m.groupValues[3])

    private fun computeTagMs(minStr: String, secStr: String, fracStr: String): Long {
        val mins = minStr.toLongOrNull() ?: 0L
        val secs = secStr.toLongOrNull() ?: 0L
        val ms = when (fracStr.length) {
            1 -> (fracStr.toLongOrNull() ?: 0L) * 100L
            2 -> (fracStr.toLongOrNull() ?: 0L) * 10L
            3 -> fracStr.toLongOrNull() ?: 0L
            else -> 0L
        }
        return mins * 60_000L + secs * 1000L + ms
    }
}

// ============================================================================
// Part D: MP3 (ID3v2) / FLAC (Vorbis Comment) / M4A (ilst) Tag & Lyrics Editor
// ============================================================================

object AudioMetadataTagEditor {
    fun readTags(bytes: ByteArray, fileNameHint: String = ""): Result<AudioMetadataTags> = runCatching {
        val ext = fileNameHint.substringAfterLast('.', "").lowercase(Locale.ROOT)
        when {
            bytes.size >= 4 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "fLaC" -> readFlacTags(bytes)
            bytes.size >= 12 && String(bytes, 4, 4, StandardCharsets.US_ASCII) == "ftyp" -> readM4aTags(bytes)
            bytes.size >= 4 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "OggS" -> readOggOrOpusTags(bytes)
            bytes.size >= 12 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "RIFF" &&
                String(bytes, 8, 4, StandardCharsets.US_ASCII) == "WAVE" -> readWavTags(bytes)
            ext == "ape" || ext == "wv" || hasApeV2Footer(bytes) ||
                (bytes.size >= 4 && (String(bytes, 0, 4, StandardCharsets.US_ASCII) == "MAC " || String(bytes, 0, 4, StandardCharsets.US_ASCII) == "wvpk")) ->
                readApeV2Tags(bytes, if (ext == "wv" || (bytes.size >= 4 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "wvpk")) "WV" else "APE")
            bytes.size >= 10 && String(bytes, 0, 3, StandardCharsets.US_ASCII) == "ID3" -> readMp3Id3v2Tags(bytes)
            else -> AudioMetadataTags(format = ext.uppercase(Locale.ROOT).ifBlank { "MP3" })
        }
    }

    fun writeTags(bytes: ByteArray, tags: AudioMetadataTags, fileNameHint: String = ""): Result<ByteArray> = runCatching {
        val ext = fileNameHint.substringAfterLast('.', "").lowercase(Locale.ROOT)
        when {
            bytes.size >= 4 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "fLaC" -> writeFlacTags(bytes, tags)
            bytes.size >= 12 && String(bytes, 4, 4, StandardCharsets.US_ASCII) == "ftyp" -> writeM4aTags(bytes, tags)
            bytes.size >= 4 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "OggS" -> writeOggOrOpusTags(bytes, tags)
            bytes.size >= 12 && String(bytes, 0, 4, StandardCharsets.US_ASCII) == "RIFF" &&
                String(bytes, 8, 4, StandardCharsets.US_ASCII) == "WAVE" -> writeWavTags(bytes, tags)
            ext == "ape" || ext == "wv" || hasApeV2Footer(bytes) ||
                (bytes.size >= 4 && (String(bytes, 0, 4, StandardCharsets.US_ASCII) == "MAC " || String(bytes, 0, 4, StandardCharsets.US_ASCII) == "wvpk")) ->
                writeApeV2Tags(bytes, tags)
            else -> writeMp3Id3v2Tags(bytes, tags)
        }
    }

    // --- OGG (Vorbis Comment) & OPUS (OpusTags) with exact Ogg CRC32 ---
    private val OGG_CRC_TABLE: IntArray by lazy {
        IntArray(256) { i ->
            var r = i shl 24
            for (k in 0 until 8) {
                r = if ((r and 0x80000000.toInt()) != 0) (r shl 1) xor 0x04C11DB7 else (r shl 1)
            }
            r
        }
    }

    private fun computeOggCrc32(page: ByteArray, start: Int, len: Int): Int {
        var crc = 0
        for (i in 0 until len) {
            val b = if (i in 22..25) 0 else (page[start + i].toInt() and 0xFF)
            crc = (crc shl 8) xor OGG_CRC_TABLE[((crc ushr 24) xor b) and 0xFF]
        }
        return crc
    }

    private fun readOggOrOpusTags(bytes: ByteArray): AudioMetadataTags {
        var pos = 0
        var format = "OGG"
        var title = ""; var artist = ""; var album = ""; var year = ""; var lyrics = ""
        while (pos + 27 <= bytes.size && String(bytes, pos, 4, StandardCharsets.US_ASCII) == "OggS") {
            val segCount = bytes[pos + 26].toInt() and 0xFF
            val hdrLen = 27 + segCount
            if (pos + hdrLen > bytes.size) break
            var bodyLen = 0
            for (s in 0 until segCount) bodyLen += bytes[pos + 27 + s].toInt() and 0xFF
            val bodyStart = pos + hdrLen
            if (bodyStart + bodyLen > bytes.size) break

            val isOpusTags = bodyLen >= 8 && String(bytes, bodyStart, 8, StandardCharsets.US_ASCII) == "OpusTags"
            val isVorbisComment = bodyLen >= 7 && bytes[bodyStart] == 0x03.toByte() &&
                String(bytes, bodyStart + 1, 6, StandardCharsets.US_ASCII) == "vorbis"
            if (isOpusTags) format = "OPUS"
            if (isOpusTags || isVorbisComment) {
                var bp = bodyStart + if (isOpusTags) 8 else 7
                val bEnd = bodyStart + bodyLen
                if (bp + 4 <= bEnd) {
                    val vLen = readLe32Int(bytes, bp); bp += 4 + max(0, vLen)
                    if (bp + 4 <= bEnd) {
                        val cnt = readLe32Int(bytes, bp); bp += 4
                        for (i in 0 until cnt) {
                            if (bp + 4 > bEnd) break
                            val cLen = readLe32Int(bytes, bp); bp += 4
                            if (cLen < 0 || bp + cLen > bEnd) break
                            val kv = String(bytes, bp, cLen, StandardCharsets.UTF_8)
                            bp += cLen
                            val eq = kv.indexOf('=')
                            if (eq > 0) {
                                when (kv.substring(0, eq).uppercase(Locale.ROOT)) {
                                    "TITLE" -> title = kv.substring(eq + 1)
                                    "ARTIST" -> artist = kv.substring(eq + 1)
                                    "ALBUM" -> album = kv.substring(eq + 1)
                                    "DATE", "YEAR" -> year = kv.substring(eq + 1)
                                    "LYRICS", "UNSYNCEDLYRICS" -> lyrics = kv.substring(eq + 1)
                                }
                            }
                        }
                    }
                }
                break
            }
            pos = bodyStart + bodyLen
        }
        return AudioMetadataTags(format, title, artist, album, year, lyrics)
    }

    private fun writeOggOrOpusTags(bytes: ByteArray, tags: AudioMetadataTags): ByteArray {
        val out = ByteArrayOutputStream(bytes.size + 512)
        var pos = 0
        var replaced = false
        while (pos + 27 <= bytes.size && String(bytes, pos, 4, StandardCharsets.US_ASCII) == "OggS") {
            val segCount = bytes[pos + 26].toInt() and 0xFF
            val hdrLen = 27 + segCount
            if (pos + hdrLen > bytes.size) { out.write(bytes, pos, bytes.size - pos); break }
            var bodyLen = 0
            for (s in 0 until segCount) bodyLen += bytes[pos + 27 + s].toInt() and 0xFF
            val bodyStart = pos + hdrLen
            val pageEnd = bodyStart + bodyLen
            if (pageEnd > bytes.size) { out.write(bytes, pos, bytes.size - pos); break }

            val isOpusTags = bodyLen >= 8 && String(bytes, bodyStart, 8, StandardCharsets.US_ASCII) == "OpusTags"
            val isVorbisComment = bodyLen >= 7 && bytes[bodyStart] == 0x03.toByte() &&
                String(bytes, bodyStart + 1, 6, StandardCharsets.US_ASCII) == "vorbis"

            if (!replaced && (isOpusTags || isVorbisComment)) {
                replaced = true
                val comments = buildList {
                    if (tags.title.isNotEmpty()) add("TITLE=${tags.title}")
                    if (tags.artist.isNotEmpty()) add("ARTIST=${tags.artist}")
                    if (tags.album.isNotEmpty()) add("ALBUM=${tags.album}")
                    if (tags.year.isNotEmpty()) add("DATE=${tags.year}")
                    if (tags.lyrics.isNotEmpty()) add("LYRICS=${tags.lyrics}")
                }
                val newBody = ByteArrayOutputStream().apply {
                    if (isOpusTags) write("OpusTags".toByteArray(StandardCharsets.US_ASCII))
                    else { write(0x03); write("vorbis".toByteArray(StandardCharsets.US_ASCII)) }
                    val vendor = "PinShot".toByteArray(StandardCharsets.UTF_8)
                    write(le32Bytes(vendor.size)); write(vendor)
                    write(le32Bytes(comments.size))
                    for (c in comments) { val cb = c.toByteArray(StandardCharsets.UTF_8); write(le32Bytes(cb.size)); write(cb) }
                    if (isVorbisComment) write(1) // framing bit
                }.toByteArray()

                val lacing = ByteArrayOutputStream()
                var rem = newBody.size
                while (rem >= 255) { lacing.write(255); rem -= 255 }
                lacing.write(rem)
                val laceBytes = lacing.toByteArray()

                val page = ByteArrayOutputStream(27 + laceBytes.size + newBody.size).apply {
                    write(bytes, pos, 22) // OggS header up to CRC
                    write(ByteArray(4))   // zero CRC placeholder
                    write(laceBytes.size)
                    write(laceBytes)
                    write(newBody)
                }.toByteArray()
                val crc = computeOggCrc32(page, 0, page.size)
                System.arraycopy(le32Bytes(crc), 0, page, 22, 4)
                out.write(page)
            } else {
                out.write(bytes, pos, pageEnd - pos)
            }
            pos = pageEnd
        }
        if (pos < bytes.size) out.write(bytes, pos, bytes.size - pos)
        return out.toByteArray()
    }

    // --- WAV (RIFF LIST-INFO + id3 ID3v2.4 USLT) ---
    private fun readWavTags(bytes: ByteArray): AudioMetadataTags {
        var title = ""; var artist = ""; var album = ""; var year = ""; var lyrics = ""
        var pos = 12
        while (pos + 8 <= bytes.size) {
            val id = String(bytes, pos, 4, StandardCharsets.US_ASCII)
            val sz = readLe32Int(bytes, pos + 4)
            pos += 8
            if (sz < 0 || pos + sz > bytes.size) break
            if (id == "LIST" && sz >= 4 && String(bytes, pos, 4, StandardCharsets.US_ASCII) == "INFO") {
                var ip = pos + 4
                val iEnd = pos + sz
                while (ip + 8 <= iEnd) {
                    val subId = String(bytes, ip, 4, StandardCharsets.US_ASCII)
                    val subSz = readLe32Int(bytes, ip + 4)
                    ip += 8
                    if (subSz < 0 || ip + subSz > iEnd) break
                    val txt = String(bytes, ip, subSz, StandardCharsets.UTF_8).trim('\u0000', ' ')
                    when (subId) {
                        "INAM" -> title = txt
                        "IART" -> artist = txt
                        "IPRD" -> album = txt
                        "ICRD" -> year = txt
                    }
                    ip += subSz + (subSz and 1)
                }
            } else if ((id.equals("id3 ", ignoreCase = true) || id == "ID3 ") && sz >= 10) {
                val id3 = readMp3Id3v2Tags(bytes.copyOfRange(pos, pos + sz))
                if (title.isEmpty()) title = id3.title
                if (artist.isEmpty()) artist = id3.artist
                if (album.isEmpty()) album = id3.album
                if (year.isEmpty()) year = id3.year
                if (id3.lyrics.isNotEmpty()) lyrics = id3.lyrics
            }
            pos += sz + (sz and 1)
        }
        return AudioMetadataTags("WAV", title, artist, album, year, lyrics)
    }

    private fun writeWavTags(bytes: ByteArray, tags: AudioMetadataTags): ByteArray {
        val body = ByteArrayOutputStream(bytes.size + 512)
        var pos = 12
        while (pos + 8 <= bytes.size) {
            val id = String(bytes, pos, 4, StandardCharsets.US_ASCII)
            val sz = readLe32Int(bytes, pos + 4)
            val padded = sz + (sz and 1)
            if (sz < 0 || pos + 8 + padded > bytes.size) break
            val isOldInfo = id == "LIST" && sz >= 4 && String(bytes, pos + 8, 4, StandardCharsets.US_ASCII) == "INFO"
            val isOldId3 = id.equals("id3 ", ignoreCase = true)
            if (!isOldInfo && !isOldId3) {
                body.write(bytes, pos, 8 + padded)
            }
            pos += 8 + padded
        }

        // Write LIST-INFO chunk
        val infoBody = ByteArrayOutputStream().apply {
            write("INFO".toByteArray(StandardCharsets.US_ASCII))
            fun addInfo(fourCc: String, value: String) {
                if (value.isEmpty()) return
                val payload = value.toByteArray(StandardCharsets.UTF_8) + byteArrayOf(0)
                write(fourCc.toByteArray(StandardCharsets.US_ASCII))
                write(le32Bytes(payload.size))
                write(payload)
                if ((payload.size and 1) == 1) write(0)
            }
            addInfo("INAM", tags.title)
            addInfo("IART", tags.artist)
            addInfo("IPRD", tags.album)
            addInfo("ICRD", tags.year)
        }.toByteArray()
        if (infoBody.size > 4) {
            body.write("LIST".toByteArray(StandardCharsets.US_ASCII))
            body.write(le32Bytes(infoBody.size))
            body.write(infoBody)
            if ((infoBody.size and 1) == 1) body.write(0)
        }

        // Write `id3 ` ID3v2.4 chunk carrying full UTF-8 metadata + USLT embedded LRC lyrics
        val id3Chunk = writeMp3Id3v2Tags(ByteArray(0), tags)
        body.write("id3 ".toByteArray(StandardCharsets.US_ASCII))
        body.write(le32Bytes(id3Chunk.size))
        body.write(id3Chunk)
        if ((id3Chunk.size and 1) == 1) body.write(0)

        val bodyArr = body.toByteArray()
        return ByteArrayOutputStream(12 + bodyArr.size).apply {
            write("RIFF".toByteArray(StandardCharsets.US_ASCII))
            write(le32Bytes(4 + bodyArr.size))
            write("WAVE".toByteArray(StandardCharsets.US_ASCII))
            write(bodyArr)
        }.toByteArray()
    }

    // --- APE & WavPack (.ape / .wv) APEv2 Header/Footer Tag Read & Write ---
    private fun hasApeV2Footer(bytes: ByteArray): Boolean =
        bytes.size >= 32 && String(bytes, bytes.size - 32, 8, StandardCharsets.US_ASCII) == "APETAGEX"

    private fun readApeV2Tags(bytes: ByteArray, formatLabel: String): AudioMetadataTags {
        if (!hasApeV2Footer(bytes)) return AudioMetadataTags(format = formatLabel)
        val footerOff = bytes.size - 32
        val tagSize = readLe32Int(bytes, footerOff + 12) // items + footer (32)
        val itemCount = readLe32Int(bytes, footerOff + 16).coerceIn(0, 512)
        val itemsStart = bytes.size - tagSize
        if (itemsStart < 0 || itemsStart > footerOff) return AudioMetadataTags(format = formatLabel)

        var pos = itemsStart
        var title = ""; var artist = ""; var album = ""; var year = ""; var lyrics = ""
        for (i in 0 until itemCount) {
            if (pos + 9 > footerOff) break
            val valLen = readLe32Int(bytes, pos)
            pos += 8 // skip size + flags
            var keyEnd = pos
            while (keyEnd < footerOff && bytes[keyEnd] != 0.toByte()) keyEnd++
            val key = String(bytes, pos, keyEnd - pos, StandardCharsets.US_ASCII).uppercase(Locale.ROOT)
            pos = keyEnd + 1
            if (valLen < 0 || pos + valLen > footerOff) break
            val value = String(bytes, pos, valLen, StandardCharsets.UTF_8)
            pos += valLen
            when (key) {
                "TITLE" -> title = value
                "ARTIST" -> artist = value
                "ALBUM" -> album = value
                "YEAR", "DATE" -> year = value
                "LYRICS", "UNSYNCEDLYRICS" -> lyrics = value
            }
        }
        return AudioMetadataTags(formatLabel, title, artist, album, year, lyrics)
    }

    private fun writeApeV2Tags(bytes: ByteArray, tags: AudioMetadataTags): ByteArray {
        // Strip existing APEv2 tag (footer + items + optional 32-byte header)
        var audioLen = bytes.size
        if (hasApeV2Footer(bytes)) {
            val footerOff = bytes.size - 32
            val tagSize = readLe32Int(bytes, footerOff + 12)
            val flags = readLe32Int(bytes, footerOff + 20)
            val hasHeader = (flags and (1 shl 31)) != 0
            val totalTag = tagSize + if (hasHeader) 32 else 0
            if (totalTag in 32..bytes.size) audioLen = bytes.size - totalTag
        }

        val items = buildList {
            if (tags.title.isNotEmpty()) add("Title" to tags.title)
            if (tags.artist.isNotEmpty()) add("Artist" to tags.artist)
            if (tags.album.isNotEmpty()) add("Album" to tags.album)
            if (tags.year.isNotEmpty()) add("Year" to tags.year)
            if (tags.lyrics.isNotEmpty()) add("Lyrics" to tags.lyrics)
        }
        val itemsOut = ByteArrayOutputStream()
        for ((k, v) in items) {
            val vb = v.toByteArray(StandardCharsets.UTF_8)
            itemsOut.write(le32Bytes(vb.size))
            itemsOut.write(le32Bytes(0)) // UTF-8 text item
            itemsOut.write(k.toByteArray(StandardCharsets.US_ASCII))
            itemsOut.write(0)
            itemsOut.write(vb)
        }
        val itemsBytes = itemsOut.toByteArray()
        val tagSize = itemsBytes.size + 32
        fun buildHeaderOrFooter(isHeader: Boolean): ByteArray {
            val flags = (1 shl 31) or (if (isHeader) (1 shl 29) else 0)
            return ByteArrayOutputStream(32).apply {
                write("APETAGEX".toByteArray(StandardCharsets.US_ASCII))
                write(le32Bytes(2000))
                write(le32Bytes(tagSize))
                write(le32Bytes(items.size))
                write(le32Bytes(flags))
                write(ByteArray(8))
            }.toByteArray()
        }
        return ByteArrayOutputStream(audioLen + 64 + itemsBytes.size).apply {
            write(bytes, 0, audioLen)
            write(buildHeaderOrFooter(isHeader = true))
            write(itemsBytes)
            write(buildHeaderOrFooter(isHeader = false))
        }.toByteArray()
    }

    // --- MP3 ID3v2.3 ---
    private fun readMp3Id3v2Tags(bytes: ByteArray): AudioMetadataTags {
        val tagSize = decodeSyncSafe32(bytes, 6)
        val end = min(bytes.size, 10 + tagSize)
        var pos = 10
        var title = ""; var artist = ""; var album = ""; var year = ""; var lyrics = ""
        while (pos + 10 <= end) {
            val id = String(bytes, pos, 4, StandardCharsets.US_ASCII)
            if (id[0] == '\u0000') break
            val frameLen = readBe32(bytes, pos + 4)
            pos += 10
            if (frameLen <= 0 || pos + frameLen > end) break
            val payload = bytes.copyOfRange(pos, pos + frameLen)
            pos += frameLen
            when (id) {
                "TIT2" -> title = decodeId3Text(payload)
                "TPE1" -> artist = decodeId3Text(payload)
                "TALB" -> album = decodeId3Text(payload)
                "TYER", "TDRC" -> year = decodeId3Text(payload)
                "USLT" -> lyrics = decodeId3Uslt(payload)
            }
        }
        return AudioMetadataTags("MP3", title, artist, album, year, lyrics)
    }

    private fun writeMp3Id3v2Tags(bytes: ByteArray, tags: AudioMetadataTags): ByteArray {
        val audioOffset = if (bytes.size >= 10 && String(bytes, 0, 3, StandardCharsets.US_ASCII) == "ID3") {
            min(bytes.size, 10 + decodeSyncSafe32(bytes, 6))
        } else 0
        val frames = ByteArrayOutputStream()
        fun addTextFrame(id: String, value: String) {
            if (value.isEmpty()) return
            val strBytes = value.toByteArray(StandardCharsets.UTF_8)
            val payload = ByteArray(1 + strBytes.size)
            payload[0] = 3 // UTF-8
            System.arraycopy(strBytes, 0, payload, 1, strBytes.size)
            frames.write(id.toByteArray(StandardCharsets.US_ASCII))
            frames.write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(payload.size).array())
            frames.write(0); frames.write(0)
            frames.write(payload)
        }
        addTextFrame("TIT2", tags.title)
        addTextFrame("TPE1", tags.artist)
        addTextFrame("TALB", tags.album)
        addTextFrame("TYER", tags.year)
        if (tags.lyrics.isNotEmpty()) {
            val lyrBytes = tags.lyrics.toByteArray(StandardCharsets.UTF_8)
            val uslt = ByteArrayOutputStream().apply {
                write(3) // UTF-8
                write("und".toByteArray(StandardCharsets.US_ASCII))
                write(0) // empty descriptor null terminator
                write(lyrBytes)
            }.toByteArray()
            frames.write("USLT".toByteArray(StandardCharsets.US_ASCII))
            frames.write(ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(uslt.size).array())
            frames.write(0); frames.write(0)
            frames.write(uslt)
        }
        val body = frames.toByteArray()
        val out = ByteArrayOutputStream(10 + body.size + (bytes.size - audioOffset))
        out.write("ID3".toByteArray(StandardCharsets.US_ASCII))
        out.write(4); out.write(0); out.write(0) // ID3v2.4
        out.write(encodeSyncSafe32(body.size))
        out.write(body)
        out.write(bytes, audioOffset, bytes.size - audioOffset)
        return out.toByteArray()
    }

    // --- FLAC VORBIS_COMMENT ---
    private fun readFlacTags(bytes: ByteArray): AudioMetadataTags {
        var pos = 4
        var title = ""; var artist = ""; var album = ""; var year = ""; var lyrics = ""
        while (pos + 4 <= bytes.size) {
            val header = bytes[pos].toInt() and 0xFF
            val isLast = (header and 0x80) != 0
            val blockType = header and 0x7F
            val len = ((bytes[pos + 1].toInt() and 0xFF) shl 16) or
                ((bytes[pos + 2].toInt() and 0xFF) shl 8) or
                (bytes[pos + 3].toInt() and 0xFF)
            pos += 4
            if (pos + len > bytes.size) break
            if (blockType == 4) { // VORBIS_COMMENT
                val block = bytes.copyOfRange(pos, pos + len)
                var bp = 0
                if (bp + 4 <= block.size) {
                    val vendorLen = readLe32Int(block, bp); bp += 4 + max(0, vendorLen)
                    if (bp + 4 <= block.size) {
                        val count = readLe32Int(block, bp); bp += 4
                        for (i in 0 until count) {
                            if (bp + 4 > block.size) break
                            val cLen = readLe32Int(block, bp); bp += 4
                            if (cLen < 0 || bp + cLen > block.size) break
                            val entry = String(block, bp, cLen, StandardCharsets.UTF_8)
                            bp += cLen
                            val eq = entry.indexOf('=')
                            if (eq > 0) {
                                val k = entry.substring(0, eq).uppercase(Locale.ROOT)
                                val v = entry.substring(eq + 1)
                                when (k) {
                                    "TITLE" -> title = v
                                    "ARTIST" -> artist = v
                                    "ALBUM" -> album = v
                                    "DATE", "YEAR" -> year = v
                                    "LYRICS", "UNSYNCEDLYRICS" -> lyrics = v
                                }
                            }
                        }
                    }
                }
            }
            pos += len
            if (isLast) break
        }
        return AudioMetadataTags("FLAC", title, artist, album, year, lyrics)
    }

    private fun writeFlacTags(bytes: ByteArray, tags: AudioMetadataTags): ByteArray {
        val preservedBlocks = mutableListOf<Pair<Int, ByteArray>>()
        var pos = 4
        while (pos + 4 <= bytes.size) {
            val header = bytes[pos].toInt() and 0xFF
            val isLast = (header and 0x80) != 0
            val blockType = header and 0x7F
            val len = ((bytes[pos + 1].toInt() and 0xFF) shl 16) or
                ((bytes[pos + 2].toInt() and 0xFF) shl 8) or
                (bytes[pos + 3].toInt() and 0xFF)
            pos += 4
            if (pos + len > bytes.size) break
            if (blockType != 4) {
                preservedBlocks.add(blockType to bytes.copyOfRange(pos, pos + len))
            }
            pos += len
            if (isLast) break
        }
        val audioTail = if (pos < bytes.size) bytes.copyOfRange(pos, bytes.size) else ByteArray(0)

        val comments = mutableListOf<String>()
        if (tags.title.isNotEmpty()) comments.add("TITLE=${tags.title}")
        if (tags.artist.isNotEmpty()) comments.add("ARTIST=${tags.artist}")
        if (tags.album.isNotEmpty()) comments.add("ALBUM=${tags.album}")
        if (tags.year.isNotEmpty()) comments.add("DATE=${tags.year}")
        if (tags.lyrics.isNotEmpty()) comments.add("LYRICS=${tags.lyrics}")

        val vc = ByteArrayOutputStream()
        val vendor = "PinShot".toByteArray(StandardCharsets.UTF_8)
        vc.write(le32Bytes(vendor.size))
        vc.write(vendor)
        vc.write(le32Bytes(comments.size))
        for (c in comments) {
            val cb = c.toByteArray(StandardCharsets.UTF_8)
            vc.write(le32Bytes(cb.size))
            vc.write(cb)
        }
        preservedBlocks.add(4 to vc.toByteArray())

        val out = ByteArrayOutputStream()
        out.write("fLaC".toByteArray(StandardCharsets.US_ASCII))
        for ((idx, pair) in preservedBlocks.withIndex()) {
            val isLastBit = if (idx == preservedBlocks.lastIndex) 0x80 else 0x00
            out.write(isLastBit or (pair.first and 0x7F))
            val len = pair.second.size
            out.write((len ushr 16) and 0xFF)
            out.write((len ushr 8) and 0xFF)
            out.write(len and 0xFF)
            out.write(pair.second)
        }
        out.write(audioTail)
        return out.toByteArray()
    }

    // --- M4A MP4 ilst ---
    private fun readM4aTags(bytes: ByteArray): AudioMetadataTags {
        var title = ""; var artist = ""; var album = ""; var year = ""; var lyrics = ""
        fun scan(start: Int, end: Int, depth: Int) {
            if (depth > 8) return
            var p = start
            while (p + 8 <= end) {
                val sz = readBe32(bytes, p)
                if (sz < 8 || p + sz > end) break
                val atom = String(bytes, p + 4, 4, StandardCharsets.ISO_8859_1)
                val bStart = p + 8
                val bEnd = p + sz
                when (atom) {
                    "moov", "udta", "ilst" -> scan(bStart, bEnd, depth + 1)
                    "meta" -> if (bStart + 4 <= bEnd) scan(bStart + 4, bEnd, depth + 1)
                    "\u00A9nam" -> title = extractMp4DataText(bytes, bStart, bEnd)
                    "\u00A9ART" -> artist = extractMp4DataText(bytes, bStart, bEnd)
                    "\u00A9alb" -> album = extractMp4DataText(bytes, bStart, bEnd)
                    "\u00A9day" -> year = extractMp4DataText(bytes, bStart, bEnd)
                    "\u00A9lyr" -> lyrics = extractMp4DataText(bytes, bStart, bEnd)
                }
                p = bEnd
            }
        }
        scan(0, bytes.size, 0)
        return AudioMetadataTags("M4A", title, artist, album, year, lyrics)
    }

    private fun writeM4aTags(bytes: ByteArray, tags: AudioMetadataTags): ByteArray {
        fun makeIlstAtom(fourCc: String, value: String): ByteArray {
            if (value.isEmpty()) return ByteArray(0)
            val utf8 = value.toByteArray(StandardCharsets.UTF_8)
            val dataAtom = ByteArrayOutputStream().apply {
                write(be32Bytes(16 + utf8.size))
                write("data".toByteArray(StandardCharsets.US_ASCII))
                write(be32Bytes(1)) // UTF-8 indicator
                write(be32Bytes(0))
                write(utf8)
            }.toByteArray()
            return ByteArrayOutputStream().apply {
                write(be32Bytes(8 + dataAtom.size))
                write(fourCc.toByteArray(StandardCharsets.ISO_8859_1))
                write(dataAtom)
            }.toByteArray()
        }
        val ilstBody = ByteArrayOutputStream().apply {
            write(makeIlstAtom("\u00A9nam", tags.title))
            write(makeIlstAtom("\u00A9ART", tags.artist))
            write(makeIlstAtom("\u00A9alb", tags.album))
            write(makeIlstAtom("\u00A9day", tags.year))
            write(makeIlstAtom("\u00A9lyr", tags.lyrics))
        }.toByteArray()
        val ilstAtom = wrapMp4Atom("ilst", ilstBody)
        val metaBody = ByteArrayOutputStream().apply {
            write(be32Bytes(0)) // fullbox version/flags
            write(ilstAtom)
        }.toByteArray()
        val udtaAtom = wrapMp4Atom("udta", wrapMp4Atom("meta", metaBody))

        // Rebuild top-level boxes replacing udta inside moov (or creating moov if minimal stub)
        val out = ByteArrayOutputStream()
        var foundMoov = false
        var p = 0
        while (p + 8 <= bytes.size) {
            val sz = readBe32(bytes, p)
            if (sz < 8 || p + sz > bytes.size) break
            val type = String(bytes, p + 4, 4, StandardCharsets.ISO_8859_1)
            if (type == "moov") {
                foundMoov = true
                val moovChildren = ByteArrayOutputStream()
                var cp = p + 8
                val cEnd = p + sz
                while (cp + 8 <= cEnd) {
                    val csz = readBe32(bytes, cp)
                    if (csz < 8 || cp + csz > cEnd) break
                    val ctype = String(bytes, cp + 4, 4, StandardCharsets.ISO_8859_1)
                    if (ctype != "udta") moovChildren.write(bytes, cp, csz)
                    cp += csz
                }
                moovChildren.write(udtaAtom)
                out.write(wrapMp4Atom("moov", moovChildren.toByteArray()))
            } else {
                out.write(bytes, p, sz)
            }
            p += sz
        }
        if (!foundMoov) {
            out.write(wrapMp4Atom("moov", udtaAtom))
        }
        return out.toByteArray()
    }

    private fun extractMp4DataText(bytes: ByteArray, start: Int, end: Int): String {
        var p = start
        while (p + 16 <= end) {
            val sz = readBe32(bytes, p)
            if (sz < 16 || p + sz > end) break
            val type = String(bytes, p + 4, 4, StandardCharsets.US_ASCII)
            if (type == "data") {
                return String(bytes, p + 16, sz - 16, StandardCharsets.UTF_8)
            }
            p += sz
        }
        return ""
    }

    private fun wrapMp4Atom(type: String, body: ByteArray): ByteArray = ByteArrayOutputStream().apply {
        write(be32Bytes(8 + body.size))
        write(type.toByteArray(StandardCharsets.ISO_8859_1))
        write(body)
    }.toByteArray()

    private fun decodeId3Text(payload: ByteArray): String {
        if (payload.isEmpty()) return ""
        val enc = payload[0].toInt() and 0xFF
        val data = payload.copyOfRange(1, payload.size)
        return when (enc) {
            1 -> String(data, StandardCharsets.UTF_16).trim('\u0000')
            2 -> String(data, StandardCharsets.UTF_16BE).trim('\u0000')
            3 -> String(data, StandardCharsets.UTF_8).trim('\u0000')
            else -> String(data, StandardCharsets.ISO_8859_1).trim('\u0000')
        }
    }

    private fun decodeId3Uslt(payload: ByteArray): String {
        if (payload.size < 5) return ""
        val enc = payload[0].toInt() and 0xFF
        var pos = 4 // skip encoding + 3-byte lang
        while (pos < payload.size && payload[pos] != 0.toByte()) pos++
        if (pos < payload.size) pos++
        if (enc == 1 && pos < payload.size && payload[pos] == 0.toByte()) pos++
        val textBytes = payload.copyOfRange(min(pos, payload.size), payload.size)
        return when (enc) {
            1 -> String(textBytes, StandardCharsets.UTF_16).trim('\u0000')
            3 -> String(textBytes, StandardCharsets.UTF_8).trim('\u0000')
            else -> String(textBytes, StandardCharsets.ISO_8859_1).trim('\u0000')
        }
    }

    private fun decodeSyncSafe32(b: ByteArray, off: Int): Int =
        ((b[off].toInt() and 0x7F) shl 21) or
            ((b[off + 1].toInt() and 0x7F) shl 14) or
            ((b[off + 2].toInt() and 0x7F) shl 7) or
            (b[off + 3].toInt() and 0x7F)

    private fun encodeSyncSafe32(v: Int): ByteArray = byteArrayOf(
        ((v ushr 21) and 0x7F).toByte(),
        ((v ushr 14) and 0x7F).toByte(),
        ((v ushr 7) and 0x7F).toByte(),
        (v and 0x7F).toByte()
    )
}

// ============================================================================
// Part E: Blu-ray PGS (.sup) Binary Graphic Subtitle Parser
// ============================================================================

object PgsSupSubtitleParser {
    fun parseSupStream(bytes: ByteArray): Result<List<PgsSubtitleFrame>> = runCatching {
        val frames = mutableListOf<PgsSubtitleFrame>()
        val palette = Array(256) { byteArrayOf(0, 0, 0, 0) } // RGBA
        var curPtsMs = 0L
        var objW = 0
        var objH = 0
        var objX = 0
        var objY = 0
        var rleData = ByteArray(0)
        var hasCompositionObj = false

        var pos = 0
        while (pos + 13 <= bytes.size) {
            if (bytes[pos] != 0x50.toByte() || bytes[pos + 1] != 0x47.toByte()) {
                pos++
                continue
            }
            val pts90k = readBe32Unsigned(bytes, pos + 2)
            val segType = bytes[pos + 10].toInt() and 0xFF
            val segSize = readBe16(bytes, pos + 11)
            pos += 13
            if (pos + segSize > bytes.size) break
            val payload = bytes.copyOfRange(pos, pos + segSize)
            pos += segSize

            when (segType) {
                0x16 -> { // PCS
                    curPtsMs = pts90k / 90L
                    hasCompositionObj = payload.size >= 11 && (payload[10].toInt() and 0xFF) > 0
                    if (hasCompositionObj && payload.size >= 19) {
                        objX = readBe16(payload, 15)
                        objY = readBe16(payload, 17)
                    }
                }
                0x14 -> { // PDS (Palette Definition Segment: ID, Ver, then 5-byte entries: idx, Y, Cr, Cb, Alpha)
                    var pp = 2
                    while (pp + 5 <= payload.size) {
                        val idx = payload[pp].toInt() and 0xFF
                        val y = (payload[pp + 1].toInt() and 0xFF).toFloat()
                        val cr = (payload[pp + 2].toInt() and 0xFF).toFloat() - 128f
                        val cb = (payload[pp + 3].toInt() and 0xFF).toFloat() - 128f
                        val a = payload[pp + 4].toInt() and 0xFF
                        val r = (y + 1.402f * cr).roundToInt().coerceIn(0, 255)
                        val g = (y - 0.344136f * cb - 0.714136f * cr).roundToInt().coerceIn(0, 255)
                        val b = (y + 1.772f * cb).roundToInt().coerceIn(0, 255)
                        palette[idx] = byteArrayOf(r.toByte(), g.toByte(), b.toByte(), a.toByte())
                        pp += 5
                    }
                }
                0x15 -> { // ODS (Object Definition Segment)
                    if (payload.size >= 11) {
                        objW = readBe16(payload, 7)
                        objH = readBe16(payload, 9)
                        rleData = payload.copyOfRange(11, payload.size)
                    }
                }
                0x80 -> { // END Display Set
                    if (!hasCompositionObj || objW <= 0 || objH <= 0) {
                        frames.add(PgsSubtitleFrame(curPtsMs, 0, 0, 0, 0, ByteArray(0), isClearScreen = true))
                    } else {
                        val rgba = decodePgsRleBitmap(rleData, objW, objH, palette)
                        frames.add(PgsSubtitleFrame(curPtsMs, objW, objH, objX, objY, rgba, isClearScreen = false))
                    }
                    objW = 0; objH = 0; rleData = ByteArray(0)
                }
            }
        }
        frames
    }

    private fun decodePgsRleBitmap(rle: ByteArray, w: Int, h: Int, palette: Array<ByteArray>): ByteArray {
        val rgba = ByteArray(w * h * 4)
        var x = 0
        var y = 0
        var i = 0
        fun putPixels(colorIdx: Int, count: Int) {
            val col = palette[colorIdx and 0xFF]
            for (k in 0 until count) {
                if (x >= w || y >= h) break
                val dst = (y * w + x) * 4
                rgba[dst] = col[0]; rgba[dst + 1] = col[1]; rgba[dst + 2] = col[2]; rgba[dst + 3] = col[3]
                x++
            }
        }
        while (i < rle.size && y < h) {
            val b = rle[i++].toInt() and 0xFF
            if (b != 0) {
                putPixels(b, 1)
            } else {
                if (i >= rle.size) break
                val flag = rle[i++].toInt() and 0xFF
                if (flag == 0) {
                    x = 0
                    y++
                } else {
                    val mode = flag ushr 6
                    val low6 = flag and 0x3F
                    when (mode) {
                        0 -> putPixels(0, low6)
                        1 -> if (i < rle.size) {
                            val len = (low6 shl 8) or (rle[i++].toInt() and 0xFF)
                            putPixels(0, len)
                        }
                        2 -> if (i < rle.size) {
                            val color = rle[i++].toInt() and 0xFF
                            putPixels(color, low6)
                        }
                        3 -> if (i + 1 < rle.size) {
                            val len = (low6 shl 8) or (rle[i++].toInt() and 0xFF)
                            val color = rle[i++].toInt() and 0xFF
                            putPixels(color, len)
                        }
                    }
                }
            }
        }
        return rgba
    }

    fun buildSyntheticSupPacket(ptsMs: Long, width: Int, height: Int): ByteArray {
        val out = ByteArrayOutputStream()
        fun writeSeg(type: Int, payload: ByteArray) {
            out.write(0x50); out.write(0x47)
            out.write(be32Bytes((ptsMs * 90L).toInt()))
            out.write(be32Bytes(0))
            out.write(type)
            out.write((payload.size ushr 8) and 0xFF)
            out.write(payload.size and 0xFF)
            out.write(payload)
        }
        // PCS (19 bytes with 1 object at 100, 900)
        val pcs = ByteArray(19)
        pcs[0] = 0x07; pcs[1] = 0x80.toByte() // 1920
        pcs[2] = 0x04; pcs[3] = 0x38 // 1080
        pcs[10] = 1 // 1 composition object
        pcs[15] = 0x00; pcs[16] = 100
        pcs[17] = 0x03; pcs[18] = 0x84.toByte() // 900
        writeSeg(0x16, pcs)
        // PDS: index 1 = pure white opaque (Y=235, Cr=128, Cb=128, A=255)
        writeSeg(0x14, byteArrayOf(0, 0, 1, 235.toByte(), 128.toByte(), 128.toByte(), 255.toByte()))
        // ODS: width x height solid color index 1
        val rle = ByteArrayOutputStream()
        for (row in 0 until height) {
            rle.write(0x00)
            rle.write(0x80 or min(63, width))
            rle.write(1)
            rle.write(0x00); rle.write(0x00)
        }
        val rleBytes = rle.toByteArray()
        val ods = ByteArrayOutputStream().apply {
            write(0); write(0); write(0); write(0xC0)
            val dataLen = 4 + rleBytes.size
            write((dataLen ushr 16) and 0xFF); write((dataLen ushr 8) and 0xFF); write(dataLen and 0xFF)
            write((width ushr 8) and 0xFF); write(width and 0xFF)
            write((height ushr 8) and 0xFF); write(height and 0xFF)
            write(rleBytes)
        }.toByteArray()
        writeSeg(0x15, ods)
        writeSeg(0x80, ByteArray(0))
        return out.toByteArray()
    }
}

// ============================================================================
// Part F: HDR10 (PQ ST.2084) & HLG -> SDR Tone Mapping LUT & Pixel Filter
// ============================================================================

object HdrToneMappingEngine {
    private const val PQ_M1 = 0.1593017578125
    private const val PQ_M2 = 78.84375
    private const val PQ_C1 = 0.8359375
    private const val PQ_C2 = 18.8515625
    private const val PQ_C3 = 18.6875

    fun pqEotfToLinearNits(signal01: Double): Double {
        val e = signal01.coerceIn(0.0, 1.0)
        val p = e.pow(1.0 / PQ_M2)
        val num = max(0.0, p - PQ_C1)
        val den = max(1e-9, PQ_C2 - PQ_C3 * p)
        return (num / den).pow(1.0 / PQ_M1) * 10_000.0
    }

    fun hlgEotfToLinearNits(signal01: Double, peakNits: Double = 1000.0): Double {
        val e = signal01.coerceIn(0.0, 1.0)
        val a = 0.17883277
        val b = 1.0 - 4.0 * a
        val c = 0.5 - a * kotlin.math.ln(4.0 * a)
        val scene = if (e <= 0.5) (e * e) / 3.0 else (kotlin.math.exp((e - c) / a) + b) / 12.0
        return scene.pow(1.2) * peakNits
    }

    fun linearToSrgb01(linear: Double): Double {
        val c = linear.coerceIn(0.0, 1.0)
        return if (c <= 0.0031308) 12.92 * c else 1.055 * c.pow(1.0 / 2.4) - 0.055
    }

    fun applyToneCurve(x: Double, preset: ToneMapCurvePreset): Double {
        val v = max(0.0, x)
        return when (preset) {
            ToneMapCurvePreset.ACES_FILMIC -> {
                val a = 2.51; val b = 0.03; val c = 2.43; val d = 0.59; val e = 0.14
                ((v * (a * v + b)) / (v * (c * v + d) + e)).coerceIn(0.0, 1.0)
            }
            ToneMapCurvePreset.HABLE_UNCHARTED -> {
                fun hable(u: Double): Double =
                    ((u * (0.15 * u + 0.05) + 0.004) / (u * (0.15 * u + 0.50) + 0.06)) - 0.02 / 0.30
                (hable(v * 2.0) / hable(11.2)).coerceIn(0.0, 1.0)
            }
            ToneMapCurvePreset.REINHARD_BALANCED -> (v / (1.0 + v)).coerceIn(0.0, 1.0)
        }
    }

    fun buildToneMappingLut1D(
        transfer: HdrTransferMode = HdrTransferMode.HDR10_PQ,
        curve: ToneMapCurvePreset = ToneMapCurvePreset.ACES_FILMIC,
        sdrTargetNits: Double = 203.0,
        size: Int = 256
    ): IntArray {
        val n = max(16, size)
        return IntArray(n) { i ->
            val norm = i.toDouble() / (n - 1).toDouble()
            val nits = when (transfer) {
                HdrTransferMode.HDR10_PQ -> pqEotfToLinearNits(norm)
                HdrTransferMode.HLG -> hlgEotfToLinearNits(norm)
            }
            val mappedLin = applyToneCurve(nits / max(80.0, sdrTargetNits), curve)
            (linearToSrgb01(mappedLin) * 255.0).roundToInt().coerceIn(0, 255)
        }
    }

    fun toneMapRgbaBuffer(
        input: RgbaImageBuffer,
        transfer: HdrTransferMode = HdrTransferMode.HDR10_PQ,
        curve: ToneMapCurvePreset = ToneMapCurvePreset.ACES_FILMIC,
        sdrTargetNits: Double = 203.0
    ): RgbaImageBuffer {
        val out = ByteArray(input.rgba.size)
        val total = input.width * input.height
        val safeTarget = max(80.0, sdrTargetNits)
        for (px in 0 until total) {
            val rIn = (input.rgba[px * 4].toInt() and 0xFF) / 255.0
            val gIn = (input.rgba[px * 4 + 1].toInt() and 0xFF) / 255.0
            val bIn = (input.rgba[px * 4 + 2].toInt() and 0xFF) / 255.0
            val rNits = if (transfer == HdrTransferMode.HDR10_PQ) pqEotfToLinearNits(rIn) else hlgEotfToLinearNits(rIn)
            val gNits = if (transfer == HdrTransferMode.HDR10_PQ) pqEotfToLinearNits(gIn) else hlgEotfToLinearNits(gIn)
            val bNits = if (transfer == HdrTransferMode.HDR10_PQ) pqEotfToLinearNits(bIn) else hlgEotfToLinearNits(bIn)

            // BT.2020 -> BT.709 linear gamut conversion
            val r709 = max(0.0, 1.6605 * rNits - 0.5876 * gNits - 0.0728 * bNits) / safeTarget
            val g709 = max(0.0, -0.1246 * rNits + 1.1329 * gNits - 0.0083 * bNits) / safeTarget
            val b709 = max(0.0, -0.0182 * rNits - 0.1006 * gNits + 1.1187 * bNits) / safeTarget

            val rOut = (linearToSrgb01(applyToneCurve(r709, curve)) * 255.0).roundToInt().coerceIn(0, 255)
            val gOut = (linearToSrgb01(applyToneCurve(g709, curve)) * 255.0).roundToInt().coerceIn(0, 255)
            val bOut = (linearToSrgb01(applyToneCurve(b709, curve)) * 255.0).roundToInt().coerceIn(0, 255)

            out[px * 4] = rOut.toByte()
            out[px * 4 + 1] = gOut.toByte()
            out[px * 4 + 2] = bOut.toByte()
            out[px * 4 + 3] = input.rgba[px * 4 + 3]
        }
        return RgbaImageBuffer(out, input.width, input.height)
    }
}

// ============================================================================
// Private Binary Helpers
// ============================================================================

private fun readBe16(b: ByteArray, off: Int): Int =
    ((b[off].toInt() and 0xFF) shl 8) or (b[off + 1].toInt() and 0xFF)

private fun readBe32(b: ByteArray, off: Int): Int =
    ((b[off].toInt() and 0xFF) shl 24) or
        ((b[off + 1].toInt() and 0xFF) shl 16) or
        ((b[off + 2].toInt() and 0xFF) shl 8) or
        (b[off + 3].toInt() and 0xFF)

private fun readBe32Unsigned(b: ByteArray, off: Int): Long =
    readBe32(b, off).toLong() and 0xFFFFFFFFL

private fun readLe32Int(b: ByteArray, off: Int): Int =
    (b[off].toInt() and 0xFF) or
        ((b[off + 1].toInt() and 0xFF) shl 8) or
        ((b[off + 2].toInt() and 0xFF) shl 16) or
        ((b[off + 3].toInt() and 0xFF) shl 24)

private fun le32Bytes(v: Int): ByteArray = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(v).array()
private fun be32Bytes(v: Int): ByteArray = ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(v).array()

typealias AudioTagAndLyricsV17 = AudioMetadataTagEditor

object CloudVaultAndKaraokeV17Engine {
    fun isVaultFileExtensionAllowed(fileName: String): Boolean =
        CloudVaultV17Client.isVaultFileExtensionAllowed(fileName)

    fun guessVaultMimeType(fileName: String): String =
        CloudVaultV17Client.guessVaultMimeType(fileName)

    /**
     * Pre-validates a Cloud Vault upload filename and returns a clear user-facing rejection reason if disallowed.
     */
    fun validateVaultUploadFileName(fileName: String): Result<String> {
        val clean = fileName.trim()
        val ext = clean.substringAfterLast('.', "").lowercase(Locale.ROOT)
        if (clean.isEmpty() || !clean.contains('.') || ext.isEmpty()) {
            return Result.failure(IllegalArgumentException("所选文件缺少可识别的文件扩展名，请确认文件格式后再上传"))
        }
        if (!isVaultFileExtensionAllowed(clean)) {
            return Result.failure(
                IllegalArgumentException(
                    "云文档空间暂不支持上传 .$ext 类型文件，请选择常用文档、图片、设计稿、压缩包或音视频文件"
                )
            )
        }
        return Result.success(guessVaultMimeType(clean))
    }

    fun decodeUniversalWav(wavBytes: ByteArray): Result<DecodedWavAudio> =
        VocalIsolationDspEngine.decodeUniversalWav(wavBytes)

    fun isolateVocalsFromWavBytes(
        wavBytes: ByteArray,
        mode: VocalIsolationMode,
        strength: Float = 0.92f
    ): Result<ByteArray> = VocalIsolationDspEngine.isolateVocalsFromWavBytes(wavBytes, mode, strength)

    fun readTags(bytes: ByteArray, fileNameHint: String = ""): Result<AudioMetadataTags> =
        AudioTagAndLyricsV17.readTags(bytes, fileNameHint)

    fun writeTags(bytes: ByteArray, tags: AudioMetadataTags, fileNameHint: String = ""): Result<ByteArray> =
        AudioTagAndLyricsV17.writeTags(bytes, tags, fileNameHint)
}
