import PinShotCore
import StoreKit
import SwiftUI
import UIKit
import UniformTypeIdentifiers

private final class SameOriginRedirectDelegate: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        let orig = task.originalRequest?.url
        let next = request.url
        let sameOrigin = orig?.scheme?.lowercased() == next?.scheme?.lowercased()
            && orig?.host?.lowercased() == next?.host?.lowercased()
            && orig?.port == next?.port
        if sameOrigin {
            completionHandler(request)
        } else {
            var sanitized = request
            sanitized.setValue(nil, forHTTPHeaderField: "Authorization")
            sanitized.setValue(nil, forHTTPHeaderField: "X-Emby-Token")
            completionHandler(sanitized)
        }
    }
}

private let pinShotSecureURLSession: URLSession = {
    let config = URLSessionConfiguration.ephemeral
    config.timeoutIntervalForRequest = 20
    config.timeoutIntervalForResource = 45
    return URLSession(configuration: config, delegate: SameOriginRedirectDelegate(), delegateQueue: nil)
}()

private enum PinShotTheme {
    static let canvas = Color(red: 11.0 / 255.0, green: 14.0 / 255.0, blue: 20.0 / 255.0)
    static let stage = Color(red: 8.0 / 255.0, green: 12.0 / 255.0, blue: 19.0 / 255.0)
    static let card = Color(red: 20.0 / 255.0, green: 26.0 / 255.0, blue: 38.0 / 255.0)
    static let elevated = Color(red: 27.0 / 255.0, green: 36.0 / 255.0, blue: 54.0 / 255.0)
    static let borderSubtle = Color(red: 34.0 / 255.0, green: 45.0 / 255.0, blue: 64.0 / 255.0)
    static let borderStrong = Color(red: 51.0 / 255.0, green: 67.0 / 255.0, blue: 94.0 / 255.0)
    static let brandPrimary = Color(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0)
    static let brandText = Color(red: 96.0 / 255.0, green: 165.0 / 255.0, blue: 250.0 / 255.0)
    static let brandSoft = Color(red: 59.0 / 255.0, green: 130.0 / 255.0, blue: 246.0 / 255.0).opacity(0.16)
    static let brandRing = Color(red: 96.0 / 255.0, green: 165.0 / 255.0, blue: 250.0 / 255.0).opacity(0.36)
    static let proBg = Color(red: 245.0 / 255.0, green: 158.0 / 255.0, blue: 11.0 / 255.0).opacity(0.16)
    static let proText = Color(red: 252.0 / 255.0, green: 211.0 / 255.0, blue: 77.0 / 255.0)
    static let proBorder = Color(red: 251.0 / 255.0, green: 191.0 / 255.0, blue: 36.0 / 255.0).opacity(0.38)
    static let textPrimary = Color(red: 241.0 / 255.0, green: 245.0 / 255.0, blue: 249.0 / 255.0)
    static let textMuted = Color(red: 148.0 / 255.0, green: 163.0 / 255.0, blue: 184.0 / 255.0)
}

struct PinShotRootView: View {
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var player: DualEnginePlayerController
    @AppStorage(FwptTelemetryService.optOutKey) private var telemetryOptOut: Bool = false

    @State private var selectedTab: Int = 0
    @State private var posterFilter: String = "ALL"
    @State private var prefs: PlayerPreferences = Self.loadPrefs()
    @State private var posters: [MediaPosterItem] = []
    @State private var sources: [MediaSourceConfig] = Self.loadSources()
    @State private var vocabCards: [VocabCardItem] = Self.loadVocab()
    @State private var subtitles: [BilingualSubtitleCue] = []
    @State private var activeCue: BilingualSubtitleCue?
    @State private var activeCueTokens: [SubtitleWordToken] = []
    @State private var bannerMessage: String = ""

    @State private var showMediaImporter = false
    @State private var showSubtitleImporter = false
    @State private var showFontImporter = false

    @State private var enhanceMode: IosVideoEnhanceMode = .original
    @State private var subtitleMode: String = "bilingual"
    @State private var screenLocked: Bool = false
    @State private var showQueueSheet: Bool = false
    @State private var hudText: String = ""
    @State private var abStartMs: Int64 = -1
    @State private var abEndMs: Int64 = -1
    @State private var abEnabled: Bool = false
    @State private var sleepDeadline: Date?
    @State private var lookupHit: WordLookupResult?
    @State private var lookupSentence: String = ""
    @State private var lookupTranslation: String = ""

    // Scrubbing & touch-gesture baseline states (prevents cumulative runaway)
    @State private var isScrubbing: Bool = false
    @State private var scrubPositionMs: Double = 0
    @State private var dragLockedIntent: TouchGestureIntent = .none
    @State private var dragStartMs: Int64 = 0
    @State private var dragStartBrightness: CGFloat = 0.75
    @State private var dragStartVolume: Int = 100
    @State private var dragActive: Bool = false
    @State private var preBoostSpeed: Double = 1.0
    @State private var outroHandledItemId: String = ""

    // Source form state
    @State private var srcKind: MediaSourceKind = .webDav
    @State private var srcName: String = "家庭 NAS 片库"
    @State private var srcEndpoint: String = ""
    @State private var srcRootPath: String = "/Movies"
    @State private var srcUser: String = ""
    @State private var srcSecret: String = ""

    var body: some View {
        TabView(selection: $selectedTab) {
            playerTab
                .tabItem { Label("影院播放", systemImage: "play.rectangle.fill") }
                .tag(0)

            posterWallTab
                .tabItem { Label("海报墙", systemImage: "film.stack.fill") }
                .tag(1)

            sourcesTab
                .tabItem { Label("云盘/NAS", systemImage: "externaldrive.connected.to.line.below.fill") }
                .tag(2)

            settingsAndProTab
                .tabItem { Label("设置/Pro", systemImage: "slider.horizontal.3") }
                .tag(3)
        }
        .tint(PinShotTheme.brandPrimary)
        .onAppear {
            player.onTrackEnded = { handleTrackEnded() }
            player.onRemoteNext = { playAdjacent(1) }
            player.onRemotePrev = { playAdjacent(-1) }
        }
        .onChange(of: player.currentMs) { curMs in
            refreshActiveCue(atMs: curMs)
            if abEnabled && abStartMs >= 0 && abEndMs > abStartMs && curMs >= abEndMs {
                player.seek(toMs: abStartMs)
            }
            if prefs.skipOutroSec > 0 && player.durationMs > Int64((prefs.skipOutroSec + 15) * 1000) {
                let outroStart = player.durationMs - Int64(prefs.skipOutroSec * 1000)
                let curId = player.activeItem?.id ?? ""
                if curMs >= outroStart && player.isPlaying && !curId.isEmpty && outroHandledItemId != curId {
                    outroHandledItemId = curId
                    handleTrackEnded()
                }
            }
            if let deadline = sleepDeadline, Date() >= deadline {
                sleepDeadline = nil
                prefs.sleepTimerMinutes = 0
                player.pause()
                flashHud("睡眠定时已到，已自动暂停")
            }
        }
        .onChange(of: subtitles) { _ in
            refreshActiveCue(atMs: player.currentMs)
        }
        .onOpenURL { url in
            openLocalMediaURL(url)
        }
        .fileImporter(
            isPresented: $showMediaImporter,
            allowedContentTypes: [.movie, .audio, .data, .item],
            allowsMultipleSelection: false
        ) { result in
            if case .success(let urls) = result, let url = urls.first {
                openLocalMediaURL(url)
            }
        }
        .fileImporter(
            isPresented: $showSubtitleImporter,
            allowedContentTypes: [.plainText, .data, .item],
            allowsMultipleSelection: false
        ) { result in
            if case .success(let urls) = result, let url = urls.first {
                loadSubtitleURL(url)
            }
        }
        .fileImporter(
            isPresented: $showFontImporter,
            allowedContentTypes: [.font, .data, .item],
            allowsMultipleSelection: false
        ) { result in
            if case .success(let urls) = result, let url = urls.first {
                let accessed = url.startAccessingSecurityScopedResource()
                defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                if let fam = player.registerExternalFont(from: url) {
                    flashHud("外挂字体已加载：\(fam)")
                } else {
                    flashHud("字体加载失败")
                }
            }
        }
    }

