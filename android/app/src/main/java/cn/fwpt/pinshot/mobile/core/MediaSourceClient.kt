package cn.fwpt.pinshot.mobile.core

import android.content.ContentUris
import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.MediaStore
import jcifs.CIFSContext
import jcifs.config.PropertyConfiguration
import jcifs.context.BaseContext
import jcifs.smb.NtlmPasswordAuthenticator
import jcifs.smb.SmbFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Credentials
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import org.json.JSONArray
import org.json.JSONObject
import org.w3c.dom.Element
import org.xml.sax.InputSource
import java.io.ByteArrayOutputStream
import java.io.StringReader
import java.net.URLDecoder
import java.net.URLEncoder
import java.util.Locale
import java.util.Properties
import java.util.concurrent.TimeUnit
import javax.xml.parsers.DocumentBuilderFactory

enum class MediaSourceKind(val wireName: String, val label: String) {
    LOCAL_DEVICE("local_folder", "本机音视频"),
    WEB_DAV("web_dav", "WebDAV / 群晖 / 飞牛 / 极空间"),
    SMB("smb", "SMB2/SMB3 局域网 NAS"),
    EMBY("emby", "Emby 媒体库"),
    JELLYFIN("jellyfin", "Jellyfin 媒体库"),
    CLOUD_ALIST("cloud_alist", "网盘聚合（OpenList/AList 阿里/百度/115/天翼）"),
    ALIYUN_DRIVE("aliyun_drive", "阿里云盘（官方直连 / WebDAV）"),
    BAIDU_NETDISK("baidu_netdisk", "百度网盘（官方直连 / WebDAV）"),
    QUARK_DRIVE("quark_drive", "夸克网盘（官方接口 / WebDAV）"),
    TIANYI_CLOUD("tianyi_cloud", "天翼云盘（官方接口 / WebDAV）"),
    DRIVE_115("drive_115", "115 网盘（官方接口 / WebDAV）"),
    GOOGLE_DRIVE("google_drive", "Google Drive（官方直连）"),
    DROPBOX("dropbox", "Dropbox（官方直连）"),
    ONE_DRIVE("one_drive", "OneDrive / 网盘直连");

    companion object {
        fun fromWireOrName(raw: String?): MediaSourceKind {
            val cleaned = raw?.trim().orEmpty()
            if (cleaned.isEmpty()) return WEB_DAV
            entries.firstOrNull { it.name.equals(cleaned, ignoreCase = true) }?.let { return it }
            entries.firstOrNull { it.wireName.equals(cleaned, ignoreCase = true) }?.let { return it }
            return when (cleaned.lowercase(Locale.ROOT)) {
                "aliyun", "alipan", "aliyundrive" -> ALIYUN_DRIVE
                "baidu", "baidupan", "baidu_pan" -> BAIDU_NETDISK
                "quark", "quark_pan" -> QUARK_DRIVE
                "tianyi", "189", "cloud189", "tianyi_drive" -> TIANYI_CLOUD
                "115", "115_drive", "pan115" -> DRIVE_115
                "gdrive", "google", "google_drive" -> GOOGLE_DRIVE
                "dropbox", "dbx" -> DROPBOX
                "webdav" -> WEB_DAV
                "alist", "openlist" -> CLOUD_ALIST
                else -> WEB_DAV
            }
        }
    }
}

data class MediaSourcePreset(
    val id: String,
    val name: String,
    val kind: MediaSourceKind,
    val endpointPlaceholder: String,
    val rootPlaceholder: String,
    val hint: String
)

data class MediaSourceConfig(
    val id: String,
    val name: String,
    val kind: MediaSourceKind,
    val endpoint: String,
    val rootPath: String = "/",
    val username: String = "",
    val secret: String = "",
    val tmdbApiKey: String = "",
    val itemCount: Int = 0
)

data class MediaPosterItem(
    val id: String,
    val sourceId: String,
    val sourceKind: MediaSourceKind,
    val title: String,
    val mediaType: ScrapedMediaType,
    val assetKind: MediaAssetKind,
    val year: Int? = null,
    val season: Int? = null,
    val episode: Int? = null,
    val rating: Double = 0.0,
    val overview: String = "",
    val playUri: String,
    val fileName: String,
    val extension: String,
    val resolution: String = "",
    val hdrTag: String = "",
    val audioTag: String = "",
    val posterUrl: String = "",
    val subtitleUrl: String = "",
    val authHeader: String = "",
    val smbUsername: String = "",
    val smbPassword: String = ""
)

data class RemoteDirEntry(
    val name: String,
    val path: String,
    val isDirectory: Boolean,
    val sizeBytes: Long = 0L,
    val assetKind: MediaAssetKind = MediaAssetKind.UNKNOWN
)

