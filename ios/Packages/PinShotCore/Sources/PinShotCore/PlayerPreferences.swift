import Foundation

public enum SwipeGestureAction: String, Codable, CaseIterable, Sendable {
    case brightness, volume, disabled

    public var label: String {
        switch self {
        case .brightness: return "屏幕亮度"
        case .volume: return "媒体音量 (最高200%)"
        case .disabled: return "关闭手势"
        }
    }

    public func next() -> SwipeGestureAction {
        let all = Self.allCases
        return all[(all.firstIndex(of: self)! + 1) % all.count]
    }
}

public enum PlayerRepeatMode: String, Codable, CaseIterable, Sendable {
    case list, one, shuffle, off

    public var label: String {
        switch self {
        case .list: return "列表循环"
        case .one: return "单曲循环"
        case .shuffle: return "随机播放"
        case .off: return "顺序播放"
        }
    }

    public var mediaRepeatMode: MediaRepeatMode {
        switch self {
        case .list: return .list
        case .one: return .one
        case .shuffle: return .shuffle
        case .off: return .off
        }
    }

    public init(_ mode: MediaRepeatMode) {
        switch mode {
        case .list: self = .list
        case .one: self = .one
        case .shuffle: self = .shuffle
        case .off: self = .off
        }
    }

    public func next() -> PlayerRepeatMode {
        let all = Self.allCases
        return all[(all.firstIndex(of: self)! + 1) % all.count]
    }
}

public enum VideoAspectMode: String, Codable, CaseIterable, Sendable {
    case fit, fill, ratio16x9, ratio21x9

    public var label: String {
        switch self {
        case .fit: return "原始自适应"
        case .fill: return "铺满裁切"
        case .ratio16x9: return "16:9 宽屏"
        case .ratio21x9: return "21:9 影院"
        }
    }

    public func next() -> VideoAspectMode {
        let all = Self.allCases
        return all[(all.firstIndex(of: self)! + 1) % all.count]
    }
}

public enum AudioEqPreset: String, Codable, CaseIterable, Sendable {
    case flat, voiceStudy, cinemaBass, pop, classical, rock, acoustic, lateNight

    public var label: String {
        switch self {
        case .flat: return "原声直出"
        case .voiceStudy: return "人声精听"
        case .cinemaBass: return "影院低音"
        case .pop: return "流行音乐"
        case .classical: return "古典交响"
        case .rock: return "摇滚现场"
        case .acoustic: return "民谣原声"
        case .lateNight: return "深夜护耳"
        }
    }

    public func next() -> AudioEqPreset {
        let all = Self.allCases
        return all[(all.firstIndex(of: self)! + 1) % all.count]
    }
}

public enum ProFeatureKey: String, Codable, Sendable {
    case universalMediaPlayback = "universal_media_playback"
    case basicCaptureAnnotate = "basic_capture_annotate"
    case unlimitedPin = "unlimited_pin"
    case longScreenshot = "long_screenshot"
    case advancedAnnotation = "advanced_annotation"
    case offlineOcr = "offline_ocr"
    case screenRecord = "screen_record"
    case cloudUpload = "cloud_upload"
    case guideExport = "guide_export"
    case aiSubtitleStudy = "ai_subtitle_study"
    case mediaPosterWall = "media_poster_wall"
    case proVideoEnhance = "pro_video_enhance"

    public var requiresPro: Bool {
        self != .universalMediaPlayback && self != .basicCaptureAnnotate
    }
}

public struct ShortcutItem: Identifiable, Sendable {
    public let id: String
    public let label: String
    public let keyHint: String
}