    // MARK: - Tab 1: Cinema Player with Touch Gestures & iPad Keyboard Shortcuts

    private var playerTab: some View {
        VStack(spacing: 0) {
            if !bannerMessage.isEmpty {
                HStack(spacing: 8) {
                    Text(bannerMessage)
                        .font(.caption)
                        .foregroundStyle(PinShotTheme.brandText)
                        .lineLimit(2)
                    Spacer()
                    Button {
                        bannerMessage = ""
                    } label: {
                        Image(systemName: "xmark")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(PinShotTheme.brandText)
                            .frame(width: 26, height: 26)
                    }
                    .accessibilityLabel("关闭提示")
                }
                .padding(.leading, 12)
                .padding(.trailing, 6)
                .padding(.vertical, 6)
                .background(PinShotTheme.brandSoft)
                .overlay(
                    RoundedRectangle(cornerRadius: 10)
                        .stroke(PinShotTheme.brandRing, lineWidth: 1)
                )
                .clipShape(RoundedRectangle(cornerRadius: 10))
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(PinShotTheme.canvas)
            }

            if !screenLocked {
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(player.activeItem?.title ?? "PinShot 全能影音播放台")
                            .font(.subheadline.bold())
                            .foregroundStyle(PinShotTheme.textPrimary)
                            .lineLimit(1)
                        Text("\(player.activeEngine.rawValue) · \(prefs.repeatMode.label) · \(prefs.eqPreset.label)")
                            .font(.caption2)
                            .foregroundStyle(PinShotTheme.textMuted)
                            .lineLimit(1)
                    }
                    Spacer()
                    Button("队列(\(posters.count))") { showQueueSheet = true }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    Button("打开文件") { showMediaImporter = true }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.mini)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(PinShotTheme.card)
                Rectangle()
                    .fill(PinShotTheme.borderSubtle)
                    .frame(height: 1)
            }

            // Cinema Viewport + Gestures
            GeometryReader { geo in
                ZStack {
                    PinShotTheme.stage

                    VideoSurfaceRepresentable(controller: player)
                        .brightness(enhanceMode == .night ? 0.14 : enhanceMode == .lecture ? 0.04 : 0)
                        .contrast(enhanceMode == .lecture ? 1.14 : enhanceMode == .cinema ? 1.12 : 1.0)
                        .saturation(enhanceMode == .cinema ? 1.24 : 1.0)
                        .opacity(player.activeItem?.assetKind == .audio ? 0.01 : 1.0)

                    if player.activeItem == nil {
                        VStack(spacing: 12) {
                            ZStack {
                                RoundedRectangle(cornerRadius: 16)
                                    .fill(PinShotTheme.brandSoft)
                                    .frame(width: 64, height: 64)
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 16)
                                            .stroke(PinShotTheme.brandRing, lineWidth: 1)
                                    )
                                Image(systemName: "film")
                                    .font(.system(size: 28, weight: .semibold))
                                    .foregroundStyle(PinShotTheme.brandText)
                            }
                            Text("全格式视频/音频 · 离线 AI 精听")
                                .font(.headline)
                                .foregroundStyle(PinShotTheme.textPrimary)
                            Text("内置 VLCKit + AVPlayer 双引擎，通吃 MKV/AVI/RMVB/FLAC/APE/DTS 与 SMB/WebDAV/Emby")
                                .font(.caption)
                                .foregroundStyle(PinShotTheme.textMuted)
                                .multilineTextAlignment(.center)
                                .padding(.horizontal, 28)
                            HStack(spacing: 10) {
                                Button("打开本地视频 / 音频") { showMediaImporter = true }
                                    .buttonStyle(.borderedProminent)
                                Button("海报墙") { selectedTab = 1 }
                                    .buttonStyle(.bordered)
                            }
                        }
                    } else if player.activeItem?.assetKind == .audio {
                        audioLyricsOverlay
                    }

