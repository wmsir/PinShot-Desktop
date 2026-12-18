package cn.fwpt.pinshot.mobile.core

import java.util.Locale

enum class MediaAssetKind {
    VIDEO,
    AUDIO,
    SUBTITLE,
    FONT,
    IMAGE,
    UNKNOWN
}

enum class ScrapedMediaType {
    MOVIE,
    TV_EPISODE,
    COURSE,
    MUSIC,
    VIDEO
}

data class ParsedMediaFilename(
    val cleanTitle: String,
    val year: Int? = null,
    val season: Int? = null,
    val episode: Int? = null,
    val resolution: String = "",
    val hdrTag: String = "",
    val audioTag: String = "",
    val mediaType: ScrapedMediaType = ScrapedMediaType.VIDEO
)

data class ParsedNfoMetadata(
    val title: String = "",
    val originalTitle: String = "",
    val year: Int? = null,
    val rating: Double? = null,
    val plot: String = "",
    val genres: List<String> = emptyList(),
    val tmdbId: String = "",
    val imdbId: String = "",
    val season: Int? = null,
    val episode: Int? = null
)

data class SidecarSubtitleMatch(
    val path: String,
    val fileName: String,
    val format: String,
    val language: String
)

data class SidecarAssetBundle(
    val subtitles: List<SidecarSubtitleMatch>,
    val fonts: List<String>,
    val posterPath: String = "",
    val nfoPath: String = ""
)

object MediaFormatCatalog {
    val VIDEO_EXTENSIONS: Set<String> = setOf(
        "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "asf", "flv", "f4v",
        "rm", "rmvb", "ts", "m2ts", "mts", "vob", "mpg", "mpeg", "mpe", "m2v",
        "ogv", "ogm", "3gp", "3g2", "divx", "xvid", "dv", "wtv", "trp", "tp",
        "mxf", "nut", "y4m", "h264", "h265", "hevc", "av1"
    )

    val AUDIO_EXTENSIONS: Set<String> = setOf(
        "mp3", "flac", "wav", "aac", "m4a", "m4b", "m4p", "ogg", "oga", "opus",
        "wma", "ape", "alac", "aiff", "aif", "aifc", "dsf", "dff", "wv", "tta",
        "mpc", "ac3", "eac3", "dts", "dtshd", "truehd", "mka", "amr", "awb",
        "caf", "ra", "spx", "tak", "pcm"
    )

    val SUBTITLE_EXTENSIONS: Set<String> = setOf(
        "srt", "vtt", "ass", "ssa", "lrc", "sub", "smi", "sbv"
    )

    val FONT_EXTENSIONS: Set<String> = setOf(
        "ttf", "otf", "ttc", "woff", "woff2"
    )

    val IMAGE_EXTENSIONS: Set<String> = setOf(
        "jpg", "jpeg", "png", "webp", "bmp"
    )