public struct PlayerPreferences: Codable, Equatable, Sendable {
    public var doubleTapSeekSec: Int = 10
    public var longPressSpeed: Double = 2.0
    public var leftSwipeAction: SwipeGestureAction = .brightness
    public var rightSwipeAction: SwipeGestureAction = .volume
    public var seekSensitivity: Double = 1.0
    public var autoResume: Bool = true
    public var autoPlayNext: Bool = true
    public var skipIntroSec: Int = 0
    public var skipOutroSec: Int = 0
    public var repeatMode: PlayerRepeatMode = .list
    public var sleepTimerMinutes: Int = 0
    public var backgroundAudioEnabled: Bool = true
    public var preservePitch: Bool = true
    public var maxVolumePercent: Int = 200
    public var subtitleFontSizePt: Int = 18
    public var subtitleBgOpacity: Double = 0.72
    public var pauseOnWordLookup: Bool = true
    public var autoSpeakOnWordLookup: Bool = false
    public var aspectMode: VideoAspectMode = .fit
    public var eqPreset: AudioEqPreset = .flat
    public var showSyncedLyricsInAudio: Bool = true

    public init() {}

    public static let iPadShortcutCatalog: [ShortcutItem] = [
        ShortcutItem(id: "play", label: "播放 / 暂停", keyHint: "Space / K"),
        ShortcutItem(id: "back", label: "快退（短跨步）", keyHint: "←"),
        ShortcutItem(id: "fwd", label: "快进（短跨步）", keyHint: "→"),
        ShortcutItem(id: "back30", label: "大幅快退 30 秒", keyHint: "⌘← / J"),
        ShortcutItem(id: "fwd30", label: "大幅快进 30 秒", keyHint: "⌘→ / L"),
        ShortcutItem(id: "fprev", label: "逐帧后退 -1F", keyHint: ","),
        ShortcutItem(id: "fnext", label: "逐帧前进 +1F", keyHint: "."),
        ShortcutItem(id: "sreset", label: "恢复 1.0× 原速", keyHint: "Z"),
        ShortcutItem(id: "sdown", label: "精细减速 -0.1×", keyHint: "X / ["),
        ShortcutItem(id: "sup", label: "精细加速 +0.1×", keyHint: "C / ]"),
        ShortcutItem(id: "vup", label: "音量增大 +5%", keyHint: "↑"),
        ShortcutItem(id: "vdown", label: "音量减小 -5%", keyHint: "↓"),
        ShortcutItem(id: "mute", label: "静音切换", keyHint: "M"),
        ShortcutItem(id: "sub", label: "切换字幕模式", keyHint: "S"),
        ShortcutItem(id: "aba", label: "设定 A-B 起点 A", keyHint: "A"),
        ShortcutItem(id: "abb", label: "设定 A-B 终点 B 循环", keyHint: "B"),
        ShortcutItem(id: "rep", label: "切换循环模式", keyHint: "R"),
        ShortcutItem(id: "asp", label: "切换画面比例", keyHint: "V"),
        ShortcutItem(id: "pip", label: "开启画中画 (PiP)", keyHint: "P"),
        ShortcutItem(id: "prev", label: "上一集 / 上一曲", keyHint: "⌘["),
        ShortcutItem(id: "next", label: "下一集 / 下一曲", keyHint: "⌘]")
    ]

    public static func computeNextQueueIndex(
        currentIndex: Int,
        queueCount: Int,
        repeatMode: PlayerRepeatMode,
        direction: Int,
        randomUnit: Double = Double.random(in: 0..<1)
    ) -> Int? {
        guard queueCount > 0 else { return nil }
        if repeatMode == .one && direction > 0 {
            return max(0, min(queueCount - 1, currentIndex))
        }
        if repeatMode == .shuffle {
            if queueCount == 1 { return 0 }
            var idx = Int(min(0.9999, max(0.0, randomUnit)) * Double(queueCount))
            if idx == currentIndex { idx = (idx + 1) % queueCount }
            return idx
        }
        let next = currentIndex + direction
        if next >= 0 && next < queueCount { return next }
        if repeatMode == .list {
            return ((next % queueCount) + queueCount) % queueCount
        }
        return nil
    }
}