                    // Screen lock button
                    VStack {
                        Spacer()
                        HStack {
                            Button {
                                screenLocked.toggle()
                                flashHud(screenLocked ? "屏幕防误触已锁定" : "屏幕已解锁")
                            } label: {
                                Image(systemName: screenLocked ? "lock.fill" : "lock.open")
                                    .foregroundStyle(screenLocked ? PinShotTheme.brandText : PinShotTheme.textPrimary)
                                    .frame(width: 40, height: 40)
                                    .background(PinShotTheme.card.opacity(0.86))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 10)
                                            .stroke(screenLocked ? PinShotTheme.brandRing : PinShotTheme.borderSubtle, lineWidth: 1)
                                    )
                                    .clipShape(RoundedRectangle(cornerRadius: 10))
                            }
                            .accessibilityLabel(screenLocked ? "解锁屏幕" : "锁定屏幕防误触")
                            .padding(.leading, 10)
                            Spacer()
                        }
                        Spacer()
                    }

                    if !hudText.isEmpty {
                        VStack {
                            Text(hudText)
                                .font(.caption.bold().monospacedDigit())
                                .foregroundStyle(PinShotTheme.textPrimary)
                                .padding(.horizontal, 14)
                                .padding(.vertical, 6)
                                .background(PinShotTheme.canvas.opacity(0.88))
                                .overlay(
                                    Capsule()
                                        .stroke(PinShotTheme.brandRing, lineWidth: 1)
                                )
                                .clipShape(Capsule())
                                .padding(.top, 16)
                            Spacer()
                        }
                    }

                    // Clickable Bilingual Subtitle Overlay (cached cue & tokens)
                    if let cue = activeCue,
                       subtitleMode != "off",
                       !(player.activeItem?.assetKind == .audio && prefs.showSyncedLyricsInAudio) {
                        VStack {
                            Spacer()
                            VStack(spacing: 4) {
                                if subtitleMode != "secondary" {
                                    WrapWordFlowView(tokens: activeCueTokens, fontSize: CGFloat(prefs.subtitleFontSizePt), fontName: player.registeredFontName) { word in
                                        guard !screenLocked else { return }
                                        if prefs.pauseOnWordLookup { player.pause() }
                                        if prefs.autoSpeakOnWordLookup { player.speakEnglishWord(word) }
                                        lookupSentence = cue.primaryText
                                        lookupTranslation = cue.secondaryText
                                        lookupHit = SubtitleStudyEngine.lookupWordOffline(word)
                                    }
                                }
                                if (subtitleMode == "bilingual" || subtitleMode == "secondary") && !cue.secondaryText.isEmpty {
                                    Text(cue.secondaryText)
                                        .font(.system(size: CGFloat(max(12, prefs.subtitleFontSizePt - 3))))
                                        .foregroundStyle(Color(red: 186.0 / 255.0, green: 230.0 / 255.0, blue: 253.0 / 255.0))
                                        .multilineTextAlignment(.center)
                                }
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(PinShotTheme.canvas.opacity(prefs.subtitleBgOpacity))
                            .clipShape(RoundedRectangle(cornerRadius: 10))
                            .padding(.horizontal, 12)
                            .padding(.bottom, 12)
                        }
                    }

                    if let hit = lookupHit, !screenLocked {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack(spacing: 10) {
                                Text("\(hit.query) \(hit.phonetic) \(hit.pos)")
                                    .font(.subheadline.bold())
                                    .foregroundStyle(PinShotTheme.brandText)
                                Spacer()
                                Button { player.speakEnglishWord(hit.lemma.isEmpty ? hit.query : hit.lemma) } label: {
                                    Image(systemName: "speaker.wave.2.fill")
                                        .foregroundStyle(PinShotTheme.brandText)
                                }
                                .accessibilityLabel("英文朗读")
                                Button {
                                    lookupHit = nil
                                } label: {
                                    Image(systemName: "xmark")
                                        .font(.subheadline.weight(.semibold))
                                        .foregroundStyle(PinShotTheme.textMuted)
                                }
                                .accessibilityLabel("关闭查词弹窗")
                            }
                            Text(hit.meaningZh)
                                .font(.subheadline)
                                .foregroundStyle(PinShotTheme.textPrimary)
                            Button("+ 加入精听生词本") {
                                saveVocabHit(hit)
                            }
                            .buttonStyle(.borderedProminent)
                            .frame(maxWidth: .infinity)
                        }
                        .padding(14)
                        .background(PinShotTheme.card.opacity(0.97))
                        .overlay(
                            RoundedRectangle(cornerRadius: 14)
                                .stroke(PinShotTheme.borderStrong, lineWidth: 1)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                        .padding(20)
                    }
                }
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 16)
                        .onChanged { val in
                            guard !screenLocked else { return }
                            if !dragActive {
                                dragActive = true
                                dragStartMs = player.currentMs
                                dragStartBrightness = activeScreen()?.brightness ?? 0.75
                                dragStartVolume = player.volumePercent
                                dragLockedIntent = .none
                            }
                            let ratio = Double(val.startLocation.x / max(1, geo.size.width))
                            if dragLockedIntent == .none {
                                dragLockedIntent = SubtitleStudyEngine.classifyTouchGesture(
                                    deltaX: Double(val.translation.width),
                                    deltaY: Double(val.translation.height),
                                    startXRatio: ratio
                                )
                            }
                            switch dragLockedIntent {
                            case .seek:
                                let deltaMs = Int64(Double(val.translation.width) * 70.0 * prefs.seekSensitivity)
                                let target = max(0, min(player.durationMs, dragStartMs + deltaMs))
                                flashHud("手势定位 \(SubtitleStudyEngine.formatMsToClock(target))")
                            case .brightness:
                                applyVerticalSwipeAction(prefs.leftSwipeAction, translationY: val.translation.height)
                            case .volume:
                                applyVerticalSwipeAction(prefs.rightSwipeAction, translationY: val.translation.height)
                            case .none:
                                break
                            }
                        }
                        .onEnded { val in
                            defer {
                                dragActive = false
                                dragLockedIntent = .none
                            }
                            guard !screenLocked else { return }
                            if dragLockedIntent == .seek {
                                let deltaMs = Int64(Double(val.translation.width) * 70.0 * prefs.seekSensitivity)
                                player.seek(toMs: max(0, min(player.durationMs, dragStartMs + deltaMs)))
                            }
                        }
                )
                .onTapGesture(count: 2) {
                    guard !screenLocked else { return }
                    player.togglePlayPause()
                }
                .onLongPressGesture(minimumDuration: 0.4, pressing: { pressing in
                    guard !screenLocked else { return }
                    if pressing {
                        preBoostSpeed = player.playbackSpeed
                        player.setSpeed(prefs.longPressSpeed)
                        flashHud("长按极速 \(String(format: "%.1f", prefs.longPressSpeed))×")
                    } else if player.playbackSpeed == prefs.longPressSpeed {
                        player.setSpeed(preBoostSpeed)
                        flashHud("恢复 \(String(format: "%.2f", preBoostSpeed))×")
                    }
                }, perform: {})
            }

            if !screenLocked {
                bottomControlDeck
            }
        }
        // iPadOS / Hardware Keyboard Shortcuts (gated on active player tab & unlocked screen)
        .background(
            ZStack {
                Group {
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.togglePlayPause() }.keyboardShortcut(.space, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.togglePlayPause() }.keyboardShortcut("k", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.seek(toMs: player.currentMs - Int64(prefs.doubleTapSeekSec * 1000)) }.keyboardShortcut(.leftArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.seek(toMs: player.currentMs + Int64(prefs.doubleTapSeekSec * 1000)) }.keyboardShortcut(.rightArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.seek(toMs: player.currentMs - 30_000) }.keyboardShortcut("j", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.seek(toMs: player.currentMs + 30_000) }.keyboardShortcut("l", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; _ = player.stepFrame(delta: -1) }.keyboardShortcut(",", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; _ = player.stepFrame(delta: 1) }.keyboardShortcut(".", modifiers: [])
                }
                Group {
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setSpeed(1.0) }.keyboardShortcut("z", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setSpeed(player.playbackSpeed - 0.1) }.keyboardShortcut("x", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setSpeed(player.playbackSpeed - 0.1) }.keyboardShortcut("[", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setSpeed(player.playbackSpeed + 0.1) }.keyboardShortcut("c", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setSpeed(player.playbackSpeed + 0.1) }.keyboardShortcut("]", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setVolumePercent(player.volumePercent + 5, maxPct: prefs.maxVolumePercent) }.keyboardShortcut(.upArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setVolumePercent(player.volumePercent - 5, maxPct: prefs.maxVolumePercent) }.keyboardShortcut(.downArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; player.setVolumePercent(player.volumePercent > 0 ? 0 : 100, maxPct: prefs.maxVolumePercent) }.keyboardShortcut("m", modifiers: [])
                }
                Group {
                    Button("") {
                        guard !screenLocked, selectedTab == 0 else { return }
                        subtitleMode = subtitleMode == "bilingual" ? "primary" : subtitleMode == "primary" ? "secondary" : subtitleMode == "secondary" ? "off" : "bilingual"
                        flashHud("字幕模式：\(subtitleMode)")
                    }.keyboardShortcut("s", modifiers: [])
                    Button("") {
                        guard !screenLocked, selectedTab == 0 else { return }
                        abStartMs = player.currentMs
                        flashHud("已设 A 点")
                    }.keyboardShortcut("a", modifiers: [])
                    Button("") {
                        guard !screenLocked, selectedTab == 0 else { return }
                        if abEnabled {
                            abEnabled = false; abStartMs = -1; abEndMs = -1
                            flashHud("已关闭 A-B 复读")
                        } else {
                            if abStartMs < 0 { abStartMs = max(0, player.currentMs - 4000) }
                            abEndMs = max(abStartMs + 500, player.currentMs)
                            abEnabled = true
                            flashHud("A-B 精听复读已开启")
                        }
                    }.keyboardShortcut("b", modifiers: [])
                    Button("") {
                        guard !screenLocked, selectedTab == 0 else { return }
                        prefs.repeatMode = prefs.repeatMode.next()
                        savePrefs()
                        flashHud("循环：\(prefs.repeatMode.label)")
                    }.keyboardShortcut("r", modifiers: [])
                    Button("") {
                        guard !screenLocked, selectedTab == 0 else { return }
                        prefs.aspectMode = prefs.aspectMode.next()
                        player.applyAspect(prefs.aspectMode)
                        savePrefs()
                        flashHud("比例：\(prefs.aspectMode.label)")
                    }.keyboardShortcut("v", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; _ = player.togglePiP() }.keyboardShortcut("p", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; playAdjacent(-1) }.keyboardShortcut("[", modifiers: .command)
                    Button("") { guard !screenLocked, selectedTab == 0 else { return }; playAdjacent(1) }.keyboardShortcut("]", modifiers: .command)
                }
            }
            .opacity(0)
            .allowsHitTesting(false)
        )
        .sheet(isPresented: $showQueueSheet) {
            NavigationStack {
                List(posters) { item in
                    Button {
                        openPosterItem(item)
                        showQueueSheet = false
                    } label: {
                        HStack {
                            Text(item.title).lineLimit(1)
                            Spacer()
                            Text(item.extensionName.uppercased()).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
                .navigationTitle("播放队列 (\(posters.count))")
                .toolbar {
                    ToolbarItem(placement: .navigationBarTrailing) {
                        Button("关闭") { showQueueSheet = false }
                    }
                }
            }
        }
    }

    private var audioLyricsOverlay: some View {
        VStack(spacing: 10) {
            Image(systemName: "music.note.list")
                .font(.system(size: 40))
                .foregroundStyle(PinShotTheme.brandText)
            Text(player.activeItem?.title ?? "")
                .font(.headline)
                .foregroundStyle(PinShotTheme.textPrimary)
            Text("Hi-Res 全格式无损精听 · EQ: \(prefs.eqPreset.label)")
                .font(.caption)
                .foregroundStyle(PinShotTheme.textMuted)
            if prefs.showSyncedLyricsInAudio && !subtitles.isEmpty {
                ScrollView {
                    LazyVStack(spacing: 6) {
                        ForEach(subtitles) { cue in
                            let isCur = activeCue?.id == cue.id
                            Button {
                                player.seek(toMs: cue.startMs)
                            } label: {
                                VStack(spacing: 2) {
                                    Text(cue.primaryText)
                                        .font(isCur ? .subheadline.bold() : .caption)
                                        .foregroundStyle(isCur ? PinShotTheme.textPrimary : PinShotTheme.textMuted)
                                    if !cue.secondaryText.isEmpty {
                                        Text(cue.secondaryText).font(.caption2).foregroundStyle(PinShotTheme.brandText)
                                    }
                                }
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 5)
                                .background(isCur ? PinShotTheme.brandSoft : Color.clear)
                                .clipShape(RoundedRectangle(cornerRadius: 8))
                            }
                        }
                    }
                }
                .frame(maxHeight: 180)
            }
        }
        .padding(18)
        .background(PinShotTheme.card.opacity(0.94))
        .overlay(
            RoundedRectangle(cornerRadius: 16)
                .stroke(PinShotTheme.borderSubtle, lineWidth: 1)
        )
        .clipShape(RoundedRectangle(cornerRadius: 16))
        .padding(.horizontal, 16)
    }

    private var bottomControlDeck: some View {
        VStack(spacing: 0) {
            Rectangle()
                .fill(PinShotTheme.borderSubtle)
                .frame(height: 1)
            VStack(spacing: 8) {
                Slider(
                    value: Binding(
                        get: { isScrubbing ? scrubPositionMs : Double(player.currentMs) },
                        set: { scrubPositionMs = $0 }
                    ),
                    in: 0...Double(max(1, player.durationMs)),
                    onEditingChanged: { editing in
                        if editing {
                            isScrubbing = true
                            scrubPositionMs = Double(player.currentMs)
                        } else {
                            isScrubbing = false
                            player.seek(toMs: Int64(scrubPositionMs))
                        }
                    }
                )
                .tint(PinShotTheme.brandPrimary)

                HStack(spacing: 8) {
                    Button { playAdjacent(-1) } label: {
                        Image(systemName: "backward.end.fill")
                            .foregroundStyle(PinShotTheme.textPrimary)
                            .frame(width: 36, height: 36)
                    }
                    .accessibilityLabel("上一曲或上一集")
                    Button { player.togglePlayPause() } label: {
                        Image(systemName: player.isPlaying ? "pause.fill" : "play.fill")
                            .font(.subheadline.weight(.bold))
                            .foregroundStyle(.white)
                            .frame(width: 38, height: 38)
                            .background(PinShotTheme.brandPrimary)
                            .clipShape(Circle())
                    }
                    .accessibilityLabel(player.isPlaying ? "暂停播放" : "开始播放")
                    Button { playAdjacent(1) } label: {
                        Image(systemName: "forward.end.fill")
                            .foregroundStyle(PinShotTheme.textPrimary)
                            .frame(width: 36, height: 36)
                    }
                    .accessibilityLabel("下一曲或下一集")
                    Text("\(SubtitleStudyEngine.formatMsToClock(player.currentMs)) / \(SubtitleStudyEngine.formatMsToClock(player.durationMs))")
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(PinShotTheme.textMuted)
                    Spacer()
                    Button("-1F") {
                        let t = player.stepFrame(delta: -1)
                        flashHud("逐帧 -1F (\(SubtitleStudyEngine.formatMsToClock(t)))")
                    }.buttonStyle(.bordered).controlSize(.mini)
                    Button("+1F") {
                        let t = player.stepFrame(delta: 1)
                        flashHud("逐帧 +1F (\(SubtitleStudyEngine.formatMsToClock(t)))")
                    }.buttonStyle(.bordered).controlSize(.mini)
                    Button(String(format: "%.2f×", player.playbackSpeed)) {
                        let next = player.playbackSpeed >= 2.5 ? 0.5 : player.playbackSpeed + 0.25
                        player.setSpeed(next)
                        flashHud("倍速 \(String(format: "%.2f", player.playbackSpeed))×")
                    }
                    .font(.caption.monospacedDigit())
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Button(prefs.repeatMode.label) {
                            prefs.repeatMode = prefs.repeatMode.next()
                            savePrefs()
                            flashHud("循环：\(prefs.repeatMode.label)")
                        }
                        Button(prefs.aspectMode.label) {
                            prefs.aspectMode = prefs.aspectMode.next()
                            player.applyAspect(prefs.aspectMode)
                            savePrefs()
                            flashHud("比例：\(prefs.aspectMode.label)")
                        }
                        Button("画中画") {
                            flashHud(player.togglePiP() ? "画中画切换" : "VLC 引擎格式暂不支持系统 PiP")
                        }
                        Button(abStartMs >= 0 ? "A已设" : "设A点") {
                            abStartMs = player.currentMs
                            flashHud("已设 A 点")
                        }
                        .tint(abStartMs >= 0 ? PinShotTheme.proText : PinShotTheme.brandPrimary)
                        Button(abEnabled ? "停复读" : "设B复读") {
                            if abEnabled {
                                abEnabled = false; abStartMs = -1; abEndMs = -1
                                flashHud("已关闭 A-B 复读")
                            } else {
                                if abStartMs < 0 { abStartMs = max(0, player.currentMs - 4000) }
                                abEndMs = max(abStartMs + 500, player.currentMs)
                                abEnabled = true
                                flashHud("A-B 精听复读已开启")
                            }
                        }
                        .tint(abEnabled ? PinShotTheme.proText : PinShotTheme.brandPrimary)
                        Button("外挂字幕") { showSubtitleImporter = true }
                        Button("外挂字体") {
                            if storeKit.isFeatureUnlocked(.proVideoEnhance) {
                                showFontImporter = true
                            } else {
                                bannerMessage = "外挂字体渲染为 Pro 专业版功能"
                                selectedTab = 3
                            }
                        }
                        Button("画质:\(enhanceMode.rawValue)") {
                            if storeKit.isFeatureUnlocked(.proVideoEnhance) {
                                enhanceMode = enhanceMode.next()
                                flashHud("画质：\(enhanceMode.rawValue)")
                            } else {
                                bannerMessage = "轻量画质增强为 Pro 专业版功能"
                                selectedTab = 3
                            }
                        }
                        Button(sleepDeadline == nil ? "睡眠定时" : "定时中") {
                            let nextMin = prefs.sleepTimerMinutes == 0 ? 15 : prefs.sleepTimerMinutes == 15 ? 30 : prefs.sleepTimerMinutes == 30 ? 60 : 0
                            prefs.sleepTimerMinutes = nextMin
                            savePrefs()
                            sleepDeadline = nextMin > 0 ? Date().addingTimeInterval(TimeInterval(nextMin * 60)) : nil
                            flashHud(nextMin > 0 ? "睡眠定时：\(nextMin) 分钟后自动暂停" : "已关闭睡眠定时")
                        }
                        Button("EQ:\(prefs.eqPreset.label)") {
                            prefs.eqPreset = prefs.eqPreset.next()
                            savePrefs()
                            flashHud("音效：\(prefs.eqPreset.label)")
                        }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(PinShotTheme.card)
        }
    }

    // MARK: - Tab 2: Poster Wall

    private var filteredPosters: [MediaPosterItem] {
        switch posterFilter {
        case "MOVIE":
            return posters.filter { $0.mediaType == .movie }
        case "TV":
            return posters.filter { $0.mediaType == .tvEpisode }
        case "COURSE":
            return posters.filter { $0.mediaType == .course }
        case "MUSIC":
            return posters.filter { $0.assetKind == .audio }
        default:
            return posters
        }
    }

    private var posterWallTab: some View {
        NavigationStack {
            VStack(spacing: 0) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(
                            [("ALL", "全部"), ("MOVIE", "电影"), ("TV", "剧集"), ("COURSE", "网课精听"), ("MUSIC", "无损音乐")],
                            id: \.0
                        ) { key, label in
                            let selected = posterFilter == key
                            Button {
                                posterFilter = key
                            } label: {
                                Text(label)
                                    .font(.caption.weight(selected ? .semibold : .regular))
                                    .foregroundStyle(selected ? PinShotTheme.brandText : PinShotTheme.textMuted)
                                    .padding(.horizontal, 12)
                                    .padding(.vertical, 6)
                                    .background(selected ? PinShotTheme.brandSoft : PinShotTheme.card)
                                    .overlay(
                                        Capsule()
                                            .stroke(selected ? PinShotTheme.brandRing : PinShotTheme.borderSubtle, lineWidth: 1)
                                    )
                                    .clipShape(Capsule())
                            }
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                }

                List {
                    if filteredPosters.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("海报墙暂无片源").font(.headline)
                            Text("点击打开「文件」App 中的本地电影/网课/无损音乐，或在「云盘/NAS」页接入 WebDAV / SMB / Emby / Jellyfin / 主流网盘刮削片库。")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            HStack(spacing: 10) {
                                Button("打开本地文件") { showMediaImporter = true }
                                    .buttonStyle(.borderedProminent)
                                    .controlSize(.small)
                                Button("配置云盘 / NAS") { selectedTab = 2 }
                                    .buttonStyle(.bordered)
                                    .controlSize(.small)
                            }
                        }
                        .padding(.vertical, 8)
                    } else {
                        ForEach(filteredPosters) { item in
                            Button {
                                openPosterItem(item)
                            } label: {
                                HStack(spacing: 12) {
                                    ZStack {
                                        RoundedRectangle(cornerRadius: 9)
                                            .fill(PinShotTheme.elevated)
                                            .overlay(
                                                RoundedRectangle(cornerRadius: 9)
                                                    .stroke(PinShotTheme.borderSubtle, lineWidth: 1)
                                            )
                                        Image(systemName: item.assetKind == .audio ? "music.note" : "film")
                                            .foregroundStyle(PinShotTheme.brandText)
                                    }
                                    .frame(width: 52, height: 74)
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(item.title)
                                            .font(.subheadline.bold())
                                            .foregroundStyle(PinShotTheme.textPrimary)
                                            .lineLimit(1)
                                        let metaParts = [
                                            item.extensionName.uppercased(),
                                            item.resolution.isEmpty ? "原画" : item.resolution,
                                            item.hdrTag.isEmpty ? nil : item.hdrTag,
                                            item.year.map(String.init)
                                        ].compactMap { $0 }
                                        Text(metaParts.joined(separator: " · "))
                                            .font(.caption)
                                            .foregroundStyle(PinShotTheme.brandText)
                                        if !item.overview.isEmpty {
                                            Text(item.overview).font(.caption2).foregroundStyle(.secondary).lineLimit(2)
                                        }
                                    }
                                }
                                .padding(.vertical, 2)
                            }
                        }
                    }
                }
            }
            .navigationTitle("刮削海报墙 (\(posters.count))")
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("打开文件") { showMediaImporter = true }
                }
            }
        }
    }

    // MARK: - Tab 3: Cloud Drive / NAS Sources

    private var sourcesTab: some View {
        NavigationStack {
            Form {
                Section("新增云盘 / NAS / 媒体服务器") {
                    Picker("协议类型", selection: $srcKind) {
                        ForEach(MediaSourceKind.allCases, id: \.self) { k in
                            Text(k.label).tag(k)
                        }
                    }
                    TextField("片库名称", text: $srcName)
                    TextField("服务器地址 (WebDAV / Emby / Jellyfin / smb://)", text: $srcEndpoint)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                    TextField("起始路径 (默认 /Movies)", text: $srcRootPath)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                    TextField("用户名（Emby/Jellyfin 可留空）", text: $srcUser)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                    SecureField("密码或 API Key", text: $srcSecret)

                    Button("保存媒体源") {
                        if !storeKit.isFeatureUnlocked(.mediaPosterWall) && srcKind != .localFiles {
                            bannerMessage = "云盘 / NAS 刮削海报墙为 Pro 专业版功能"
                            selectedTab = 3
                            return
                        }
                        let endpoint = srcKind == .smb ? MediaSourceScraper.normalizeSmbURL(srcEndpoint) : srcEndpoint.trimmingCharacters(in: .whitespacesAndNewlines)
                        let cfg = MediaSourceConfig(
                            id: "ios_src_\(Int(Date().timeIntervalSince1970))",
                            name: srcName.isEmpty ? "我的片库" : srcName,
                            kind: srcKind,
                            endpoint: endpoint,
                            rootPath: srcRootPath.isEmpty ? "/" : srcRootPath,
                            username: srcUser,
                            secret: srcSecret
                        )
                        sources.append(cfg)
                        saveSources()
                        srcSecret = ""
                        bannerMessage = "已保存媒体源「\(cfg.name)」"
                    }
                }

                Section("已配置媒体源 (\(sources.count))") {
                    ForEach(sources) { src in
                        HStack {
                            VStack(alignment: .leading) {
                                Text(src.name).font(.subheadline.bold())
                                Text("\(src.kind.label) · \(src.endpoint)").font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                            }
                            Spacer()
                            Button("刮削") {
                                Task { await scrapeSource(src) }
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.mini)
                        }
                    }
                    .onDelete { offsets in
                        for idx in offsets where sources.indices.contains(idx) {
                            let id = sources[idx].id
                            KeychainSecretStore.removeSecret(forKey: "src_sec_\(id)")
                            KeychainSecretStore.removeSecret(forKey: "src_tmdb_\(id)")
                            posters.removeAll { $0.sourceId == id }
                        }
                        sources.remove(atOffsets: offsets)
                        saveSources()
                    }
                }
            }
            .navigationTitle("云盘 / NAS 源")
        }
    }

    // MARK: - Tab 4: Playback Settings, iPad Shortcuts, Vocab & App Store StoreKit 2 Pro

    private var settingsAndProTab: some View {
        NavigationStack {
            Form {
                // Apple StoreKit 2 Pro Subscription & Lifetime Section
                Section {
                    HStack {
                        Text("PinShot 会员权益")
                            .font(.subheadline.bold())
                        Spacer()
                        Text(storeKit.activeTierLabel)
                            .font(.caption2.bold())
                            .foregroundStyle(storeKit.isProUnlocked ? PinShotTheme.proText : PinShotTheme.textMuted)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 4)
                            .background(storeKit.isProUnlocked ? PinShotTheme.proBg : PinShotTheme.elevated)
                            .overlay(
                                Capsule()
                                    .stroke(storeKit.isProUnlocked ? PinShotTheme.proBorder : PinShotTheme.borderSubtle, lineWidth: 1)
                            )
                            .clipShape(Capsule())
                    }
                    Text("免费版永久支持全格式音视频播放、基础字幕、手势调速与逐帧步进；Pro 解锁离线 AI 双语精听、云盘/NAS 刮削海报墙、外挂字体与画质增强。")
                        .font(.caption)
                        .foregroundStyle(.secondary)

                    if storeKit.products.isEmpty {
                        Button("立即解锁 PinShot Pro（加载 App Store 方案）") {
                            Task { await storeKit.loadProducts() }
                        }
                    } else {
                        ForEach(storeKit.products, id: \.id) { product in
                            Button {
                                Task { await storeKit.purchase(product) }
                            } label: {
                                HStack {
                                    VStack(alignment: .leading) {
                                        Text(product.displayName).font(.subheadline.bold())
                                        Text(product.description).font(.caption2).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    Text(product.displayPrice)
                                        .font(.subheadline.bold().monospacedDigit())
                                        .foregroundStyle(PinShotTheme.brandText)
                                }
                            }
                            .disabled(storeKit.isBusy)
                        }
                    }

                    Button("恢复购买 (Restore Purchases)") {
                        Task { await storeKit.restorePurchases() }
                    }
                    .disabled(storeKit.isBusy)

                    if !storeKit.statusMessage.isEmpty {
                        Text(storeKit.statusMessage).font(.caption).foregroundStyle(PinShotTheme.brandText)
                    }

                    Text(
                        storeKit.isEligibleForIntroOffer
                            ? "订阅说明：符合条件的新用户按年订阅含 7 天免费试用，费用将通过您的 Apple ID 账户收取；除非在当前订阅期结束前至少 24 小时关闭自动续期，否则订阅将自动续费。您可随时前往「系统设置 → Apple ID → 订阅」管理或取消；永久买断为一次性付费。"
                            : "订阅说明：按年订阅费用将通过您的 Apple ID 账户收取；除非在当前订阅期结束前至少 24 小时关闭自动续期，否则订阅将自动续费。您可随时前往「系统设置 → Apple ID → 订阅」管理或取消；永久买断为一次性付费。"
                    )
                        .font(.caption2)
                        .foregroundStyle(.secondary)

                    HStack(spacing: 16) {
                        Link("隐私政策", destination: URL(string: "https://fwpt.cn/pinshot-privacy.html")!)
                            .font(.caption)
                        Link("用户服务协议 (EULA)", destination: URL(string: "https://fwpt.cn/pinshot-terms.html")!)
                            .font(.caption)
                    }
                }

                // Comprehensive Playback & Gesture Settings
                Section("播放操控与手势偏好") {
                    Picker("双击快进 / 快退步长", selection: $prefs.doubleTapSeekSec) {
                        Text("5 秒").tag(5)
                        Text("10 秒").tag(10)
                        Text("15 秒").tag(15)
                        Text("30 秒").tag(30)
                    }
                    Picker("长按屏幕极速倍速", selection: $prefs.longPressSpeed) {
                        Text("1.5×").tag(1.5)
                        Text("2.0×").tag(2.0)
                        Text("2.5×").tag(2.5)
                        Text("3.0×").tag(3.0)
                    }
                    Picker("左侧上下滑动手势", selection: $prefs.leftSwipeAction) {
                        ForEach(SwipeGestureAction.allCases, id: \.self) { a in Text(a.label).tag(a) }
                    }
                    Picker("右侧上下滑动手势", selection: $prefs.rightSwipeAction) {
                        ForEach(SwipeGestureAction.allCases, id: \.self) { a in Text(a.label).tag(a) }
                    }
                    Picker("音量增益上限", selection: $prefs.maxVolumePercent) {
                        Text("100%").tag(100)
                        Text("150%").tag(150)
                        Text("200%").tag(200)
                    }
                }

                Section("片头片尾、定时与字幕精听") {
                    Picker("自动跳过片头", selection: $prefs.skipIntroSec) {
                        Text("关闭").tag(0)
                        Text("60 秒").tag(60)
                        Text("90 秒").tag(90)
                        Text("120 秒").tag(120)
                    }
                    Picker("自动跳过片尾", selection: $prefs.skipOutroSec) {
                        Text("关闭").tag(0)
                        Text("60 秒").tag(60)
                        Text("90 秒").tag(90)
                        Text("120 秒").tag(120)
                    }
                    Picker("睡眠定时暂停", selection: $prefs.sleepTimerMinutes) {
                        Text("关闭").tag(0)
                        Text("15 分钟").tag(15)
                        Text("30 分钟").tag(30)
                        Text("60 分钟").tag(60)
                    }
                    .onChange(of: prefs.sleepTimerMinutes) { mins in
                        sleepDeadline = mins > 0 ? Date().addingTimeInterval(TimeInterval(mins * 60)) : nil
                    }
                    Stepper("字幕字号：\(prefs.subtitleFontSizePt) pt", value: $prefs.subtitleFontSizePt, in: 12...32)
                    Toggle("自动断点续播", isOn: $prefs.autoResume)
                    Toggle("播完自动连播下一集 / 下一曲", isOn: $prefs.autoPlayNext)
                    Toggle("音频模式显示同步滚动歌词", isOn: $prefs.showSyncedLyricsInAudio)
                    Toggle("点击字幕查词自动暂停", isOn: $prefs.pauseOnWordLookup)
                    Toggle("查词自动美音朗读", isOn: $prefs.autoSpeakOnWordLookup)
                }
                .onChange(of: prefs) { _ in savePrefs() }

                Section("iPad / 外接键盘快捷键大全 (\(PlayerPreferences.iPadShortcutCatalog.count))") {
                    ForEach(PlayerPreferences.iPadShortcutCatalog) { item in
                        HStack {
                            Text(item.label).font(.caption)
                            Spacer()
                            Text(item.keyHint).font(.caption.monospaced()).foregroundStyle(PinShotTheme.brandText)
                        }
                    }
                }

                Section("精听生词本 (\(vocabCards.count))") {
                    if vocabCards.isEmpty {
                        Text("点击双语字幕中的英文单词即可离线查译并收藏到生词本。").font(.caption).foregroundStyle(.secondary)
                    } else {
                        Button("复制 Anki TSV 卡片到剪贴板") {
                            UIPasteboard.general.string = SubtitleStudyEngine.exportVocabToAnkiTsv(vocabCards)
                            bannerMessage = "已复制 \(vocabCards.count) 张 Anki 卡片"
                        }
                        ForEach(vocabCards) { card in
                            VStack(alignment: .leading, spacing: 2) {
                                Text("\(card.word) \(card.phonetic) \(card.pos)").font(.subheadline.bold()).foregroundStyle(PinShotTheme.brandText)
                                Text(card.meaningZh).font(.caption)
                            }
                        }
                        .onDelete { offsets in
                            vocabCards.remove(atOffsets: offsets)
                            saveVocab()
                        }
                    }
                }

                Section("隐私安全、开源许可与法律条款 (fwpt.cn)") {
                    Toggle("退出匿名版本兼容与活跃度统计", isOn: $telemetryOptOut)
                    Link("隐私政策 (Privacy Policy)", destination: URL(string: "https://fwpt.cn/pinshot-privacy.html")!)
                    Link("用户服务协议 (Terms of Use)", destination: URL(string: "https://fwpt.cn/pinshot-terms.html")!)
                    Text("第三方开源组件声明：本应用集成 MobileVLCKit（LGPL-2.1 协议）提供全格式软硬件解码支持。所有 NAS 凭据均通过 iOS 钥匙串（Keychain）本地加密存储。")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                    Button("清除本机全部缓存、片源与学习数据", role: .destructive) {
                        clearAllLocalData()
                    }
                }
            }
            .navigationTitle("播放设置与 Pro")
        }
    }

    // MARK: - Actions & Persistence

    private func activeScreen() -> UIScreen? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.first(where: { $0.activationState == .foregroundActive })?.screen ?? scenes.first?.screen
    }

    private func applyVerticalSwipeAction(_ action: SwipeGestureAction, translationY: CGFloat) {
        switch action {
        case .brightness:
            let nextB = max(0.05, min(1.0, dragStartBrightness - translationY / 420.0))
            activeScreen()?.brightness = nextB
            flashHud("屏幕亮度 \(Int(nextB * 100))%")
        case .volume:
            let nextV = max(0, min(prefs.maxVolumePercent, dragStartVolume - Int(translationY / 3.0)))
            player.setVolumePercent(nextV, maxPct: prefs.maxVolumePercent)
            flashHud(nextV > 100 ? "音量增益 \(nextV)%" : "音量 \(nextV)%")
        case .disabled:
            break
        }
    }

    private func refreshActiveCue(atMs ms: Int64) {
        let next = SubtitleStudyEngine.findActiveCue(in: subtitles, atMs: ms)
        if next?.id != activeCue?.id {
            activeCue = next
            activeCueTokens = next.map { SubtitleStudyEngine.tokenizeSentence($0.primaryText) } ?? []
        }
    }

    private func openLocalMediaURL(_ url: URL) {
        let fname = url.lastPathComponent
        let parsed = MediaFormatCatalog.parseMediaFilename(fname)
        let item = MediaPosterItem(
            id: "local_\(url.absoluteString.hashValue)",
            sourceId: "local",
            sourceKind: .localFiles,
            title: parsed.cleanTitle,
            mediaType: parsed.mediaType,
            assetKind: MediaFormatCatalog.classifyAssetKind(fname) == .audio ? .audio : .video,
            playURL: url.absoluteString,
            fileName: fname,
            extensionName: MediaFormatCatalog.extractExtension(fname).isEmpty ? "mp4" : MediaFormatCatalog.extractExtension(fname),
            resolution: parsed.resolution,
            hdrTag: parsed.hdrTag
        )
        openPosterItem(item, securityScopedURL: url)
    }

    private func openPosterItem(_ item: MediaPosterItem, securityScopedURL: URL? = nil) {
        subtitles = []
        activeCue = nil
        activeCueTokens = []
        outroHandledItemId = ""
        player.playItem(item, securityScopedURL: securityScopedURL, startMs: Int64(prefs.skipIntroSec * 1000), aspect: prefs.aspectMode)
        selectedTab = 0
    }

    private func loadSubtitleURL(_ url: URL) {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }
        let maxSubBytes = 4 * 1024 * 1024
        if let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize, size > maxSubBytes {
            flashHud("字幕文件超过 4 MB 限制")
            return
        }
        guard let data = try? Data(contentsOf: url, options: .mappedIfSafe),
              data.count <= maxSubBytes,
              let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .utf16) else {
            flashHud("字幕文件读取失败或编码不受支持")
            return
        }
        subtitles = SubtitleStudyEngine.parseSubtitleText(text, formatHint: url.pathExtension)
        refreshActiveCue(atMs: player.currentMs)
        flashHud("已挂载 \(subtitles.count) 条双语字幕")
    }

    private func handleTrackEnded() {
        if prefs.repeatMode == .one, let item = player.activeItem {
            openPosterItem(item)
        } else if prefs.autoPlayNext && posters.count > 1 {
            playAdjacent(1)
        } else {
            player.pause()
        }
    }

    private func playAdjacent(_ dir: Int) {
        guard !posters.isEmpty else { return }
        let cur = posters.firstIndex(where: { $0.id == player.activeItem?.id }) ?? 0
        if let next = PlayerPreferences.computeNextQueueIndex(currentIndex: cur, queueCount: posters.count, repeatMode: prefs.repeatMode, direction: dir) {
            openPosterItem(posters[next])
        }
    }

    private func scrapeSource(_ src: MediaSourceConfig) async {
        guard storeKit.isFeatureUnlocked(.mediaPosterWall) else {
            bannerMessage = "请升级 Pro 解锁云盘 / NAS 刮削海报墙"
            selectedTab = 3
            return
        }
        let maxBodyBytes = 8 * 1024 * 1024
        let cleanEndpoint = src.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if src.kind == .emby || src.kind == .jellyfin {
            let token = src.secret.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !token.contains("\r"), !token.contains("\n"),
                  let usersURL = URL(string: "\(cleanEndpoint)/Users"),
                  let scheme = usersURL.scheme?.lowercased(), scheme == "http" || scheme == "https" else {
                bannerMessage = "Emby / Jellyfin 服务器地址或 API Key 无效"
                return
            }
            var userReq = URLRequest(url: usersURL)
            userReq.httpMethod = "GET"
            userReq.setValue(token, forHTTPHeaderField: "X-Emby-Token")
            do {
                let (uData, uResp) = try await pinShotSecureURLSession.data(for: userReq)
                guard let httpU = uResp as? HTTPURLResponse, (200...299).contains(httpU.statusCode) else {
                    bannerMessage = "Emby / Jellyfin 认证失败，请核对 API Key"
                    return
                }
                guard uData.count <= maxBodyBytes,
                      let usersArr = try JSONSerialization.jsonObject(with: uData) as? [[String: Any]],
                      let firstUserId = usersArr.first?["Id"] as? String,
                      MediaSourceScraper.isValidEmbyId(firstUserId),
                      let itemsURL = URL(string: MediaSourceScraper.buildEmbyItemsURL(baseEndpoint: cleanEndpoint, userId: firstUserId)) else {
                    bannerMessage = "未找到 Emby / Jellyfin 用户，请检查服务器配置"
                    return
                }
                var itemsReq = URLRequest(url: itemsURL)
                itemsReq.httpMethod = "GET"
                itemsReq.setValue(token, forHTTPHeaderField: "X-Emby-Token")
                let (iData, iResp) = try await pinShotSecureURLSession.data(for: itemsReq)
                guard let httpI = iResp as? HTTPURLResponse, (200...299).contains(httpI.statusCode), iData.count <= maxBodyBytes else {
                    bannerMessage = "拉取 Emby / Jellyfin 媒体库失败"
                    return
                }
                let items = MediaSourceScraper.parseEmbyItemsJSON(iData, source: src)
                posters = posters.filter { $0.sourceId != src.id } + items
                bannerMessage = "刮削完成，共同步 \(items.count) 部片源"
                selectedTab = 1
            } catch {
                bannerMessage = "连接 Emby / Jellyfin 失败：\(error.localizedDescription)"
            }
            return
        }

        guard let baseURL = URL(string: cleanEndpoint),
              let scheme = baseURL.scheme?.lowercased(),
              scheme == "http" || scheme == "https" else {
            bannerMessage = "WebDAV 服务器地址格式无效，请使用 http:// 或 https://"
            return
        }
        let basePath = baseURL.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let sub = src.rootPath.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let combinedPath: String
        if sub.isEmpty {
            combinedPath = basePath.isEmpty ? "/" : "/\(basePath)"
        } else if !basePath.isEmpty && sub.lowercased().hasPrefix(basePath.lowercased() + "/") {
            combinedPath = "/\(sub)"
        } else {
            combinedPath = basePath.isEmpty ? "/\(sub)" : "/\(basePath)/\(sub)"
        }
        guard let targetURL = MediaSourceScraper.buildWebDavURL(baseEndpoint: cleanEndpoint, path: combinedPath, trailingSlash: true) else {
            bannerMessage = "WebDAV 路径无效或包含非法目录遍历字符"
            return
        }

        var req = URLRequest(url: targetURL)
        req.httpMethod = "PROPFIND"
        req.setValue("1", forHTTPHeaderField: "Depth")
        req.setValue("application/xml; charset=utf-8", forHTTPHeaderField: "Content-Type")
        req.httpBody = Data(#"<?xml version="1.0" encoding="utf-8"?><D:propfind xmlns:D="DAV:"><D:allprop/></D:propfind>"#.utf8)
        let hasCreds = !src.username.isEmpty || !src.secret.isEmpty
        let authHeaderValue: String
        if hasCreds {
            let authRaw = Data("\(src.username):\(src.secret)".utf8).base64EncodedString()
            authHeaderValue = "Basic \(authRaw)"
            req.setValue(authHeaderValue, forHTTPHeaderField: "Authorization")
        } else {
            authHeaderValue = ""
        }
        do {
            let (data, resp) = try await pinShotSecureURLSession.data(for: req)
            guard let httpResp = resp as? HTTPURLResponse,
                  (200...299).contains(httpResp.statusCode) || httpResp.statusCode == 207 else {
                let code = (resp as? HTTPURLResponse)?.statusCode ?? -1
                bannerMessage = "WebDAV 访问失败 (HTTP \(code))"
                return
            }
            guard data.count <= maxBodyBytes else {
                bannerMessage = "WebDAV 目录响应体积超出安全上限"
                return
            }
            let xml = String(data: data, encoding: .utf8) ?? ""
            let entries = MediaSourceScraper.parseWebDavPropfindXML(xml, rootPath: combinedPath)
            let items: [MediaPosterItem] = entries.filter { !$0.isDirectory && MediaFormatCatalog.isPlayableMedia($0.name) }.enumerated().compactMap { idx, e in
                guard let playURL = MediaSourceScraper.buildWebDavURL(baseEndpoint: cleanEndpoint, path: e.path, trailingSlash: false) else {
                    return nil
                }
                let parsed = MediaFormatCatalog.parseMediaFilename(e.name)
                return MediaPosterItem(
                    id: "\(src.id)_\(idx)",
                    sourceId: src.id,
                    sourceKind: src.kind,
                    title: parsed.cleanTitle,
                    mediaType: parsed.mediaType,
                    assetKind: e.assetKind,
                    year: parsed.year,
                    playURL: playURL.absoluteString,
                    fileName: e.name,
                    extensionName: MediaFormatCatalog.extractExtension(e.name),
                    resolution: parsed.resolution,
                    hdrTag: parsed.hdrTag,
                    authHeader: authHeaderValue
                )
            }
            posters = posters.filter { $0.sourceId != src.id } + items
            bannerMessage = "刮削完成，共同步 \(items.count) 部片源"
            selectedTab = 1
        } catch {
            bannerMessage = "连接片源失败：\(error.localizedDescription)"
        }
    }

    private func saveVocabHit(_ hit: WordLookupResult) {
        if !storeKit.isFeatureUnlocked(.aiSubtitleStudy) {
            bannerMessage = "精听生词本为 Pro 专业版功能"
            selectedTab = 3
            return
        }
        let card = VocabCardItem(
            id: "vc_\(Int(Date().timeIntervalSince1970))",
            word: hit.query,
            lemma: hit.lemma,
            phonetic: hit.phonetic,
            pos: hit.pos,
            meaningZh: hit.meaningZh,
            contextSentence: lookupSentence,
            contextTranslation: lookupTranslation,
            mediaTitle: player.activeItem?.title ?? "本地媒体",
            timestampMs: player.currentMs
        )
        vocabCards = [card] + vocabCards.filter { $0.lemma.lowercased() != card.lemma.lowercased() }
        saveVocab()
        lookupHit = nil
        flashHud("已收藏「\(card.word)」")
    }

    private func flashHud(_ text: String) {
        hudText = text
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.8) {
            if hudText == text { hudText = "" }
        }
    }

    private func clearAllLocalData() {
        player.stopAll()
        KeychainSecretStore.clearAll()
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_prefs_v1")
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_sources_v1")
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_vocab_v1")
        prefs = PlayerPreferences()
        sleepDeadline = nil
        sources = []
        posters = []
        vocabCards = []
        subtitles = []
        activeCue = nil
        activeCueTokens = []
        bannerMessage = "已安全清除本机全部缓存、钥匙串凭据与学习数据"
    }

    private func savePrefs() {
        var toStore = prefs
        toStore.sleepTimerMinutes = 0
        if let d = try? JSONEncoder().encode(toStore) {
            UserDefaults.standard.set(d, forKey: "pinshot_ios_prefs_v1")
        }
    }

    private func saveSources() {
        // Persist secrets exclusively in iOS Keychain; never serialize secret/tmdbApiKey into UserDefaults
        let sanitized: [MediaSourceConfig] = sources.map { s in
            KeychainSecretStore.setSecret(s.secret, forKey: "src_sec_\(s.id)")
            KeychainSecretStore.setSecret(s.tmdbApiKey, forKey: "src_tmdb_\(s.id)")
            var copy = s
            copy.secret = ""
            copy.tmdbApiKey = ""
            return copy
        }
        if let d = try? JSONEncoder().encode(sanitized) {
            UserDefaults.standard.set(d, forKey: "pinshot_ios_sources_v1")
        }
    }

    private func saveVocab() {
        if let d = try? JSONEncoder().encode(vocabCards) {
            UserDefaults.standard.set(d, forKey: "pinshot_ios_vocab_v1")
        }
    }

    private static func loadPrefs() -> PlayerPreferences {
        guard let d = UserDefaults.standard.data(forKey: "pinshot_ios_prefs_v1"),
              var v = try? JSONDecoder().decode(PlayerPreferences.self, from: d) else { return PlayerPreferences() }
        v.sleepTimerMinutes = 0
        return v
    }

    private static func loadSources() -> [MediaSourceConfig] {
        guard let d = UserDefaults.standard.data(forKey: "pinshot_ios_sources_v1"),
              let raw = try? JSONDecoder().decode([MediaSourceConfig].self, from: d) else { return [] }
        var needsMigration = false
        let hydrated: [MediaSourceConfig] = raw.map { s in
            if !s.secret.isEmpty || !s.tmdbApiKey.isEmpty {
                needsMigration = true
            }
            let sec = KeychainSecretStore.getSecret(forKey: "src_sec_\(s.id)")
            let tmdb = KeychainSecretStore.getSecret(forKey: "src_tmdb_\(s.id)")
            var copy = s
            copy.secret = sec.isEmpty ? s.secret : sec
            copy.tmdbApiKey = tmdb.isEmpty ? s.tmdbApiKey : tmdb
            return copy
        }
        if needsMigration {
            let scrubbed = hydrated.map { s -> MediaSourceConfig in
                KeychainSecretStore.setSecret(s.secret, forKey: "src_sec_\(s.id)")
                KeychainSecretStore.setSecret(s.tmdbApiKey, forKey: "src_tmdb_\(s.id)")
                var c = s
                c.secret = ""
                c.tmdbApiKey = ""
                return c
            }
            if let encoded = try? JSONEncoder().encode(scrubbed) {
                UserDefaults.standard.set(encoded, forKey: "pinshot_ios_sources_v1")
            }
        }
        return hydrated
    }

    private static func loadVocab() -> [VocabCardItem] {
        guard let d = UserDefaults.standard.data(forKey: "pinshot_ios_vocab_v1"),
              let v = try? JSONDecoder().decode([VocabCardItem].self, from: d) else { return [] }
        return v
    }
}

