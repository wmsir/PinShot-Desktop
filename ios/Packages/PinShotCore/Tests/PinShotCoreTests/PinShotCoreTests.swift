import XCTest
@testable import PinShotCore

final class PinShotCoreTests: XCTestCase {
    func testFormatCatalogAndVlcRouting() {
        for v in ["film.mkv", "legacy.rmvb", "clip.avi", "bluray.m2ts", "web.mp4", "stream.flv"] {
            XCTAssertEqual(MediaFormatCatalog.classifyAssetKind(v), .video)
            XCTAssertTrue(MediaFormatCatalog.isPlayableMedia(v))
        }
        for a in ["hifi.flac", "lossless.ape", "dsd.dsf", "surround.dts", "track.mp3", "voice.opus"] {
            XCTAssertEqual(MediaFormatCatalog.classifyAssetKind(a), .audio)
            XCTAssertTrue(MediaFormatCatalog.isPlayableMedia(a))
        }
        XCTAssertTrue(MediaFormatCatalog.prefersVlcEngine("movie.mkv"))
        XCTAssertTrue(MediaFormatCatalog.prefersVlcEngine("smb://192.168.1.10/Media/a.mp4"))
        XCTAssertFalse(MediaFormatCatalog.prefersVlcEngine("lecture.mp4"))

        let parsed = MediaFormatCatalog.parseMediaFilename("Dune.Part.Two.2024.2160p.HEVC.DV.Atmos.mkv")
        XCTAssertEqual(parsed.cleanTitle, "Dune Part Two")
        XCTAssertEqual(parsed.year, 2024)
        XCTAssertEqual(parsed.resolution, "4K")
        XCTAssertEqual(parsed.hdrTag, "Dolby Vision")
        XCTAssertEqual(parsed.audioTag, "Atmos")
        XCTAssertEqual(parsed.mediaType, .movie)
    }

    func testSubtitleStudyAndOfflineLookup() {
        let srt = "1\n00:00:01,500 --> 00:00:04,200\nWe are synchronizing subtitles.\n我们正在同步字幕。\n"
        let cues = SubtitleStudyEngine.parseSubtitleText(srt, formatHint: "srt")
        XCTAssertEqual(cues.count, 1)
        XCTAssertEqual(cues[0].primaryText, "We are synchronizing subtitles.")
        XCTAssertEqual(cues[0].secondaryText, "我们正在同步字幕。")

        let hit = SubtitleStudyEngine.lookupWordOffline("synchronizing")
        XCTAssertTrue(hit.found)
        XCTAssertEqual(hit.lemma, "synchronize")
        XCTAssertTrue(hit.meaningZh.contains("同步"))

        XCTAssertEqual(SubtitleStudyEngine.stepFrameMs(currentMs: 1000, durationMs: 10000, fps: 25, deltaFrames: 1), 1040)
        XCTAssertEqual(SubtitleStudyEngine.classifyTouchGesture(deltaX: 60, deltaY: 5, startXRatio: 0.5), .seek)
        XCTAssertEqual(SubtitleStudyEngine.classifyTouchGesture(deltaX: 4, deltaY: -40, startXRatio: 0.2), .brightness)
        XCTAssertEqual(SubtitleStudyEngine.classifyTouchGesture(deltaX: 4, deltaY: -40, startXRatio: 0.8), .volume)
    }