    private val HDR_DV_REGEX = Regex("""(^|[.\s_\-\[])(DV|DOVI|DOLBY[.\s_-]?VISION)($|[.\s_\-\]])""")
    private val SXE_REGEX = Regex("""(?i)\bS(\d{1,2})[.\s_-]?E(\d{1,3})\b""")
    private val CN_EP_REGEX = Regex("""第\s*(\d{1,3})\s*[集话期课讲]""")
    private val LEC_EP_REGEX = Regex("""(?i)\b(?:Lec|Lecture|Lesson|Ep|Episode|Part|Ch|Chapter)[.\s_-]?(\d{1,3})\b""")
    private val YEAR_REGEX = Regex("""(?:^|[.\s_\-(\[])((19|20)\d{2})(?:$|[.\s_\-)\]])""")
    private val BRACKETS_REGEX = Regex("""\[[^\]]*\]|\([^)]*\)""")
    private val RELEASE_TAGS_REGEX = Regex("""(?i)\b(2160p|1080p|720p|4k|uhd|hdr10\+?|hdr|dv|hevc|x265|x264|h265|h264|10bit|bluray|bdrip|web-?dl|webrip|remux|atmos|truehd|dts-?hd|aac|ddp5\.1|flac)\b""")
    private val DOTS_UNDERSCORES_REGEX = Regex("""[._]+""")
    private val WHITESPACE_REGEX = Regex("""\s+""")
    private val COURSE_REGEX = Regex("""(?i)(course|lecture|lesson|mit|stanford|cs\d+|ielts|toefl|english|教程|网课|精听|公开课|第\d+[课讲])""")
    private val GENRE_REGEX = Regex("""<genre(?:\s[^>]*)?>(.*?)</genre>""", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
    private val TMDB_UNIQUE_ID_REGEX = Regex("""<uniqueid\b[^>]*type=["']tmdb["'][^>]*>([^<]+)</uniqueid>""", RegexOption.IGNORE_CASE)
    private val NFO_TAG_REGEX_CACHE: Map<String, Regex> = listOf(
        "title", "originaltitle", "year", "rating", "plot", "outline", "tmdbid", "imdbid", "season", "episode"
    ).associateWith { name ->
        Regex("""<$name(?:\s[^>]*)?>(.*?)</$name>""", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
    }

    fun extractFileName(pathOrUri: String): String {
        val noQuery = pathOrUri.substringBefore('?').substringBefore('#')
        val norm = noQuery.replace('\\', '/')
        val trimmed = norm.trimEnd('/')
        val idx = trimmed.lastIndexOf('/')
        return if (idx >= 0) trimmed.substring(idx + 1) else trimmed
    }

    fun extractExtension(pathOrUri: String): String {
        val name = extractFileName(pathOrUri)
        val dot = name.lastIndexOf('.')
        if (dot <= 0 || dot == name.length - 1) return ""
        return name.substring(dot + 1).lowercase(Locale.ROOT)
    }

    fun classifyAssetKind(pathOrUri: String): MediaAssetKind {
        val ext = extractExtension(pathOrUri)
        return when {
            ext in VIDEO_EXTENSIONS -> MediaAssetKind.VIDEO
            ext in AUDIO_EXTENSIONS -> MediaAssetKind.AUDIO
            ext in SUBTITLE_EXTENSIONS -> MediaAssetKind.SUBTITLE
            ext in FONT_EXTENSIONS -> MediaAssetKind.FONT
            ext in IMAGE_EXTENSIONS -> MediaAssetKind.IMAGE
            else -> MediaAssetKind.UNKNOWN
        }
    }

    fun isPlayableMedia(pathOrUri: String): Boolean {
        val kind = classifyAssetKind(pathOrUri)
        return kind == MediaAssetKind.VIDEO || kind == MediaAssetKind.AUDIO
    }

    fun formatSupportsFfmpegExtension(pathOrUri: String): Boolean {
        val ext = extractExtension(pathOrUri)
        return ext in setOf(
            "mkv", "avi", "rm", "rmvb", "flv", "wmv", "ts", "m2ts", "vob", "mpg", "mpeg",
            "flac", "ape", "alac", "wma", "ac3", "eac3", "dts", "dtshd", "truehd", "dsf", "dff", "wv"
        )
    }

    fun parseMediaFilename(rawName: String): ParsedMediaFilename {
        val fileName = extractFileName(rawName)
        val ext = extractExtension(fileName)
        val stem = if (ext.isNotEmpty() && fileName.length > ext.length + 1) {
            fileName.dropLast(ext.length + 1)
        } else {
            fileName
        }

        val kind = classifyAssetKind(fileName)
        val upper = stem.uppercase(Locale.ROOT)

        val resolution = when {
            "2160P" in upper || "4K" in upper || "UHD" in upper -> "4K"
            "1440P" in upper || "2K" in upper -> "2K"
            "1080P" in upper || "FHD" in upper -> "1080p"
            "720P" in upper -> "720p"
            else -> ""
        }

        val hdrTag = when {
            HDR_DV_REGEX.containsMatchIn(upper) -> "Dolby Vision"
            "HDR10+" in upper -> "HDR10+"
            "HDR" in upper -> "HDR"
            else -> ""
        }

        val audioTag = when {
            "ATMOS" in upper -> "Atmos"
            "TRUEHD" in upper -> "TrueHD"
            "DTS" in upper -> "DTS"
            "FLAC" in upper || "LOSSLESS" in upper || "HI-RES" in upper -> "Hi-Res"
            "EAC3" in upper || "DDP" in upper -> "DDP"
            else -> ""
        }

        var season: Int? = null
        var episode: Int? = null

        val sxe = SXE_REGEX.find(stem)
        val cnEp = CN_EP_REGEX.find(stem)
        val lecEp = LEC_EP_REGEX.find(stem)

        when {
            sxe != null -> {
                season = sxe.groupValues[1].toIntOrNull()
                episode = sxe.groupValues[2].toIntOrNull()
            }
            cnEp != null -> {
                season = 1
                episode = cnEp.groupValues[1].toIntOrNull()
            }
            lecEp != null -> {
                episode = lecEp.groupValues[1].toIntOrNull()
            }
        }

        val yearMatch = YEAR_REGEX.find(stem)
        val year = yearMatch?.groupValues?.get(1)?.toIntOrNull()

        var clean = stem
        val cutPoints = listOfNotNull(
            sxe?.range?.first,
            cnEp?.range?.first,
            yearMatch?.range?.first
        ).filter { it > 1 }
        if (cutPoints.isNotEmpty()) {
            clean = clean.substring(0, cutPoints.min())
        }
        clean = clean
            .replace(BRACKETS_REGEX, " ")
            .replace(RELEASE_TAGS_REGEX, " ")
            .replace(DOTS_UNDERSCORES_REGEX, " ")
            .replace(WHITESPACE_REGEX, " ")
            .trim(' ', '-', '_')
        if (clean.isEmpty()) {
            clean = stem.replace(DOTS_UNDERSCORES_REGEX, " ").trim()
        }

        val isCourse = COURSE_REGEX.containsMatchIn(stem)
        val mediaType = when {
            kind == MediaAssetKind.AUDIO -> ScrapedMediaType.MUSIC
            isCourse -> ScrapedMediaType.COURSE
            season != null || episode != null -> ScrapedMediaType.TV_EPISODE
            year != null -> ScrapedMediaType.MOVIE
            else -> ScrapedMediaType.VIDEO
        }

        return ParsedMediaFilename(
            cleanTitle = clean,
            year = year,
            season = season,
            episode = episode,
            resolution = resolution,
            hdrTag = hdrTag,
            audioTag = audioTag,
            mediaType = mediaType
        )
    }

    fun parseNfoXml(xml: String): ParsedNfoMetadata {
        fun tag(name: String): String {
            val regex = NFO_TAG_REGEX_CACHE[name]
                ?: Regex("""<$name(?:\s[^>]*)?>(.*?)</$name>""", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
            val m = regex.find(xml)
            return m?.groupValues?.get(1)?.trim()
                ?.replace("&amp;", "&")
                ?.replace("&lt;", "<")
                ?.replace("&gt;", ">")
                ?.replace("&quot;", "\"")
                ?.replace("&#39;", "'")
                ?: ""
        }

        val genres = GENRE_REGEX
            .findAll(xml)
            .map { it.groupValues[1].trim() }
            .filter { it.isNotEmpty() }
            .distinct()
            .toList()

        val tmdbId = tag("tmdbid").ifEmpty {
            TMDB_UNIQUE_ID_REGEX
                .find(xml)?.groupValues?.get(1)?.trim() ?: ""
        }

        return ParsedNfoMetadata(
            title = tag("title"),
            originalTitle = tag("originaltitle"),
            year = tag("year").toIntOrNull(),
            rating = tag("rating").toDoubleOrNull()?.takeIf { it.isFinite() },
            plot = tag("plot").ifEmpty { tag("outline") },
            genres = genres,
            tmdbId = tmdbId,
            imdbId = tag("imdbid"),
            season = tag("season").toIntOrNull(),
            episode = tag("episode").toIntOrNull()
        )
    }

    fun matchSidecarAssets(videoFileName: String, siblingPaths: List<String>): SidecarAssetBundle {
        val vExt = extractExtension(videoFileName)
        val vStem = if (vExt.isNotEmpty() && videoFileName.length > vExt.length + 1) {
            videoFileName.dropLast(vExt.length + 1).lowercase(Locale.ROOT)
        } else {
            videoFileName.lowercase(Locale.ROOT)
        }

        val subs = mutableListOf<SidecarSubtitleMatch>()
        val fonts = mutableListOf<String>()
        var posterPath = ""
        var nfoPath = ""

        for (p in siblingPaths) {
            val fname = extractFileName(p)
            val lower = fname.lowercase(Locale.ROOT)
            val ext = extractExtension(fname)
            when {
                ext in SUBTITLE_EXTENSIONS -> {
                    if (lower.startsWith(vStem) || siblingPaths.size <= 16) {
                        val lang = when {
                            "chs&eng" in lower || "zh&en" in lower || "bilingual" in lower || "双语" in lower -> "bilingual"
                            "chs" in lower || "cht" in lower || "zh" in lower || "cn" in lower || "中文" in lower -> "zh"
                            "eng" in lower || ".en." in lower -> "en"
                            else -> "auto"
                        }
                        subs.add(SidecarSubtitleMatch(p, fname, ext, lang))
                    }
                }
                ext in FONT_EXTENSIONS -> fonts.add(p)
                ext in IMAGE_EXTENSIONS -> {
                    if (posterPath.isEmpty() || "poster" in lower || "cover" in lower || "folder" in lower || lower.startsWith(vStem)) {
                        posterPath = p
                    }
                }
                ext == "nfo" -> {
                    if (nfoPath.isEmpty() || lower.startsWith(vStem) || lower == "tvshow.nfo" || lower == "movie.nfo") {
                        nfoPath = p
                    }
                }
            }
        }

        subs.sortBy {
            when (it.language) {
                "bilingual" -> 0
                "zh" -> 1
                "en" -> 2
                else -> 3
            }
        }
        return SidecarAssetBundle(subs, fonts, posterPath, nfoPath)
    }
}