private struct SubtitleFlowLayout: Layout {
    var spacing: CGFloat = 3
    var lineSpacing: CGFloat = 4

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let maxWidth = proposal.width ?? 320
        var rowWidth: CGFloat = 0
        var rowHeight: CGFloat = 0
        var totalHeight: CGFloat = 0
        var widest: CGFloat = 0

        for view in subviews {
            let sz = view.sizeThatFits(.unspecified)
            if rowWidth > 0 && rowWidth + spacing + sz.width > maxWidth {
                widest = max(widest, rowWidth)
                totalHeight += rowHeight + lineSpacing
                rowWidth = sz.width
                rowHeight = sz.height
            } else {
                rowWidth = rowWidth == 0 ? sz.width : rowWidth + spacing + sz.width
                rowHeight = max(rowHeight, sz.height)
            }
        }
        widest = max(widest, rowWidth)
        totalHeight += rowHeight
        return CGSize(width: min(maxWidth, widest), height: totalHeight)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        var y = bounds.minY
        var rowHeight: CGFloat = 0

        for view in subviews {
            let sz = view.sizeThatFits(.unspecified)
            if x > bounds.minX && x + sz.width > bounds.maxX {
                x = bounds.minX
                y += rowHeight + lineSpacing
                rowHeight = 0
            }
            view.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(sz))
            x += sz.width + spacing
            rowHeight = max(rowHeight, sz.height)
        }
    }
}

private struct WrapWordFlowView: View {
    let tokens: [SubtitleWordToken]
    let fontSize: CGFloat
    let fontName: String
    let onTapWord: (String) -> Void

    var body: some View {
        SubtitleFlowLayout(spacing: 2, lineSpacing: 3) {
            ForEach(tokens) { tok in
                if tok.clickable {
                    Button(tok.text) { onTapWord(tok.normalizedWord) }
                        .buttonStyle(.plain)
                        .font(fontName.isEmpty ? .system(size: fontSize, weight: .bold) : .custom(fontName, size: fontSize))
                        .foregroundStyle(.white)
                } else {
                    Text(tok.text)
                        .font(fontName.isEmpty ? .system(size: fontSize, weight: .bold) : .custom(fontName, size: fontSize))
                        .foregroundStyle(.white)
                }
            }
        }
    }
}
