import PinShotCore
import StoreKit
import SwiftUI
import UniformTypeIdentifiers

struct PinShotRootView: View {
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var player: DualEnginePlayerController

    @State private var selectedTab: Int = 0
    @State private var prefs: PlayerPreferences = Self.loadPrefs()
    @State private var posters: [MediaPosterItem] = []
    @State private var sources: [MediaSourceConfig] = Self.loadSources()
    @State private var vocabCards: [VocabCardItem] = Self.loadVocab()
    @State private var subtitles: [BilingualSubtitleCue] = []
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
        .onAppear {
            player.onTrackEnded = { handleTrackEnded() }
            player.onRemoteNext = { playAdjacent(1) }
            player.onRemotePrev = { playAdjacent(-1) }
        }
        .onChange(of: player.currentMs) { curMs in
            if abEnabled && abStartMs >= 0 && abEndMs > abStartMs && curMs >= abEndMs {
                player.seek(toMs: abStartMs)
            }
            if prefs.skipOutroSec > 0 && player.durationMs > Int64((prefs.skipOutroSec + 15) * 1000) {
                let outroStart = player.durationMs - Int64(prefs.skipOutroSec * 1000)
                if curMs >= outroStart && player.isPlaying {
                    handleTrackEnded()
                }
            }
            if let deadline = sleepDeadline, Date() >= deadline {
                sleepDeadline = nil
                player.pause()
                flashHud("睡眠定时已到，已自动暂停")
            }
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
                HStack {
                    Text(bannerMessage).font(.caption).foregroundStyle(Color.cyan)
                    Spacer()
                    Button("关闭") { bannerMessage = "" }.font(.caption2)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(Color(red: 0.08, green: 0.14, blue: 0.30))
            }

            if !screenLocked {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(player.activeItem?.title ?? "PinShot 全能影音播放台")
                            .font(.subheadline.bold())
                            .lineLimit(1)
                        Text("\(player.activeEngine.rawValue) · \(prefs.repeatMode.label) · \(prefs.eqPreset.label)")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("队列(\(posters.count))") { showQueueSheet = true }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    Button("打开") { showMediaImporter = true }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.mini)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(Color(red: 0.06, green: 0.09, blue: 0.16))
            }