    func testPlayerPreferencesQueueAndWebDavScraper() {
        XCTAssertEqual(PlayerPreferences.computeNextQueueIndex(currentIndex: 2, queueCount: 3, repeatMode: .list, direction: 1), 0)
        XCTAssertEqual(PlayerPreferences.computeNextQueueIndex(currentIndex: 2, queueCount: 3, repeatMode: .off, direction: 1), nil)
        XCTAssertEqual(PlayerPreferences.iPadShortcutCatalog.count, 21)
        XCTAssertFalse(ProFeatureKey.universalMediaPlayback.requiresPro)
        XCTAssertTrue(ProFeatureKey.aiSubtitleStudy.requiresPro)

        XCTAssertEqual(MediaSourceScraper.normalizeSmbURL("\\\\192.168.1.10\\Media"), "smb://192.168.1.10/Media/")
        XCTAssertEqual(MediaSourceScraper.normalizeSmbURL("smb://host/share/../../etc"), "")
        let smbDirect = MediaSourceScraper.buildSmbTarget(endpoint: "smb://192.168.1.10/Media", rootPath: "/Movies/Arrival.2016.mkv")
        XCTAssertEqual(smbDirect?.isDirectMedia, true)
        XCTAssertEqual(smbDirect?.url, "smb://192.168.1.10/Media/Movies/Arrival.2016.mkv")
        XCTAssertEqual(smbDirect?.fileName, "Arrival.2016.mkv")
        let smbDir = MediaSourceScraper.buildSmbTarget(endpoint: "smb://192.168.1.10/Media", rootPath: "/Movies")
        XCTAssertEqual(smbDir?.isDirectMedia, false)
        XCTAssertNil(MediaSourceScraper.buildSmbTarget(endpoint: "smb://192.168.1.10/Media", rootPath: "../secret.mkv"))

        let xml = """
        <?xml version="1.0"?><D:multistatus xmlns:D="DAV:">
          <D:response><D:href>/Movies/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat></D:response>
          <D:response><D:href>/Movies/Arrival.2016.mkv</D:href><D:propstat><D:prop></D:prop></D:propstat></D:response>
        </D:multistatus>
        """
        let entries = MediaSourceScraper.parseWebDavPropfindXML(xml, rootPath: "/Movies")
        XCTAssertEqual(entries.count, 1)
        XCTAssertEqual(entries[0].name, "Arrival.2016.mkv")
        XCTAssertEqual(entries[0].assetKind, .video)

        // Security & performance hardening tests
        XCTAssertEqual(MediaSourceScraper.normalizeSmbURL("smb://host/share/%2e%2e/secret"), "")
        let xxeXml = #"<!DOCTYPE foo [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><D:multistatus xmlns:D="DAV:"><D:response><D:href>/&xxe;</D:href></D:response></D:multistatus>"#
        XCTAssertTrue(MediaSourceScraper.parseWebDavPropfindXML(xxeXml, rootPath: "/").isEmpty)

        let embyStream = MediaSourceScraper.buildEmbyStreamURL(baseEndpoint: "http://nas:8096", itemId: "abc123", isAudio: false, apiKey: "secret")
        XCTAssertTrue(embyStream.contains("/Videos/abc123/stream"))
        XCTAssertFalse(embyStream.contains("api_key="))
        XCTAssertEqual(MediaSourceScraper.buildEmbyStreamURL(baseEndpoint: "http://nas:8096", itemId: "../etc", isAudio: false), "")

        let embyData = Data(#"{"Items":[{"Id":"abc123","Name":"Arrival","Type":"Movie","ProductionYear":2016,"Path":"/data/Arrival.2016.mkv"}]}"#.utf8)
        let embySrc = MediaSourceConfig(id: "s1", name: "Emby", kind: .emby, endpoint: "http://nas:8096", secret: "tok999")
        let embyItems = MediaSourceScraper.parseEmbyItemsJSON(embyData, source: embySrc)
        XCTAssertEqual(embyItems.count, 1)
        XCTAssertEqual(embyItems[0].authHeader, "X-Emby-Token:tok999")

        XCTAssertEqual(SubtitleStudyEngine.clampPlaybackSpeed(.nan), 1.0, accuracy: 0.001)
        XCTAssertEqual(SubtitleStudyEngine.parseTimestampToMs("00:00:NaN"), 0)
        let overlapCues = [
            BilingualSubtitleCue(id: "c1", startMs: 1000, endMs: 6000, primaryText: "Long line"),
            BilingualSubtitleCue(id: "c2", startMs: 2000, endMs: 3000, primaryText: "Short")
        ]
        XCTAssertEqual(SubtitleStudyEngine.findActiveCue(in: overlapCues, atMs: 4500)?.id, "c1")
    }
}
