package cn.fwpt.pinshot.mobile

import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.FwptTelemetryService
import cn.fwpt.pinshot.mobile.core.MediaAssetKind
import cn.fwpt.pinshot.mobile.core.MediaFormatCatalog
import cn.fwpt.pinshot.mobile.core.MediaQueueKindFilter
import cn.fwpt.pinshot.mobile.core.MediaRepeatMode
import cn.fwpt.pinshot.mobile.core.MediaSourceClient
import cn.fwpt.pinshot.mobile.core.MediaSourceConfig
import cn.fwpt.pinshot.mobile.core.MediaSourceKind
import cn.fwpt.pinshot.mobile.core.ProFeatureKey
import cn.fwpt.pinshot.mobile.core.ScrapedMediaType
import cn.fwpt.pinshot.mobile.core.SubtitleStudyEngine
import cn.fwpt.pinshot.mobile.core.TouchGestureIntent
import cn.fwpt.pinshot.mobile.core.VocabCardItem
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files
import kotlin.random.Random

class MediaSuiteUnitTest {

    @Test
    fun formatCatalogCoversAllVideoAndAudioFormats() {
        val videos = listOf("film.mkv", "legacy.rmvb", "clip.avi", "bluray.m2ts", "web.mp4", "stream.flv", "old.wmv")
        videos.forEach {
            assertEquals(MediaAssetKind.VIDEO, MediaFormatCatalog.classifyAssetKind(it))
            assertTrue(MediaFormatCatalog.isPlayableMedia(it))
        }
        val audios = listOf("hifi.flac", "lossless.ape", "dsd.dsf", "surround.dts", "track.mp3", "voice.opus", "classic.wma")
        audios.forEach {
            assertEquals(MediaAssetKind.AUDIO, MediaFormatCatalog.classifyAssetKind(it))
            assertTrue(MediaFormatCatalog.isPlayableMedia(it))
        }
    }

    @Test
    fun filenameParserAndNfoAndSidecarsMatchAccurately() {
        val movie = MediaFormatCatalog.parseMediaFilename("Dune.Part.Two.2024.2160p.HEVC.DV.Atmos.mkv")
        assertEquals("Dune Part Two", movie.cleanTitle)
        assertEquals(2024, movie.year)
        assertEquals("4K", movie.resolution)
        assertEquals("Dolby Vision", movie.hdrTag)
        assertEquals("Atmos", movie.audioTag)
        assertEquals(ScrapedMediaType.MOVIE, movie.mediaType)

        val tv = MediaFormatCatalog.parseMediaFilename("Severance.S02E03.1080p.WEB-DL.mkv")
        assertEquals("Severance", tv.cleanTitle)
        assertEquals(2, tv.season)
        assertEquals(3, tv.episode)
        assertEquals(ScrapedMediaType.TV_EPISODE, tv.mediaType)

        val course = MediaFormatCatalog.parseMediaFilename("MIT.CS50.Lecture.04.Memory.mp4")
        assertEquals(ScrapedMediaType.COURSE, course.mediaType)

        val nfo = MediaFormatCatalog.parseNfoXml(
            "<movie><title>沙丘2</title><year>2024</year><rating>8.8</rating><genre>科幻</genre><tmdbid>693134</tmdbid></movie>"
        )
        assertEquals("沙丘2", nfo.title)
        assertEquals(2024, nfo.year)
        assertEquals("693134", nfo.tmdbId)

        val bundle = MediaFormatCatalog.matchSidecarAssets(
            "Dune.2024.mkv",
            listOf("/Movies/Dune.2024.chs&eng.ass", "/Movies/poster.jpg", "/Movies/Fonts/LXGW.ttf")
        )
        assertEquals(1, bundle.subtitles.size)
        assertEquals("bilingual", bundle.subtitles[0].language)
        assertEquals(1, bundle.fonts.size)
        assertEquals("/Movies/poster.jpg", bundle.posterPath)
    }