            // Cinema Viewport + Gestures
            GeometryReader { geo in
                ZStack {
                    Color.black

                    VideoSurfaceRepresentable(controller: player)
                        .brightness(enhanceMode == .night ? 0.14 : enhanceMode == .lecture ? 0.04 : 0)
                        .contrast(enhanceMode == .lecture ? 1.14 : enhanceMode == .cinema ? 1.12 : 1.0)
                        .saturation(enhanceMode == .cinema ? 1.24 : 1.0)
                        .opacity(player.activeItem?.assetKind == .audio ? 0.01 : 1.0)

                    if player.activeItem == nil {
                        VStack(spacing: 12) {
                            Image(systemName: "film.circle.fill")
                                .font(.system(size: 48))
                                .foregroundStyle(.blue)
                            Text("全格式视频/音频 · 离线 AI 精听")
                                .font(.headline)
                            Text("内置 VLCKit + AVPlayer 双引擎，通吃 MKV/AVI/RMVB/FLAC/APE/DTS 与 SMB/WebDAV/Emby")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .multilineTextAlignment(.center)
                                .padding(.horizontal, 28)
                            Button("打开本地视频 / 音频") { showMediaImporter = true }
                                .buttonStyle(.borderedProminent)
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
                                    .padding(10)
                                    .background(.black.opacity(0.6))
                                    .clipShape(Circle())
                            }
                            .padding(.leading, 10)
                            Spacer()
                        }
                        Spacer()
                    }

                    if !hudText.isEmpty {
                        VStack {
                            Text(hudText)
                                .font(.caption.bold())
                                .padding(.horizontal, 14)
                                .padding(.vertical, 6)
                                .background(.black.opacity(0.75))
                                .clipShape(Capsule())
                                .padding(.top, 16)
                            Spacer()
                        }
                    }

                    // Clickable Bilingual Subtitle Overlay
                    if let cue = SubtitleStudyEngine.findActiveCue(in: subtitles, atMs: player.currentMs),
                       subtitleMode != "off",
                       !(player.activeItem?.assetKind == .audio && prefs.showSyncedLyricsInAudio) {
                        VStack {
                            Spacer()
                            VStack(spacing: 4) {
                                if subtitleMode != "secondary" {
                                    let tokens = SubtitleStudyEngine.tokenizeSentence(cue.primaryText)
                                    WrapWordFlowView(tokens: tokens, fontSize: CGFloat(prefs.subtitleFontSizePt), fontName: player.registeredFontName) { word in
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
                                        .foregroundStyle(Color.cyan)
                                        .multilineTextAlignment(.center)
                                }
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(Color.black.opacity(prefs.subtitleBgOpacity))
                            .clipShape(RoundedRectangle(cornerRadius: 10))
                            .padding(.horizontal, 12)
                            .padding(.bottom, 12)
                        }
                    }

                    if let hit = lookupHit, !screenLocked {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                Text("\(hit.query) \(hit.phonetic) \(hit.pos)")
                                    .font(.subheadline.bold())
                                    .foregroundStyle(.cyan)
                                Spacer()
                                Button { player.speakEnglishWord(hit.lemma.isEmpty ? hit.query : hit.lemma) } label: {
                                    Image(systemName: "speaker.wave.2.fill")
                                }
                                Button("✕") { lookupHit = nil }
                            }
                            Text(hit.meaningZh).font(.subheadline)
                            Button("+ 加入精听生词本") {
                                saveVocabHit(hit)
                            }
                            .buttonStyle(.borderedProminent)
                            .frame(maxWidth: .infinity)
                        }
                        .padding(14)
                        .background(Color(red: 0.06, green: 0.09, blue: 0.16).opacity(0.96))
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                        .padding(20)
                    }
                }
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 16)
                        .onChanged { val in
                            guard !screenLocked else { return }
                            let ratio = Double(val.startLocation.x / max(1, geo.size.width))
                            let intent = SubtitleStudyEngine.classifyTouchGesture(
                                deltaX: Double(val.translation.width),
                                deltaY: Double(val.translation.height),
                                startXRatio: ratio
                            )
                            switch intent {
                            case .seek:
                                let deltaMs = Int64(Double(val.translation.width) * 70.0 * prefs.seekSensitivity)
                                let target = max(0, min(player.durationMs, player.currentMs + deltaMs))
                                flashHud("手势定位 \(SubtitleStudyEngine.formatMsToClock(target))")
                            case .brightness:
                                if prefs.leftSwipeAction == .brightness {
                                    let b = max(0.05, min(1.0, UIScreen.main.brightness - val.translation.height / 1800))
                                    UIScreen.main.brightness = b
                                    flashHud("屏幕亮度 \(Int(b * 100))%")
                                }
                            case .volume:
                                if prefs.rightSwipeAction == .volume {
                                    let v = max(0, min(prefs.maxVolumePercent, player.volumePercent - Int(val.translation.height / 24)))
                                    player.setVolumePercent(v, maxPct: prefs.maxVolumePercent)
                                    flashHud("音量 \(v)%")
                                }
                            case .none:
                                break
                            }
                        }
                        .onEnded { val in
                            guard !screenLocked else { return }
                            let ratio = Double(val.startLocation.x / max(1, geo.size.width))
                            if SubtitleStudyEngine.classifyTouchGesture(
                                deltaX: Double(val.translation.width),
                                deltaY: Double(val.translation.height),
                                startXRatio: ratio
                            ) == .seek {
                                let deltaMs = Int64(Double(val.translation.width) * 70.0 * prefs.seekSensitivity)
                                player.seek(toMs: max(0, min(player.durationMs, player.currentMs + deltaMs)))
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
                        player.setSpeed(prefs.longPressSpeed)
                        flashHud("长按极速 \(String(format: "%.1f", prefs.longPressSpeed))×")
                    } else if player.playbackSpeed == prefs.longPressSpeed {
                        player.setSpeed(1.0)
                        flashHud("恢复 1.0×")
                    }
                }, perform: {})
            }

            if !screenLocked {
                bottomControlDeck
            }
        }
        // iPadOS / Hardware Keyboard Shortcuts (grouped <= 10 per ViewBuilder block for iOS 16 compatibility)
        .background(
            ZStack {
                Group {
                    Button("") { player.togglePlayPause() }.keyboardShortcut(.space, modifiers: [])
                    Button("") { player.togglePlayPause() }.keyboardShortcut("k", modifiers: [])
                    Button("") { player.seek(toMs: player.currentMs - Int64(prefs.doubleTapSeekSec * 1000)) }.keyboardShortcut(.leftArrow, modifiers: [])
                    Button("") { player.seek(toMs: player.currentMs + Int64(prefs.doubleTapSeekSec * 1000)) }.keyboardShortcut(.rightArrow, modifiers: [])
                    Button("") { player.seek(toMs: player.currentMs - 30_000) }.keyboardShortcut("j", modifiers: [])
                    Button("") { player.seek(toMs: player.currentMs + 30_000) }.keyboardShortcut("l", modifiers: [])
                    Button("") { _ = player.stepFrame(delta: -1) }.keyboardShortcut(",", modifiers: [])
                    Button("") { _ = player.stepFrame(delta: 1) }.keyboardShortcut(".", modifiers: [])
                }
                Group {
                    Button("") { player.setSpeed(1.0) }.keyboardShortcut("z", modifiers: [])
                    Button("") { player.setSpeed(player.playbackSpeed - 0.1) }.keyboardShortcut("x", modifiers: [])
                    Button("") { player.setSpeed(player.playbackSpeed - 0.1) }.keyboardShortcut("[", modifiers: [])
                    Button("") { player.setSpeed(player.playbackSpeed + 0.1) }.keyboardShortcut("c", modifiers: [])
                    Button("") { player.setSpeed(player.playbackSpeed + 0.1) }.keyboardShortcut("]", modifiers: [])
                    Button("") { player.setVolumePercent(player.volumePercent + 5, maxPct: prefs.maxVolumePercent) }.keyboardShortcut(.upArrow, modifiers: [])
                    Button("") { player.setVolumePercent(player.volumePercent - 5, maxPct: prefs.maxVolumePercent) }.keyboardShortcut(.downArrow, modifiers: [])
                    Button("") { player.setVolumePercent(player.volumePercent > 0 ? 0 : 100, maxPct: prefs.maxVolumePercent) }.keyboardShortcut("m", modifiers: [])
                }
                Group {
                    Button("") {
                        subtitleMode = subtitleMode == "bilingual" ? "primary" : subtitleMode == "primary" ? "secondary" : subtitleMode == "secondary" ? "off" : "bilingual"
                        flashHud("字幕模式：\(subtitleMode)")
                    }.keyboardShortcut("s", modifiers: [])
                    Button("") {
                        abStartMs = player.currentMs
                        flashHud("已设 A 点")
                    }.keyboardShortcut("a", modifiers: [])
                    Button("") {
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
                        prefs.repeatMode = prefs.repeatMode.next()
                        savePrefs()
                        flashHud("循环：\(prefs.repeatMode.label)")
                    }.keyboardShortcut("r", modifiers: [])
                    Button("") {
                        prefs.aspectMode = prefs.aspectMode.next()
                        player.applyAspect(prefs.aspectMode)
                        savePrefs()
                        flashHud("比例：\(prefs.aspectMode.label)")
                    }.keyboardShortcut("v", modifiers: [])
                    Button("") { _ = player.togglePiP() }.keyboardShortcut("p", modifiers: [])
                    Button("") { playAdjacent(-1) }.keyboardShortcut("[", modifiers: .command)
                    Button("") { playAdjacent(1) }.keyboardShortcut("]", modifiers: .command)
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
                .foregroundStyle(.cyan)
            Text(player.activeItem?.title ?? "")
                .font(.headline)
            Text("Hi-Res 全格式无损精听 · EQ: \(prefs.eqPreset.label)")
                .font(.caption)
                .foregroundStyle(.secondary)
            if prefs.showSyncedLyricsInAudio && !subtitles.isEmpty {
                ScrollView {
                    LazyVStack(spacing: 6) {
                        let active = SubtitleStudyEngine.findActiveCue(in: subtitles, atMs: player.currentMs)
                        ForEach(subtitles) { cue in
                            Button {
                                player.seek(toMs: cue.startMs)
                            } label: {
                                VStack(spacing: 2) {
                                    Text(cue.primaryText)
                                        .font(active?.id == cue.id ? .subheadline.bold() : .caption)
                                        .foregroundStyle(active?.id == cue.id ? .white : .secondary)
                                    if !cue.secondaryText.isEmpty {
                                        Text(cue.secondaryText).font(.caption2).foregroundStyle(.cyan)
                                    }
                                }
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 4)
                            }
                        }
                    }
                }
                .frame(maxHeight: 180)
            }
        }
        .padding(18)
        .background(Color(red: 0.06, green: 0.09, blue: 0.16).opacity(0.9))
        .clipShape(RoundedRectangle(cornerRadius: 16))
        .padding(.horizontal, 16)
    }

    private var bottomControlDeck: some View {
        VStack(spacing: 6) {
            Slider(
                value: Binding(
                    get: { Double(player.currentMs) },
                    set: { player.seek(toMs: Int64($0)) }
                ),
                in: 0...Double(max(1, player.durationMs))
            )
            .tint(.blue)

            HStack(spacing: 10) {
                Button { playAdjacent(-1) } label: { Image(systemName: "backward.end.fill") }
                Button { player.togglePlayPause() } label: {
                    Image(systemName: player.isPlaying ? "pause.fill" : "play.fill")
                        .font(.title3)
                }
                Button { playAdjacent(1) } label: { Image(systemName: "forward.end.fill") }
                Text("\(SubtitleStudyEngine.formatMsToClock(player.currentMs)) / \(SubtitleStudyEngine.formatMsToClock(player.durationMs))")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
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
                }.buttonStyle(.bordered).controlSize(.mini)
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
        .background(Color(red: 0.06, green: 0.09, blue: 0.16))
    }

    // MARK: - Tab 2: Poster Wall

    private var posterWallTab: some View {
        NavigationStack {
            List {
                if posters.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("海报墙暂无片源").font(.headline)
                        Text("点击右上角打开「文件」App 中的本地电影/网课/无损音乐，或在「云盘/NAS」页接入 WebDAV / SMB / Emby / Jellyfin / 主流网盘刮削片库。")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 8)
                } else {
                    ForEach(posters) { item in
                        Button {
                            openPosterItem(item)
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: item.assetKind == .audio ? "music.note" : "film")
                                    .frame(width: 44, height: 56)
                                    .background(Color.blue.opacity(0.2))
                                    .clipShape(RoundedRectangle(cornerRadius: 8))
                                VStack(alignment: .leading, spacing: 4) {
                                    Text(item.title).font(.subheadline.bold()).lineLimit(1)
                                    Text("\(item.extensionName.uppercased()) · \(item.resolution.isEmpty ? "原画" : item.resolution)")
                                        .font(.caption)
                                        .foregroundStyle(.cyan)
                                    if !item.overview.isEmpty {
                                        Text(item.overview).font(.caption2).foregroundStyle(.secondary).lineLimit(2)
                                    }
                                }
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
                Section("PinShot Pro 会员（\(storeKit.activeTierLabel)）") {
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
                                    Text(product.displayPrice).font(.subheadline.bold()).foregroundStyle(.blue)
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
                        Text(storeKit.statusMessage).font(.caption).foregroundStyle(.cyan)
                    }

                    Text("订阅说明：按年订阅含 7 天免费试用，费用将通过您的 Apple ID 账户收取；除非在当前订阅期结束前至少 24 小时关闭自动续期，否则订阅将自动续费。您可随时前往「系统设置 → Apple ID → 订阅」管理或取消。")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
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
                            Text(item.keyHint).font(.caption.monospaced()).foregroundStyle(.cyan)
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
                                Text("\(card.word) \(card.phonetic) \(card.pos)").font(.subheadline.bold()).foregroundStyle(.cyan)
                                Text(card.meaningZh).font(.caption)
                            }
                        }
                        .onDelete { offsets in
                            vocabCards.remove(atOffsets: offsets)
                            saveVocab()
                        }
                    }
                }

                Section("隐私安全与法律条款 (fwpt.cn)") {
                    Link("隐私政策 (Privacy Policy)", destination: URL(string: "https://fwpt.cn/pinshot-privacy.html")!)
                    Link("用户服务协议 (Terms of Use)", destination: URL(string: "https://fwpt.cn/pinshot-terms.html")!)
                    Button("清除本机全部缓存、片源与学习数据", role: .destructive) {
                        clearAllLocalData()
                    }
                }
            }
            .navigationTitle("播放设置与 Pro")
        }
    }

    // MARK: - Actions & Persistence

    private func openLocalMediaURL(_ url: URL) {
        _ = url.startAccessingSecurityScopedResource()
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
        openPosterItem(item)
    }

    private func openPosterItem(_ item: MediaPosterItem) {
        subtitles = []
        player.playItem(item, startMs: Int64(prefs.skipIntroSec * 1000), aspect: prefs.aspectMode)
        selectedTab = 0
    }

    private func loadSubtitleURL(_ url: URL) {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }
        if let text = try? String(contentsOf: url, encoding: .utf8) {
            subtitles = SubtitleStudyEngine.parseSubtitleText(text, formatHint: url.pathExtension)
            flashHud("已挂载 \(subtitles.count) 条双语字幕")
        }
    }

    private func handleTrackEnded() {
        if prefs.repeatMode == .one, let item = player.activeItem {
            openPosterItem(item)
        } else if prefs.autoPlayNext && posters.count > 1 {
            playAdjacent(1)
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
        let base = src.endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let sub = src.rootPath.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        guard let url = URL(string: sub.isEmpty ? "\(base)/" : "\(base)/\(sub)/") else { return }
        var req = URLRequest(url: url)
        req.httpMethod = (src.kind == .emby || src.kind == .jellyfin) ? "GET" : "PROPFIND"
        req.setValue("1", forHTTPHeaderField: "Depth")
        let authRaw = Data("\(src.username):\(src.secret)".utf8).base64EncodedString()
        if !src.username.isEmpty || !src.secret.isEmpty {
            req.setValue("Basic \(authRaw)", forHTTPHeaderField: "Authorization")
        }
        do {
            let (data, _) = try await URLSession.shared.data(for: req)
            let xml = String(data: data, encoding: .utf8) ?? ""
            let entries = MediaSourceScraper.parseWebDavPropfindXML(xml, rootPath: src.rootPath)
            let items: [MediaPosterItem] = entries.filter { !$0.isDirectory && MediaFormatCatalog.isPlayableMedia($0.name) }.enumerated().map { idx, e in
                let parsed = MediaFormatCatalog.parseMediaFilename(e.name)
                return MediaPosterItem(
                    id: "\(src.id)_\(idx)",
                    sourceId: src.id,
                    sourceKind: src.kind,
                    title: parsed.cleanTitle,
                    mediaType: parsed.mediaType,
                    assetKind: e.assetKind,
                    year: parsed.year,
                    playURL: "\(base)\(e.path)",
                    fileName: e.name,
                    extensionName: MediaFormatCatalog.extractExtension(e.name),
                    resolution: parsed.resolution,
                    hdrTag: parsed.hdrTag,
                    authHeader: "Basic \(authRaw)"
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
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_prefs_v1")
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_sources_v1")
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_vocab_v1")
        prefs = PlayerPreferences()
        sources = []
        posters = []
        vocabCards = []
        subtitles = []
        bannerMessage = "已清除本机全部数据"
    }

    private func savePrefs() {
        if let d = try? JSONEncoder().encode(prefs) {
            UserDefaults.standard.set(d, forKey: "pinshot_ios_prefs_v1")
        }
    }

    private func saveSources() {
        if let d = try? JSONEncoder().encode(sources) {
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
              let v = try? JSONDecoder().decode(PlayerPreferences.self, from: d) else { return PlayerPreferences() }
        return v
    }

    private static func loadSources() -> [MediaSourceConfig] {
        guard let d = UserDefaults.standard.data(forKey: "pinshot_ios_sources_v1"),
              let v = try? JSONDecoder().decode([MediaSourceConfig].self, from: d) else { return [] }
        return v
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
