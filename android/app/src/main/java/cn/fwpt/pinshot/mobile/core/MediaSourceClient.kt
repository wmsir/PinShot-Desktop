package cn.fwpt.pinshot.mobile.core

import android.content.ContentUris
import android.content.Context
import android.provider.MediaStore
import jcifs.CIFSContext
import jcifs.config.PropertyConfiguration
import jcifs.context.BaseContext
import jcifs.smb.NtlmPasswordAuthenticator
import jcifs.smb.SmbFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Credentials
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLDecoder
import java.net.URLEncoder
import java.util.Properties
import java.util.concurrent.TimeUnit

enum class MediaSourceKind(val wireName: String, val label: String) {
    LOCAL_DEVICE("local_folder", "本机音视频"),
    WEB_DAV("web_dav", "WebDAV / 群晖 / 飞牛 / 极空间"),
    SMB("smb", "SMB2/SMB3 局域网 NAS"),
    EMBY("emby", "Emby 媒体库"),
    JELLYFIN("jellyfin", "Jellyfin 媒体库"),
    CLOUD_ALIST("cloud_alist", "网盘聚合（OpenList/AList 夸克/阿里/百度/115/天翼）"),
    ALIYUN_DRIVE("aliyun_drive", "阿里云盘（WebDAV 桥接）"),
    ONE_DRIVE("one_drive", "OneDrive / 网盘直连")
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
            hint = "直连局域网 Windows / NAS 共享目录，内置 jcifs-ng 支持 MKV/4K 原盘随机拖动播放"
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
            name = "主流网盘（夸克 / 阿里 / 百度 / 115 / 天翼）",
            kind = MediaSourceKind.CLOUD_ALIST,
            endpointPlaceholder = "http://192.168.1.10:5244/dav",
            rootPlaceholder = "/夸克网盘/电影",
            hint = "通过 OpenList / AList WebDAV 挂载各大主流网盘，自动刮削封面并流畅播片"
        ),
        MediaSourcePreset(
            id = "preset_aliyun",
            name = "阿里云盘 / OneDrive WebDAV",
            kind = MediaSourceKind.ALIYUN_DRIVE,
            endpointPlaceholder = "http://192.168.1.10:8080",
            rootPlaceholder = "/Movies",
            hint = "连接阿里云盘或 OneDrive 桥接服务，手机端随时看片与英语精听"
        )
    )

    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(12, TimeUnit.SECONDS)
        .readTimeout(25, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()

    fun normalizeSmbUrl(raw: String): String {
        val trimmed = raw.trim().replace('\\', '/')
        if (trimmed.isEmpty() || ".." in trimmed) return ""
        val withScheme = when {
            trimmed.startsWith("smb://", ignoreCase = true) -> "smb://" + trimmed.substring(6).trimStart('/')
            trimmed.startsWith("//") -> "smb://" + trimmed.trimStart('/')
            else -> "smb://$trimmed"
        }
        val body = withScheme.removePrefix("smb://").trimEnd('/')
        val segments = body.split('/').filter { it.isNotEmpty() }
        if (segments.size < 2) return ""
        return "smb://" + segments.joinToString("/") + "/"
    }

    fun buildEmbyItemsUrl(baseEndpoint: String, userId: String): String {
        val base = baseEndpoint.trim().trimEnd('/')
        return "$base/Users/$userId/Items?Recursive=true&IncludeItemTypes=Movie,Episode,Video,Audio&Fields=Overview,Path,ProductionYear,CommunityRating,MediaSources&Limit=300"
    }

    fun buildEmbyStreamUrl(baseEndpoint: String, itemId: String, isAudio: Boolean, apiKey: String): String {
        val base = baseEndpoint.trim().trimEnd('/')
        val segment = if (isAudio) "Audio" else "Videos"
        return "$base/$segment/$itemId/stream?static=true&api_key=${URLEncoder.encode(apiKey, "UTF-8")}"
    }

    fun parseWebDavPropfindXml(xml: String, rootPath: String): List<RemoteDirEntry> {
        val cleanRoot = "/" + rootPath.trim().trim('/')
        val responseRegex = Regex("""<(?:\w+:)?response\b[^>]*>(.*?)</(?:\w+:)?response>""", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
        val hrefRegex = Regex("""<(?:\w+:)?href[^>]*>(.*?)</(?:\w+:)?href>""", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
        val sizeRegex = Regex("""<(?:\w+:)?getcontentlength[^>]*>(\d+)</(?:\w+:)?getcontentlength>""", RegexOption.IGNORE_CASE)
        val collectionRegex = Regex("""<(?:\w+:)?collection\b""", RegexOption.IGNORE_CASE)

        val out = mutableListOf<RemoteDirEntry>()
        for (m in responseRegex.findAll(xml)) {
            val block = m.groupValues[1]
            val rawHref = hrefRegex.find(block)?.groupValues?.get(1)?.trim() ?: continue
            val decoded = runCatching { URLDecoder.decode(rawHref, "UTF-8") }.getOrDefault(rawHref)
            val pathOnly = decoded.replace(Regex("""^https?://[^/]+""", RegexOption.IGNORE_CASE), "")
            val normPath = "/" + pathOnly.trim('/')
            if (normPath.equals(cleanRoot, ignoreCase = true) || normPath == "/") continue
            val isDir = collectionRegex.containsMatchIn(block) || rawHref.endsWith("/")
            val name = MediaFormatCatalog.extractFileName(normPath)
            if (name.isEmpty()) continue
            val size = sizeRegex.find(block)?.groupValues?.get(1)?.toLongOrNull() ?: 0L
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
        val out = mutableListOf<MediaPosterItem>()
        for (i in 0 until arr.length()) {
            val obj = arr.optJSONObject(i) ?: continue
            val itemId = obj.optString("Id", "")
            if (itemId.isEmpty()) continue
            val typeStr = obj.optString("Type", "Video")
            val isAudio = typeStr.equals("Audio", ignoreCase = true)
            val rawPath = obj.optString("Path", obj.optString("Name", "media.mp4"))
            val fname = MediaFormatCatalog.extractFileName(rawPath)
            val parsed = MediaFormatCatalog.parseMediaFilename(fname)
            val title = obj.optString("Name", "").ifEmpty { parsed.cleanTitle }
            val streamUrl = buildEmbyStreamUrl(base, itemId, isAudio, source.secret)
            val posterUrl = "$base/Items/$itemId/Images/Primary?maxWidth=500&api_key=${URLEncoder.encode(source.secret, "UTF-8")}"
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
                    rating = obj.optDouble("CommunityRating", 0.0).takeIf { !it.isNaN() } ?: 0.0,
                    overview = obj.optString("Overview", ""),
                    playUri = streamUrl,
                    fileName = fname,
                    extension = MediaFormatCatalog.extractExtension(fname).ifEmpty { if (isAudio) "flac" else "mp4" },
                    resolution = parsed.resolution,
                    hdrTag = parsed.hdrTag,
                    audioTag = parsed.audioTag,
                    posterUrl = posterUrl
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
                MediaSourceKind.WEB_DAV, MediaSourceKind.CLOUD_ALIST, MediaSourceKind.ALIYUN_DRIVE, MediaSourceKind.ONE_DRIVE ->
                    scrapeWebDav(source)
                MediaSourceKind.LOCAL_DEVICE -> emptyList()
            }
            if (source.tmdbApiKey.isNotBlank()) {
                rawItems.map { item -> enrichWithTmdb(item, source.tmdbApiKey) }
            } else {
                rawItems
            }
        }
    }

    private fun scrapeEmbyOrJellyfin(source: MediaSourceConfig): List<MediaPosterItem> {
        val base = source.endpoint.trim().trimEnd('/')
        val userReq = Request.Builder()
            .url("$base/Users")
            .header("X-Emby-Token", source.secret)
            .get()
            .build()
        val userId = httpClient.newCall(userReq).execute().use { resp ->
            if (!resp.isSuccessful) error("Emby/Jellyfin 认证失败 (HTTP ${resp.code})")
            val arr = JSONArray(resp.body?.string() ?: "[]")
            if (arr.length() == 0) error("未找到 Emby/Jellyfin 用户，请核对 API Key")
            arr.getJSONObject(0).getString("Id")
        }
        val itemsReq = Request.Builder()
            .url(buildEmbyItemsUrl(base, userId))
            .header("X-Emby-Token", source.secret)
            .get()
            .build()
        return httpClient.newCall(itemsReq).execute().use { resp ->
            if (!resp.isSuccessful) error("拉取媒体库失败 (HTTP ${resp.code})")
            parseEmbyItemsJson(resp.body?.string() ?: "{}", source)
        }
    }

    private fun scrapeWebDav(source: MediaSourceConfig): List<MediaPosterItem> {
        val base = source.endpoint.trim().trimEnd('/')
        val sub = source.rootPath.trim().trimStart('/')
        val targetUrl = if (sub.isNotEmpty()) "$base/$sub/" else "$base/"
        val authHeader = if (source.username.isNotBlank() || source.secret.isNotBlank()) {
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
        val xml = httpClient.newCall(reqBuilder.build()).execute().use { resp ->
            if (!resp.isSuccessful && resp.code != 207) {
                error("WebDAV 目录访问失败 (HTTP ${resp.code})")
            }
            resp.body?.string() ?: ""
        }
        val entries = parseWebDavPropfindXml(xml, source.rootPath)
        val allPaths = entries.filter { !it.isDirectory }.map { it.path }
        val hostPrefix = Regex("""^(https?://[^/]+)""", RegexOption.IGNORE_CASE).find(base)?.groupValues?.get(1) ?: base

        return entries.filter { !it.isDirectory && MediaFormatCatalog.isPlayableMedia(it.name) }.mapIndexed { idx, entry ->
            val parsed = MediaFormatCatalog.parseMediaFilename(entry.name)
            val sidecars = MediaFormatCatalog.matchSidecarAssets(entry.name, allPaths)
            val fullUrl = "$hostPrefix${entry.path}"
            val posterUrl = if (sidecars.posterPath.isNotEmpty()) "$hostPrefix${sidecars.posterPath}" else ""
            val subUrl = sidecars.subtitles.firstOrNull()?.let { "$hostPrefix${it.path}" } ?: ""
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
        val sub = source.rootPath.trim().trim('/')
        val fullDirUrl = if (sub.isNotEmpty()) "$baseUrl$sub/" else baseUrl
        val ctx = createSmbContext(source.username, source.secret)
        val dir = SmbFile(fullDirUrl, ctx)
        val files = dir.listFiles() ?: emptyArray()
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
    }

    private fun enrichWithTmdb(item: MediaPosterItem, apiKey: String): MediaPosterItem {
        if (item.posterUrl.isNotEmpty() || item.assetKind == MediaAssetKind.AUDIO) return item
        return runCatching {
            val type = if (item.mediaType == ScrapedMediaType.TV_EPISODE) "tv" else "movie"
            val q = URLEncoder.encode(item.title, "UTF-8")
            val url = "https://api.themoviedb.org/3/search/$type?api_key=${URLEncoder.encode(apiKey, "UTF-8")}&language=zh-CN&query=$q"
            val req = Request.Builder().url(url).get().build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return item
                val results = JSONObject(resp.body?.string() ?: "{}").optJSONArray("results") ?: return item
                if (results.length() == 0) return item
                val top = results.getJSONObject(0)
                val posterPath = top.optString("poster_path", "")
                item.copy(
                    title = top.optString("title", top.optString("name", "")).ifEmpty { item.title },
                    overview = top.optString("overview", "").ifEmpty { item.overview },
                    rating = top.optDouble("vote_average", item.rating).takeIf { !it.isNaN() } ?: item.rating,
                    posterUrl = if (posterPath.isNotEmpty()) "https://image.tmdb.org/t/p/w500$posterPath" else item.posterUrl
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
}