    @Test
    fun subtitleStudyParsesSrtAssLrcAndLemmatizesOfflineLookup() {
        val srt = "1\n00:00:01,500 --> 00:00:04,200\nWe are synchronizing subtitles.\n我们正在同步字幕。\n"
        val cues = SubtitleStudyEngine.parseSubtitleText(srt, "srt")
        assertEquals(1, cues.size)
        assertEquals("We are synchronizing subtitles.", cues[0].primaryText)
        assertEquals("我们正在同步字幕。", cues[0].secondaryText)

        val cueAt2s = SubtitleStudyEngine.findActiveCueAtMs(cues, 2000L)
        assertNotNull(cueAt2s)

        val hit = SubtitleStudyEngine.lookupWordOffline("synchronizing")
        assertTrue(hit.found)
        assertEquals("synchronize", hit.lemma)
        assertTrue(hit.meaningZh.contains("同步"))

        val tsv = SubtitleStudyEngine.exportVocabToAnkiTsv(
            listOf(
                VocabCardItem(
                    id = "1",
                    word = "synchronize",
                    lemma = "synchronize",
                    phonetic = "/ˈsɪŋkrənaɪz/",
                    pos = "v.",
                    meaningZh = "同步",
                    contextSentence = "We synchronize subtitles.",
                    contextTranslation = "我们同步字幕。",
                    mediaTitle = "Demo",
                    timestampMs = 1500L
                )
            )
        )
        assertTrue(tsv.contains("PinShot_Android_Study"))
        assertTrue(tsv.contains("synchronize"))
    }

    @Test
    fun geekControlsSpeedFrameStepAndTouchGestureWork() {
        assertEquals(0.1f, SubtitleStudyEngine.clampPlaybackSpeed(0.01f), 0.001f)
        assertEquals(4.0f, SubtitleStudyEngine.clampPlaybackSpeed(9.0f), 0.001f)
        assertEquals(1040L, SubtitleStudyEngine.stepFrameMs(1000L, 10_000L, 25.0, 1))
        assertEquals(TouchGestureIntent.SEEK, SubtitleStudyEngine.classifyTouchGesture(60f, 8f, 0.5f))
        assertEquals(TouchGestureIntent.BRIGHTNESS, SubtitleStudyEngine.classifyTouchGesture(4f, -45f, 0.2f))
        assertEquals(TouchGestureIntent.VOLUME, SubtitleStudyEngine.classifyTouchGesture(4f, -45f, 0.8f))
    }