object MediaSourceClient {
    val PRESETS: List<MediaSourcePreset> = listOf(
        MediaSourcePreset(
            id = "preset_webdav",
            name = "NAS WebDAV（群晖 / 飞牛 / 极空间）",
            kind = MediaSourceKind.WEB_DAV,
            endpointPlaceholder = "https://nas.local:5006",
            rootPlaceholder = "/Movies",
            hint = "支持群晖、威联通、飞牛 fnOS、极空间、坚果云等标准 WebDAV，自动匹配封面与外挂字幕"
        ),
        MediaSourcePreset(
            id = "preset_smb",
            name = "SMB2 / SMB3 局域网共享",
            kind = MediaSourceKind.SMB,
            endpointPlaceholder = "smb://192.168.1.10/Media/",
            rootPlaceholder = "/",
            hint = "原生局域网共享直连 Windows / NAS 目录，支持 MKV/4K 原盘随机拖动播放"
        ),
        MediaSourcePreset(
            id = "preset_emby",
            name = "Emby 私人影院",
            kind = MediaSourceKind.EMBY,
            endpointPlaceholder = "http://192.168.1.10:8096",
            rootPlaceholder = "/",
            hint = "填写服务器地址与 API Key，直接同步海报墙、简介、评分、多音轨与双语字幕"
        ),
        MediaSourcePreset(
            id = "preset_jellyfin",
            name = "Jellyfin 媒体服务器",
            kind = MediaSourceKind.JELLYFIN,
            endpointPlaceholder = "http://192.168.1.10:8096",
            rootPlaceholder = "/",
            hint = "原生兼容 Jellyfin REST API，免转码原画串流并同步外挂字幕"
        ),
        MediaSourcePreset(
            id = "preset_alist",
            name = "网盘聚合（OpenList / AList 多网盘）",
            kind = MediaSourceKind.CLOUD_ALIST,
            endpointPlaceholder = "http://192.168.1.10:5244/dav",
            rootPlaceholder = "/网盘文档",
            hint = "通过 OpenList / AList WebDAV 挂载各大主流网盘，自动匹配封面并支持文档双向读写"
        ),
        MediaSourcePreset(
            id = "preset_aliyun",
            name = "阿里云盘（官方直连 / WebDAV）",
            kind = MediaSourceKind.ALIYUN_DRIVE,
            endpointPlaceholder = "https://openapi.alipan.com",
            rootPlaceholder = "/",
            hint = "地址填 https://openapi.alipan.com 且密码栏填授权 Access Token 即可官方直连；也可填自建 WebDAV 桥接地址"
        ),
        MediaSourcePreset(
            id = "preset_baidu",
            name = "百度网盘（官方直连 / WebDAV）",
            kind = MediaSourceKind.BAIDU_NETDISK,
            endpointPlaceholder = "https://pan.baidu.com",
            rootPlaceholder = "/apps/PinShot",
            hint = "地址填 https://pan.baidu.com 且密码栏填授权 Access Token 即可直连浏览、下载与上传文档；也可填 WebDAV 桥接地址"
        ),
        MediaSourcePreset(
            id = "preset_quark",
            name = "夸克网盘（官方直连 / WebDAV）",
            kind = MediaSourceKind.QUARK_DRIVE,
            endpointPlaceholder = "https://drive-pc.quark.cn",
            rootPlaceholder = "/",
            hint = "支持填入夸克授权 Token 直连，或填 OpenList/AList 挂载的 WebDAV 地址浏览与互转文档"
        ),
        MediaSourcePreset(
            id = "preset_tianyi",
            name = "天翼云盘（官方直连 / WebDAV）",
            kind = MediaSourceKind.TIANYI_CLOUD,
            endpointPlaceholder = "https://cloud.189.cn",
            rootPlaceholder = "/",
            hint = "支持天翼云盘 OAuth 访问令牌直连或标准 WebDAV 网关读写文档"
        ),
        MediaSourcePreset(
            id = "preset_115",
            name = "115 网盘（官方直连 / WebDAV）",
            kind = MediaSourceKind.DRIVE_115,
            endpointPlaceholder = "https://proapi.115.com",
            rootPlaceholder = "/",
            hint = "支持 115 开放平台 Access Token 直连或 WebDAV 挂载读取文件与文档"
        ),
        MediaSourcePreset(
            id = "preset_gdrive",
            name = "Google Drive（官方直连）",
            kind = MediaSourceKind.GOOGLE_DRIVE,
            endpointPlaceholder = "https://www.googleapis.com/drive/v3",
            rootPlaceholder = "/",
            hint = "使用 OAuth 2.0 授权登录或 Bearer Token 直连 Google Drive 浏览、下载与回传文档"
        ),
        MediaSourcePreset(
            id = "preset_dropbox",
            name = "Dropbox（官方直连）",
            kind = MediaSourceKind.DROPBOX,
            endpointPlaceholder = "https://api.dropboxapi.com/2",
            rootPlaceholder = "/",
            hint = "使用 OAuth 2.0 授权或 Access Token 直连 Dropbox 双向同步文档"
        )
    )

