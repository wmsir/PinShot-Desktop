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
    }
}