    @Test
    fun mediaSourcesParseWebDavSmbEmbyAndTierGating() {
        assertEquals("smb://192.168.1.10/Media/", MediaSourceClient.normalizeSmbUrl("\\\\192.168.1.10\\Media"))
        assertEquals("", MediaSourceClient.normalizeSmbUrl("smb://host/share/../../etc"))

        val xml = """
            <?xml version="1.0"?><D:multistatus xmlns:D="DAV:">
              <D:response><D:href>/Movies/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat></D:response>
              <D:response><D:href>/Movies/Interstellar.2014.2160p.mkv</D:href><D:propstat><D:prop><D:getcontentlength>4294967296</D:getcontentlength></D:prop></D:propstat></D:response>
            </D:multistatus>
        """.trimIndent()
        val entries = MediaSourceClient.parseWebDavPropfindXml(xml, "/Movies")
        assertEquals(1, entries.size)
        assertEquals("Interstellar.2014.2160p.mkv", entries[0].name)
        assertEquals(MediaAssetKind.VIDEO, entries[0].assetKind)

        val embyJson = """{"Items":[{"Id":"abc123","Name":"Arrival","Type":"Movie","ProductionYear":2016,"CommunityRating":8.1,"Path":"/data/Arrival.2016.mkv"}]}"""
        val src = MediaSourceConfig("s1", "Home Emby", MediaSourceKind.EMBY, "http://192.168.1.10:8096", "/", "", "tok999")
        val embyItems = MediaSourceClient.parseEmbyItemsJson(embyJson, src)
        assertEquals(1, embyItems.size)
        assertEquals("Arrival", embyItems[0].title)
        assertTrue(embyItems[0].playUri.contains("/Videos/abc123/stream"))
        assertFalse(embyItems[0].playUri.contains("api_key="))
        assertEquals("X-Emby-Token:tok999", embyItems[0].authHeader)

        // Encoded traversal & XXE hardening checks
        assertEquals("", MediaSourceClient.normalizeSmbUrl("smb://host/share/%2e%2e/secret"))
        val xxeXml = """<!DOCTYPE foo [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><D:multistatus xmlns:D="DAV:"><D:response><D:href>/&xxe;</D:href></D:response></D:multistatus>"""
        assertTrue(MediaSourceClient.parseWebDavPropfindXml(xxeXml, "/").isEmpty())

        // NaN / Infinity safety & overlapping subtitle binary search
        assertEquals(1.0f, SubtitleStudyEngine.clampPlaybackSpeed(Float.NaN), 0.001f)
        assertEquals(0L, SubtitleStudyEngine.parseTimestampToMs("00:00:NaN"))
        assertEquals("https://nas.local/movie.mkv", WhisperAndEntitlementCore.stripUriCredentials("https://user:pass@nas.local/movie.mkv?api_key=secret#frag"))
        val overlapCues = listOf(
            cn.fwpt.pinshot.mobile.core.BilingualSubtitleCue("c1", 1000L, 6000L, "Long line"),
            cn.fwpt.pinshot.mobile.core.BilingualSubtitleCue("c2", 2000L, 3000L, "Short interjection")
        )
        assertEquals("c1", SubtitleStudyEngine.findActiveCueAtMs(overlapCues, 4500L)?.id)

        val whisperJson = """{"segments":[{"start":0.5,"end":2.5,"text":"Hello world","translation":"你好世界"}]}"""
        val whCues = WhisperAndEntitlementCore.parseWhisperBridgeResponse(whisperJson)
        assertEquals(1, whCues.size)
        assertEquals("Hello world", whCues[0].primaryText)
        assertEquals("你好世界", whCues[0].secondaryText)

        // Free vs Pro tier gating parity
        val freeSnap = EntitlementSnapshot(isPro = false, isTrialActive = false)
        assertTrue(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.UNIVERSAL_MEDIA_PLAYBACK, freeSnap))
        assertFalse(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, freeSnap))
        assertFalse(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.MEDIA_POSTER_WALL, freeSnap))
        assertFalse(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.PRO_VIDEO_ENHANCE, freeSnap))

        val proSnap = EntitlementSnapshot(isPro = true)
        assertTrue(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.AI_SUBTITLE_STUDY, proSnap))
        assertTrue(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.MEDIA_POSTER_WALL, proSnap))
        assertTrue(WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.PRO_VIDEO_ENHANCE, proSnap))
    }

    @Test
    fun hardwareShortcutsQueueAndPreferencesWorkAccurately() {
        assertEquals(
            cn.fwpt.pinshot.mobile.core.HardwareShortcutAction.PLAY_PAUSE,
            cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore.mapHardwareKey("SPACE")
        )
        assertEquals(
            cn.fwpt.pinshot.mobile.core.HardwareShortcutAction.SEEK_FWD_LONG,
            cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore.mapHardwareKey("ARROW_RIGHT", ctrlPressed = true)
        )
        assertEquals(
            cn.fwpt.pinshot.mobile.core.HardwareShortcutAction.SEEK_BACK_FINE,
            cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore.mapHardwareKey("ARROW_LEFT", shiftPressed = true)
        )
        assertEquals(
            0,
            cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore.computeNextQueueIndex(
                2, 3, cn.fwpt.pinshot.mobile.core.MobileRepeatMode.LIST, 1
            )
        )
        assertEquals(
            null,
            cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore.computeNextQueueIndex(
                2, 3, cn.fwpt.pinshot.mobile.core.MobileRepeatMode.OFF, 1
            )
        )
        assertEquals(8, cn.fwpt.pinshot.mobile.core.MobileEqPreset.entries.size)
        assertEquals(
            "cn.fwpt.pinshot.pro.yearly",
            cn.fwpt.pinshot.mobile.billing.PlayBillingManager.PRODUCT_PRO_YEARLY
        )
        assertEquals(
            "cn.fwpt.pinshot.pro.lifetime",
            cn.fwpt.pinshot.mobile.billing.PlayBillingManager.PRODUCT_PRO_LIFETIME
        )
    }

    @Test
    fun licenseRegexAcceptsPsAndFwptSuitePassCodesAndTelemetryBuildsValidPayload() {
        assertTrue(WhisperAndEntitlementCore.isValidLicenseCode("PS-ABCD-1234-EFGH-5678"))
        assertTrue(WhisperAndEntitlementCore.isValidLicenseCode("FWP-PASS-TEST-1234-5678"))
        assertTrue(WhisperAndEntitlementCore.isValidLicenseCode("FWPT-PASS-TEST-1234-5678"))
        assertTrue(WhisperAndEntitlementCore.isValidLicenseCode("  fwp-suite-2026-abcd  "))
        assertFalse(WhisperAndEntitlementCore.isValidLicenseCode("INVALID-1234-5678"))
        assertFalse(WhisperAndEntitlementCore.isValidLicenseCode("FWP-123"))

        val anonId = FwptTelemetryService.generateAnonymousDeviceId()
        assertEquals(32, anonId.length)
        assertTrue(anonId.all { it in '0'..'9' || it in 'a'..'f' })

        val payloadJson = FwptTelemetryService.buildPingPayloadJson(
            deviceId = anonId,
            appVersion = "1.16.0",
            osVersion = "Android 15",
            arch = "arm64-v8a",
            channel = "android-direct",
            deviceName = "Android Pixel 9",
            deviceModel = "Pixel 9",
            locale = "zh-CN"
        )
        val obj = org.json.JSONObject(payloadJson)
        assertEquals("pinshot", obj.getString("appKey"))
        assertEquals("android", obj.getString("os"))
        assertEquals(anonId, obj.getString("deviceId"))
        assertEquals("1.16.0", obj.getString("appVersion"))
        assertEquals("zh-CN", obj.getString("locale"))
    }

    @Test
    fun recursiveFolderScanSortsNaturallySkipsHiddenAndFiltersAudioVideo() {
        val root = Files.createTempDirectory("pinshot_media_folder_test").toFile()
        try {
            File(root, "TopClip.mp4").writeBytes(ByteArray(32))
            val seriesDir = File(root, "Series").apply { mkdirs() }
            File(seriesDir, "第10集.mkv").writeBytes(ByteArray(64))
            File(seriesDir, "第2集.mkv").writeBytes(ByteArray(64))
            File(seriesDir, "第1集.mkv").writeBytes(ByteArray(64))
            val musicDir = File(root, "Album").apply { mkdirs() }
            File(musicDir, "10_Finale.flac").writeBytes(ByteArray(48))
            File(musicDir, "02_Intro.mp3").writeBytes(ByteArray(48))
            val hiddenDir = File(root, ".trashed").apply { mkdirs() }
            File(hiddenDir, "secret.mp3").writeBytes(ByteArray(16))
            File(root, "readme.txt").writeText("ignore non-media")
            File(root, "poster.jpg").writeBytes(ByteArray(16))

            val recursiveItems = MediaFormatCatalog.scanMediaFolderRecursive(root, recursive = true)
            assertEquals(6, recursiveItems.size)
            assertEquals(
                listOf(
                    "Album/02_Intro.mp3",
                    "Album/10_Finale.flac",
                    "Series/第1集.mkv",
                    "Series/第2集.mkv",
                    "Series/第10集.mkv",
                    "TopClip.mp4"
                ),
                recursiveItems.map { it.relativePath }
            )

            val topOnlyItems = MediaFormatCatalog.scanMediaFolderRecursive(root, recursive = false)
            assertEquals(listOf("TopClip.mp4"), topOnlyItems.map { it.fileName })

            val onlyAudio = MediaFormatCatalog.filterMediaQueueItems(recursiveItems, MediaQueueKindFilter.AUDIO)
            assertEquals(2, onlyAudio.size)
            assertTrue(onlyAudio.all { it.assetKind == MediaAssetKind.AUDIO })

            val onlyVideo = MediaFormatCatalog.filterMediaQueueItems(recursiveItems, MediaQueueKindFilter.VIDEO)
            assertEquals(4, onlyVideo.size)
            assertTrue(onlyVideo.all { it.assetKind == MediaAssetKind.VIDEO })

            val queried = MediaFormatCatalog.filterMediaQueueItems(recursiveItems, MediaQueueKindFilter.ALL, "第2集")
            assertEquals(1, queried.size)
            assertEquals("第2集.mkv", queried.first().fileName)
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun fisherYatesShuffleDeckAndFourRepeatModesBehaveDeterministically() {
        // 1) LIST wraps at both ends
        assertEquals(0, MediaFormatCatalog.stepQueueIndex(4, 5, MediaRepeatMode.LIST, direction = 1).nextIndex)
        assertEquals(4, MediaFormatCatalog.stepQueueIndex(0, 5, MediaRepeatMode.LIST, direction = -1).nextIndex)

        // 2) ONE repeats current track on natural end, advances on manual skip
        assertEquals(
            2,
            MediaFormatCatalog.stepQueueIndex(2, 5, MediaRepeatMode.ONE, direction = 1, manualSkip = false).nextIndex
        )
        assertEquals(
            3,
            MediaFormatCatalog.stepQueueIndex(2, 5, MediaRepeatMode.ONE, direction = 1, manualSkip = true).nextIndex
        )

        // 3) OFF stops cleanly at end of queue
        assertEquals(3, MediaFormatCatalog.stepQueueIndex(2, 4, MediaRepeatMode.OFF, direction = 1).nextIndex)
        assertNull(MediaFormatCatalog.stepQueueIndex(3, 4, MediaRepeatMode.OFF, direction = 1).nextIndex)
        assertNull(MediaFormatCatalog.stepQueueIndex(0, 4, MediaRepeatMode.OFF, direction = -1).nextIndex)

        // 4) SHUFFLE uses Fisher-Yates deck without premature repeats + preserves exact backward history
        val rng = Random(20261226)
        val n = 6
        var cur = 2
        var deck = MediaFormatCatalog.buildShuffledOrder(n, anchorIndex = cur, random = rng)
        var cursor = 0
        assertEquals(cur, deck[0])
        assertEquals((0 until n).toSet(), deck.toSet())

        val playedCycle = mutableListOf(cur)
        repeat(n - 1) {
            val step = MediaFormatCatalog.stepQueueIndex(
                currentIndex = cur,
                queueSize = n,
                repeatMode = MediaRepeatMode.SHUFFLE,
                direction = 1,
                shuffleDeck = deck,
                shuffleCursor = cursor,
                manualSkip = true,
                random = rng
            )
            cur = step.nextIndex!!
            deck = step.shuffleDeck
            cursor = step.shuffleCursor
            playedCycle.add(cur)
        }
        // Every track in [0, 6) played once before any repeat
        assertEquals(n, playedCycle.size)
        assertEquals((0 until n).toSet(), playedCycle.toSet())

        // Stepping backwards 3 times retraces exact played history
        for (backStep in 1..3) {
            val prev = MediaFormatCatalog.stepQueueIndex(
                currentIndex = cur,
                queueSize = n,
                repeatMode = MediaRepeatMode.SHUFFLE,
                direction = -1,
                shuffleDeck = deck,
                shuffleCursor = cursor,
                manualSkip = true,
                random = rng
            )
            cur = prev.nextIndex!!
            deck = prev.shuffleDeck
            cursor = prev.shuffleCursor
            assertEquals(playedCycle[n - 1 - backStep], cur)
        }

        // Fast-forward back to end of cycle, then advance one more step to trigger reshuffle
        while (cursor < n - 1) {
            val fwd = MediaFormatCatalog.stepQueueIndex(cur, n, MediaRepeatMode.SHUFFLE, 1, deck, cursor, true, rng)
            cur = fwd.nextIndex!!; deck = fwd.shuffleDeck; cursor = fwd.shuffleCursor
        }
        val lastOfFirstCycle = cur
        val nextCycleStart = MediaFormatCatalog.stepQueueIndex(cur, n, MediaRepeatMode.SHUFFLE, 1, deck, cursor, true, rng)
        assertNotNull(nextCycleStart.nextIndex)
        assertEquals(0, nextCycleStart.shuffleCursor)
        assertEquals((0 until n).toSet(), nextCycleStart.shuffleDeck.toSet())
        assertNotEquals("Reshuffled deck must not repeat last track back-to-back", lastOfFirstCycle, nextCycleStart.nextIndex)
    }
}