    private const val MAX_RESPONSE_BYTES = 8 * 1024 * 1024
    private const val MAX_TMDB_LOOKUPS_PER_SCRAPE = 25
    private val SAFE_EMBY_ID_REGEX = Regex("""^[A-Za-z0-9_-]{1,128}$""")
    private val HTTP_SCHEME_PREFIX_REGEX = Regex("""^https?://[^/]+""", RegexOption.IGNORE_CASE)

    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(12, TimeUnit.SECONDS)
        .readTimeout(25, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .callTimeout(30, TimeUnit.SECONDS)
        .followRedirects(false)
        .followSslRedirects(false)
        .build()

    private fun readBoundedBody(resp: Response, maxBytes: Int = MAX_RESPONSE_BYTES): String {
        val body = resp.body ?: return ""
        val declared = body.contentLength()
        if (declared > maxBytes.toLong()) {
            error("服务端响应体积超出安全上限 (${declared / 1024 / 1024} MB)")
        }
        val out = ByteArrayOutputStream()
        body.byteStream().use { input ->
            val buf = ByteArray(16 * 1024)
            var total = 0
            while (true) {
                val n = input.read(buf)
                if (n <= 0) break
                total += n
                if (total > maxBytes) error("服务端响应体积超出安全上限")
                out.write(buf, 0, n)
            }
        }
        return out.toString(Charsets.UTF_8.name())
    }

    private fun executeSameOriginRequest(req: Request, maxHops: Int = 3): Response {
        var current = req
        val initialOrigin = current.url.let { "${it.scheme}://${it.host}:${it.port}" }
        for (hop in 0..maxHops) {
            val resp = httpClient.newCall(current).execute()
            if (resp.code !in setOf(301, 302, 303, 307, 308)) {
                return resp
            }
            val location = resp.header("Location")
            resp.close()
            if (location.isNullOrBlank() || hop == maxHops) {
                error("HTTP 重定向无效或次数过多")
            }
            val nextUrl = current.url.resolve(location) ?: error("重定向地址无效")
            val nextOrigin = "${nextUrl.scheme}://${nextUrl.host}:${nextUrl.port}"
            if (!nextOrigin.equals(initialOrigin, ignoreCase = true)) {
                error("已拦截跨源重定向以防凭据泄露")
            }
            current = current.newBuilder().url(nextUrl).build()
        }
        error("HTTP 重定向超出限制")
    }

    private fun containsPathTraversal(raw: String): Boolean {
        if (raw.contains('\u0000') || raw.contains('\r') || raw.contains('\n')) return true
        val lower = raw.lowercase(Locale.ROOT)
        if ("%2e" in lower || "%2f" in lower || "%5c" in lower) return true
        val normalized = raw.replace('\\', '/')
        return normalized.split('/').any { it == ".." }
    }

    private fun requireValidHttpEndpoint(raw: String): okhttp3.HttpUrl {
        val url = raw.trim().toHttpUrlOrNull()
            ?: error("服务器地址无效，请输入合法的 http:// 或 https:// 地址")
        if (url.scheme !in setOf("http", "https")) {
            error("仅支持 http:// 或 https:// 媒体服务地址")
        }
        return url
    }

    private fun buildWebDavUrl(baseUrl: okhttp3.HttpUrl, rawPath: String, trailingSlash: Boolean): String {
        val builder = baseUrl.newBuilder()
        // Replace path segments cleanly when rawPath is absolute relative to host
        val cleanSegments = rawPath.replace('\\', '/').split('/').filter { it.isNotEmpty() }
        for (seg in cleanSegments) {
            if (seg == ".." || seg == ".") error("检测到非法路径遍历片段")
        }
        val b = okhttp3.HttpUrl.Builder()
            .scheme(baseUrl.scheme)
            .host(baseUrl.host)
            .port(baseUrl.port)
        cleanSegments.forEach { b.addPathSegment(it) }
        if (trailingSlash) {
            b.addPathSegment("")
        }
        return b.build().toString()
    }

    fun normalizeSmbUrl(raw: String): String {
        val trimmed = raw.trim()
        if (trimmed.isEmpty() || containsPathTraversal(trimmed)) return ""
        val slashNorm = trimmed.replace('\\', '/')
        val withScheme = when {
            slashNorm.startsWith("smb://", ignoreCase = true) -> "smb://" + slashNorm.substring(6).trimStart('/')
            slashNorm.startsWith("//") -> "smb://" + slashNorm.trimStart('/')
            else -> "smb://$slashNorm"
        }
        val body = withScheme.removePrefix("smb://").trimEnd('/')
        val segments = body.split('/').filter { it.isNotEmpty() }
        if (segments.size < 2 || segments.any { it == ".." || it == "." }) return ""
        return "smb://" + segments.joinToString("/") + "/"
    }

    fun buildEmbyItemsUrl(baseEndpoint: String, userId: String): String {
        val base = baseEndpoint.trim().trimEnd('/')
        if (!SAFE_EMBY_ID_REGEX.matches(userId)) {
            error("Emby/Jellyfin 用户 ID 格式非法")
        }
        return "$base/Users/$userId/Items?Recursive=true&IncludeItemTypes=Movie,Episode,Video,Audio&Fields=Overview,Path,ProductionYear,CommunityRating,MediaSources&Limit=300"
    }

    fun buildEmbyStreamUrl(baseEndpoint: String, itemId: String, isAudio: Boolean, @Suppress("UNUSED_PARAMETER") apiKey: String = ""): String {
        val base = baseEndpoint.trim().trimEnd('/')
        if (!SAFE_EMBY_ID_REGEX.matches(itemId)) {
            error("Emby/Jellyfin 媒体项 ID 格式非法")
        }
        val segment = if (isAudio) "Audio" else "Videos"
        // Authenticate exclusively via X-Emby-Token request header (never leak api_key in URL/logs)
        return "$base/$segment/$itemId/stream?static=true"
    }

    fun parseWebDavPropfindXml(xml: String, rootPath: String): List<RemoteDirEntry> {
        if (xml.isBlank() || xml.length > MAX_RESPONSE_BYTES) return emptyList()
        if (xml.contains("<!DOCTYPE", ignoreCase = true) || xml.contains("<!ENTITY", ignoreCase = true)) {
            return emptyList()
        }
        val cleanRoot = "/" + rootPath.trim().trim('/')
        val factory = DocumentBuilderFactory.newInstance().apply {
            isNamespaceAware = true
            isExpandEntityReferences = false
            runCatching { isXIncludeAware = false }
            runCatching { setFeature("http://apache.org/xml/features/disallow-doctype-decl", true) }
            runCatching { setFeature("http://xml.org/sax/features/external-general-entities", false) }
            runCatching { setFeature("http://xml.org/sax/features/external-parameter-entities", false) }
        }
        val doc = runCatching {
            val builder = factory.newDocumentBuilder()
            builder.setEntityResolver { _, _ -> InputSource(StringReader("")) }
            builder.parse(InputSource(StringReader(xml)))
        }.getOrNull() ?: return emptyList()

        val responses = doc.getElementsByTagNameNS("*", "response")
        val out = mutableListOf<RemoteDirEntry>()
        for (i in 0 until responses.length) {
            val respEl = responses.item(i) as? Element ?: continue
            val hrefNode = respEl.getElementsByTagNameNS("*", "href").item(0) ?: continue
            val rawHref = hrefNode.textContent?.trim() ?: continue
            if (rawHref.isEmpty()) continue
            val decoded = runCatching { URLDecoder.decode(rawHref, "UTF-8") }.getOrDefault(rawHref)
            if (containsPathTraversal(decoded)) continue
            val pathOnly = decoded.replace(HTTP_SCHEME_PREFIX_REGEX, "")
            val normPath = "/" + pathOnly.trim('/')
            if (normPath.equals(cleanRoot, ignoreCase = true) || normPath == "/") continue
            val hasCollection = respEl.getElementsByTagNameNS("*", "collection").length > 0
            val isDir = hasCollection || rawHref.endsWith("/")
            val name = MediaFormatCatalog.extractFileName(normPath)
            if (name.isEmpty()) continue
            val sizeText = respEl.getElementsByTagNameNS("*", "getcontentlength").item(0)?.textContent?.trim()
            val size = sizeText?.toLongOrNull() ?: 0L
            out.add(
                RemoteDirEntry(
                    name = name,
                    path = normPath,
                    isDirectory = isDir,
                    sizeBytes = size,
                    assetKind = if (isDir) MediaAssetKind.UNKNOWN else MediaFormatCatalog.classifyAssetKind(name)
                )
            )
        }
        return out
    }

    fun parseEmbyItemsJson(jsonStr: String, source: MediaSourceConfig): List<MediaPosterItem> {
        val root = JSONObject(jsonStr)
        val arr = root.optJSONArray("Items") ?: JSONArray()
        val base = source.endpoint.trim().trimEnd('/')
        val embyAuthHeader = if (source.secret.isNotBlank()) "X-Emby-Token:${source.secret.trim()}" else ""
        val out = mutableListOf<MediaPosterItem>()
        for (i in 0 until arr.length()) {
            val obj = arr.optJSONObject(i) ?: continue
            val itemId = obj.optString("Id", "")
            if (!SAFE_EMBY_ID_REGEX.matches(itemId)) continue
            val typeStr = obj.optString("Type", "Video")
            val isAudio = typeStr.equals("Audio", ignoreCase = true)
            val rawPath = obj.optString("Path", obj.optString("Name", "media.mp4"))
            val fname = MediaFormatCatalog.extractFileName(rawPath)
            val parsed = MediaFormatCatalog.parseMediaFilename(fname)
            val title = obj.optString("Name", "").ifEmpty { parsed.cleanTitle }
            val streamUrl = buildEmbyStreamUrl(base, itemId, isAudio)
            val posterUrl = "$base/Items/$itemId/Images/Primary?maxWidth=500"
            val mediaType = when {
                isAudio -> ScrapedMediaType.MUSIC
                typeStr.equals("Movie", ignoreCase = true) -> ScrapedMediaType.MOVIE
                typeStr.equals("Episode", ignoreCase = true) -> ScrapedMediaType.TV_EPISODE
                else -> parsed.mediaType
            }
            out.add(
                MediaPosterItem(
                    id = "${source.id}_$itemId",
                    sourceId = source.id,
                    sourceKind = source.kind,
                    title = title,
                    mediaType = mediaType,
                    assetKind = if (isAudio) MediaAssetKind.AUDIO else MediaAssetKind.VIDEO,
                    year = obj.optInt("ProductionYear", 0).takeIf { it > 1900 } ?: parsed.year,
                    season = obj.optInt("ParentIndexNumber", 0).takeIf { it > 0 } ?: parsed.season,
                    episode = obj.optInt("IndexNumber", 0).takeIf { it > 0 } ?: parsed.episode,
                    rating = obj.optDouble("CommunityRating", 0.0).takeIf { it.isFinite() } ?: 0.0,
                    overview = obj.optString("Overview", ""),
                    playUri = streamUrl,
                    fileName = fname,
                    extension = MediaFormatCatalog.extractExtension(fname).ifEmpty { if (isAudio) "flac" else "mp4" },
                    resolution = parsed.resolution,
                    hdrTag = parsed.hdrTag,
                    audioTag = parsed.audioTag,
                    posterUrl = posterUrl,
                    authHeader = embyAuthHeader
                )
            )
        }
        return out
    }

    fun createSmbContext(username: String, password: String): CIFSContext {
        val props = Properties().apply {
            setProperty("jcifs.smb.client.minVersion", "SMB202")
            setProperty("jcifs.smb.client.maxVersion", "SMB311")
            setProperty("jcifs.smb.client.responseTimeout", "15000")
            setProperty("jcifs.smb.client.soTimeout", "15000")
        }
        val base = BaseContext(PropertyConfiguration(props))
        return if (username.isNotBlank()) {
            base.withCredentials(NtlmPasswordAuthenticator("", username, password))
        } else {
            base.withAnonymousCredentials()
        }
    }

    suspend fun scrapeSource(source: MediaSourceConfig): Result<List<MediaPosterItem>> = withContext(Dispatchers.IO) {
        runCatching {
            val rawItems = when (source.kind) {
                MediaSourceKind.EMBY, MediaSourceKind.JELLYFIN -> scrapeEmbyOrJellyfin(source)
                MediaSourceKind.SMB -> scrapeSmbShare(source)
                MediaSourceKind.WEB_DAV,
                MediaSourceKind.CLOUD_ALIST,
                MediaSourceKind.ALIYUN_DRIVE,
                MediaSourceKind.BAIDU_NETDISK,
                MediaSourceKind.QUARK_DRIVE,
                MediaSourceKind.TIANYI_CLOUD,
                MediaSourceKind.DRIVE_115,
                MediaSourceKind.GOOGLE_DRIVE,
                MediaSourceKind.DROPBOX,
                MediaSourceKind.ONE_DRIVE ->
                    scrapeWebDav(source)
                MediaSourceKind.LOCAL_DEVICE -> emptyList()
            }
            if (source.tmdbApiKey.isNotBlank()) {
                val tmdbCache = mutableMapOf<String, MediaPosterItem>()
                var lookups = 0
                rawItems.map { item ->
                    if (item.posterUrl.isNotEmpty() || item.assetKind == MediaAssetKind.AUDIO) {
                        item
                    } else {
                        val cacheKey = "${item.mediaType.name}:${item.title.lowercase(Locale.ROOT)}"
                        tmdbCache[cacheKey]?.let { cached ->
                            item.copy(
                                title = cached.title,
                                overview = cached.overview.ifEmpty { item.overview },
                                rating = if (cached.rating > 0.0) cached.rating else item.rating,
                                posterUrl = cached.posterUrl
                            )
                        } ?: if (lookups < MAX_TMDB_LOOKUPS_PER_SCRAPE) {
                            lookups++
                            val enriched = enrichWithTmdb(item, source.tmdbApiKey)
                            tmdbCache[cacheKey] = enriched
                            enriched
                        } else {
                            item
                        }
                    }
                }
            } else {
                rawItems
            }
        }
    }

    private fun scrapeEmbyOrJellyfin(source: MediaSourceConfig): List<MediaPosterItem> {
        val baseUrl = requireValidHttpEndpoint(source.endpoint)
        val base = baseUrl.toString().trimEnd('/')
        val token = source.secret.trim()
        if (token.contains('\r') || token.contains('\n')) error("API Key 包含非法换行字符")
        val userReq = Request.Builder()
            .url("$base/Users")
            .header("X-Emby-Token", token)
            .get()
            .build()
        val userId = executeSameOriginRequest(userReq).use { resp ->
            if (!resp.isSuccessful) error("Emby/Jellyfin 认证失败 (HTTP ${resp.code})")
            val arr = JSONArray(readBoundedBody(resp).ifBlank { "[]" })
            if (arr.length() == 0) error("未找到 Emby/Jellyfin 用户，请核对 API Key")
            arr.getJSONObject(0).getString("Id")
        }
        val itemsReq = Request.Builder()
            .url(buildEmbyItemsUrl(base, userId))
            .header("X-Emby-Token", token)
            .get()
            .build()
        return executeSameOriginRequest(itemsReq).use { resp ->
            if (!resp.isSuccessful) error("拉取媒体库失败 (HTTP ${resp.code})")
            parseEmbyItemsJson(readBoundedBody(resp).ifBlank { "{}" }, source)
        }
    }

    private fun scrapeWebDav(source: MediaSourceConfig): List<MediaPosterItem> {
        val baseUrl = requireValidHttpEndpoint(source.endpoint)
        if (containsPathTraversal(source.rootPath)) error("WebDAV 起始路径包含非法路径遍历字符")
        val basePath = baseUrl.encodedPath.trimEnd('/')
        val sub = source.rootPath.trim().trim('/')
        val fullRequestPath = when {
            sub.isEmpty() -> basePath.ifEmpty { "/" }
            basePath.isNotEmpty() && ("/$sub").startsWith("$basePath/", ignoreCase = true) -> "/$sub"
            else -> "$basePath/$sub"
        }
        val targetUrl = buildWebDavUrl(baseUrl, fullRequestPath, trailingSlash = true)
        val authHeader = if (source.username.isNotBlank() || source.secret.isNotBlank()) {
            if (source.username.contains('\r') || source.username.contains('\n') ||
                source.secret.contains('\r') || source.secret.contains('\n')
            ) {
                error("WebDAV 用户名或密码包含非法字符")
            }
            Credentials.basic(source.username, source.secret)
        } else {
            ""
        }
        val propfindBody = """<?xml version="1.0" encoding="utf-8"?><D:propfind xmlns:D="DAV:"><D:allprop/></D:propfind>"""
            .toRequestBody("application/xml; charset=utf-8".toMediaType())
        val reqBuilder = Request.Builder()
            .url(targetUrl)
            .method("PROPFIND", propfindBody)
            .header("Depth", "1")
        if (authHeader.isNotEmpty()) {
            reqBuilder.header("Authorization", authHeader)
        }
        val xml = executeSameOriginRequest(reqBuilder.build()).use { resp ->
            if (!resp.isSuccessful && resp.code != 207) {
                error("WebDAV 目录访问失败 (HTTP ${resp.code})")
            }
            readBoundedBody(resp)
        }
        val entries = parseWebDavPropfindXml(xml, fullRequestPath)
        val allPaths = entries.filter { !it.isDirectory }.map { it.path }

        return entries.filter { !it.isDirectory && MediaFormatCatalog.isPlayableMedia(it.name) }.mapIndexed { idx, entry ->
            val parsed = MediaFormatCatalog.parseMediaFilename(entry.name)
            val sidecars = MediaFormatCatalog.matchSidecarAssets(entry.name, allPaths)
            val fullUrl = buildWebDavUrl(baseUrl, entry.path, trailingSlash = false)
            val posterUrl = if (sidecars.posterPath.isNotEmpty()) buildWebDavUrl(baseUrl, sidecars.posterPath, trailingSlash = false) else ""
            val subUrl = sidecars.subtitles.firstOrNull()?.let { buildWebDavUrl(baseUrl, it.path, trailingSlash = false) } ?: ""
            MediaPosterItem(
                id = "${source.id}_dav_$idx",
                sourceId = source.id,
                sourceKind = source.kind,
                title = parsed.cleanTitle,
                mediaType = parsed.mediaType,
                assetKind = entry.assetKind,
                year = parsed.year,
                season = parsed.season,
                episode = parsed.episode,
                playUri = fullUrl,
                fileName = entry.name,
                extension = MediaFormatCatalog.extractExtension(entry.name),
                resolution = parsed.resolution,
                hdrTag = parsed.hdrTag,
                audioTag = parsed.audioTag,
                posterUrl = posterUrl,
                subtitleUrl = subUrl,
                authHeader = authHeader
            )
        }
    }

    private fun scrapeSmbShare(source: MediaSourceConfig): List<MediaPosterItem> {
        val baseUrl = normalizeSmbUrl(source.endpoint)
        if (baseUrl.isEmpty()) error("SMB 共享地址格式无效，请使用 smb://主机/共享名/")
        if (containsPathTraversal(source.rootPath)) error("SMB 起始路径包含非法路径遍历字符")
        val sub = source.rootPath.trim().replace('\\', '/').trim('/')
        val fullDirUrl = if (sub.isNotEmpty()) "$baseUrl$sub/" else baseUrl
        val ctx = createSmbContext(source.username, source.secret)
        var dir: SmbFile? = null
        try {
            dir = SmbFile(fullDirUrl, ctx)
            val files = dir.listFiles() ?: emptyArray()
            try {
                val siblingPaths = files.filter { !it.isDirectory }.map { it.canonicalPath }
                val out = mutableListOf<MediaPosterItem>()
                files.forEachIndexed { idx, f ->
                    if (!f.isDirectory && MediaFormatCatalog.isPlayableMedia(f.name)) {
                        val parsed = MediaFormatCatalog.parseMediaFilename(f.name)
                        val sidecars = MediaFormatCatalog.matchSidecarAssets(f.name, siblingPaths)
                        out.add(
                            MediaPosterItem(
                                id = "${source.id}_smb_$idx",
                                sourceId = source.id,
                                sourceKind = MediaSourceKind.SMB,
                                title = parsed.cleanTitle,
                                mediaType = parsed.mediaType,
                                assetKind = MediaFormatCatalog.classifyAssetKind(f.name),
                                year = parsed.year,
                                season = parsed.season,
                                episode = parsed.episode,
                                playUri = f.canonicalPath,
                                fileName = f.name,
                                extension = MediaFormatCatalog.extractExtension(f.name),
                                resolution = parsed.resolution,
                                hdrTag = parsed.hdrTag,
                                audioTag = parsed.audioTag,
                                subtitleUrl = sidecars.subtitles.firstOrNull()?.path ?: "",
                                smbUsername = source.username,
                                smbPassword = source.secret
                            )
                        )
                    }
                }
                return out
            } finally {
                files.forEach { runCatching { it.close() } }
            }
        } finally {
            runCatching { dir?.close() }
            runCatching { ctx.close() }
        }
    }

    private fun enrichWithTmdb(item: MediaPosterItem, apiKey: String): MediaPosterItem {
        if (item.posterUrl.isNotEmpty() || item.assetKind == MediaAssetKind.AUDIO) return item
        return runCatching {
            val type = if (item.mediaType == ScrapedMediaType.TV_EPISODE) "tv" else "movie"
            val q = URLEncoder.encode(item.title, "UTF-8")
            val url = "https://api.themoviedb.org/3/search/$type?api_key=${URLEncoder.encode(apiKey, "UTF-8")}&language=zh-CN&query=$q"
            val req = Request.Builder().url(url).get().build()
            executeSameOriginRequest(req).use { resp ->
                if (!resp.isSuccessful) return item
                val results = JSONObject(readBoundedBody(resp, 2 * 1024 * 1024).ifBlank { "{}" }).optJSONArray("results") ?: return item
                if (results.length() == 0) return item
                val top = results.getJSONObject(0)
                val posterPath = top.optString("poster_path", "")
                val safePoster = if (posterPath.startsWith("/") && !containsPathTraversal(posterPath)) {
                    "https://image.tmdb.org/t/p/w500$posterPath"
                } else {
                    item.posterUrl
                }
                item.copy(
                    title = top.optString("title", top.optString("name", "")).ifEmpty { item.title },
                    overview = top.optString("overview", "").ifEmpty { item.overview },
                    rating = top.optDouble("vote_average", item.rating).takeIf { it.isFinite() } ?: item.rating,
                    posterUrl = safePoster
                )
            }
        }.getOrDefault(item)
    }

    suspend fun scanLocalDeviceMedia(context: Context): List<MediaPosterItem> = withContext(Dispatchers.IO) {
        val result = mutableListOf<MediaPosterItem>()
        runCatching {
            val videoProj = arrayOf(MediaStore.Video.Media._ID, MediaStore.Video.Media.DISPLAY_NAME)
            context.contentResolver.query(
                MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
                videoProj,
                null,
                null,
                "${MediaStore.Video.Media.DATE_MODIFIED} DESC"
            )?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(MediaStore.Video.Media._ID)
                val nameCol = cursor.getColumnIndexOrThrow(MediaStore.Video.Media.DISPLAY_NAME)
                var count = 0
                while (cursor.moveToNext() && count < 80) {
                    val id = cursor.getLong(idCol)
                    val name = cursor.getString(nameCol) ?: continue
                    val uri = ContentUris.withAppendedId(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, id).toString()
                    val parsed = MediaFormatCatalog.parseMediaFilename(name)
                    result.add(
                        MediaPosterItem(
                            id = "local_v_$id",
                            sourceId = "local",
                            sourceKind = MediaSourceKind.LOCAL_DEVICE,
                            title = parsed.cleanTitle,
                            mediaType = parsed.mediaType,
                            assetKind = MediaAssetKind.VIDEO,
                            year = parsed.year,
                            season = parsed.season,
                            episode = parsed.episode,
                            playUri = uri,
                            fileName = name,
                            extension = MediaFormatCatalog.extractExtension(name).ifEmpty { "mp4" },
                            resolution = parsed.resolution,
                            hdrTag = parsed.hdrTag,
                            audioTag = parsed.audioTag
                        )
                    )
                    count++
                }
            }
        }
        runCatching {
            val audioProj = arrayOf(MediaStore.Audio.Media._ID, MediaStore.Audio.Media.DISPLAY_NAME)
            context.contentResolver.query(
                MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                audioProj,
                null,
                null,
                "${MediaStore.Audio.Media.DATE_MODIFIED} DESC"
            )?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media._ID)
                val nameCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DISPLAY_NAME)
                var count = 0
                while (cursor.moveToNext() && count < 80) {
                    val id = cursor.getLong(idCol)
                    val name = cursor.getString(nameCol) ?: continue
                    val uri = ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, id).toString()
                    val parsed = MediaFormatCatalog.parseMediaFilename(name)
                    result.add(
                        MediaPosterItem(
                            id = "local_a_$id",
                            sourceId = "local",
                            sourceKind = MediaSourceKind.LOCAL_DEVICE,
                            title = parsed.cleanTitle,
                            mediaType = ScrapedMediaType.MUSIC,
                            assetKind = MediaAssetKind.AUDIO,
                            playUri = uri,
                            fileName = name,
                            extension = MediaFormatCatalog.extractExtension(name).ifEmpty { "mp3" },
                            audioTag = parsed.audioTag
                        )
                    )
                    count++
                }
            }
        }
        result
    }

    /**
     * Recursively traverses an Android SAF `OpenDocumentTree` directory URI via `ContentResolver` +
     * `DocumentsContract.buildChildDocumentsUriUsingTree`, returning all playable audio & video items
     * sorted naturally with depth (`<= 12`) and cycle (`visitedDocIds`) guards.
     */
    suspend fun scanDocumentTreeMediaRecursive(
        context: Context,
        treeUri: Uri,
        recursive: Boolean = true,
        maxItems: Int = 5000,
        maxDepth: Int = 12
    ): List<MediaFolderQueueItem> = withContext(Dispatchers.IO) {
        val safeMax = maxItems.coerceIn(1, 20_000)
        val safeDepth = maxDepth.coerceIn(0, 24)
        val rootDocId = runCatching { DocumentsContract.getTreeDocumentId(treeUri) }.getOrNull()
            ?: return@withContext emptyList()
        val visitedDocIds = HashSet<String>()
        val collected = ArrayList<MediaFolderQueueItem>()
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE
        )
        val skippedDirs = setOf(".git", "node_modules", "\$recycle.bin", ".trash", "__macosx")
        val rootLabel = rootDocId.substringAfterLast(':').substringAfterLast('/').ifBlank { "文件夹" }

        fun walkDocumentDir(docId: String, relPrefix: String, folderLabel: String, depth: Int) {
            if (collected.size >= safeMax || depth > safeDepth) return
            if (!visitedDocIds.add(docId)) return
            val childrenUri = runCatching {
                DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId)
            }.getOrNull() ?: return

            val entries = ArrayList<QuadEntry>()
            runCatching {
                context.contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
                    val idCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
                    val nameCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                    val mimeCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_MIME_TYPE)
                    val sizeCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_SIZE)
                    while (cursor.moveToNext()) {
                        val cid = if (idCol >= 0) cursor.getString(idCol).orEmpty() else ""
                        val cname = if (nameCol >= 0) cursor.getString(nameCol).orEmpty() else ""
                        val cmime = if (mimeCol >= 0) cursor.getString(mimeCol).orEmpty() else ""
                        val csize = if (sizeCol >= 0 && !cursor.isNull(sizeCol)) cursor.getLong(sizeCol) else 0L
                        if (cid.isNotEmpty() && cname.isNotEmpty()) {
                            entries.add(QuadEntry(cid, cname, cmime, csize))
                        }
                    }
                }
            }
            entries.sortWith { a, b -> MediaFormatCatalog.compareNaturalMediaNames(a.name, b.name) }

            for (entry in entries) {
                if (collected.size >= safeMax) break
                if (entry.name.startsWith(".")) continue
                val isDir = entry.mimeType == DocumentsContract.Document.MIME_TYPE_DIR
                val relPath = if (relPrefix.isEmpty()) entry.name else "$relPrefix/${entry.name}"
                if (isDir) {
                    if (recursive && depth < safeDepth && entry.name.lowercase(Locale.ROOT) !in skippedDirs) {
                        walkDocumentDir(entry.docId, relPath, entry.name, depth + 1)
                    }
                } else if (MediaFormatCatalog.isPlayableMedia(entry.name)) {
                    val kind = MediaFormatCatalog.classifyAssetKind(entry.name)
                    if (kind != MediaAssetKind.AUDIO && kind != MediaAssetKind.VIDEO) continue
                    val docUri = runCatching {
                        DocumentsContract.buildDocumentUriUsingTree(treeUri, entry.docId)
                    }.getOrNull() ?: continue
                    val ext = MediaFormatCatalog.extractExtension(entry.name)
                    val parsed = MediaFormatCatalog.parseMediaFilename(entry.name)
                    collected.add(
                        MediaFolderQueueItem(
                            id = "saf_${docUri.toString().hashCode()}",
                            title = parsed.cleanTitle.ifBlank { entry.name.substringBeforeLast('.') },
                            fileName = entry.name,
                            relativePath = relPath,
                            folderName = folderLabel,
                            playUri = docUri.toString(),
                            extension = ext,
                            assetKind = kind,
                            sizeBytes = entry.sizeBytes.coerceAtLeast(0L)
                        )
                    )
                }
            }
        }

        walkDocumentDir(rootDocId, "", rootLabel, 0)
        collected.sortedWith { a, b -> MediaFormatCatalog.compareNaturalMediaNames(a.relativePath, b.relativePath) }
    }

    private data class QuadEntry(
        val docId: String,
        val name: String,
        val mimeType: String,
        val sizeBytes: Long
    )
}
