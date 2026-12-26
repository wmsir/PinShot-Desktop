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
    @Environment(\.scenePhase) private var scenePhase
    @EnvironmentObject private var storeKit: StoreKitManager
    @EnvironmentObject private var player: DualEnginePlayerController
    @EnvironmentObject private var studio: StudioStore
    @AppStorage(FwptTelemetryService.optOutKey) private var telemetryOptOut: Bool = false

    @State private var selectedTab: Int = 0
    @State private var standalonePhotoViewerMode: Bool = false
    @State private var showDocScannerHub: Bool = false
    @State private var docScannerInitialTab: Int = 0
    @State private var pendingSharedURLs: [URL] = []
    @State private var showSharedRouteSheet: Bool = false
    @State private var showMediaKaraokeV17Sheet: Bool = false
    @State private var showVaultCollectionV18Sheet: Bool = false
    @State private var vocalModeV17: VocalIsolationModeV17 = .original
    @State private var lyricsOffsetMsV17: Int64 = 0
    @State private var hdrModeV17: HdrTransferModeV17 = .hdr10Pq
    @State private var toneCurveV17: ToneMapCurvePresetV17 = .acesFilmic
    @State private var pinsHistorySubTab: Int = 0
    @State private var mediaSubTab: Int = 0
    @State private var posterFilter: String = "ALL"
    @State private var prefs: PlayerPreferences = Self.loadPrefs()
    @State private var posters: [MediaPosterItem] = []
    @State private var sources: [MediaSourceConfig] = Self.loadSources()
    @State private var vocabCards: [VocabCardItem] = Self.loadVocab()
    @State private var subtitles: [BilingualSubtitleCue] = []
    @State private var bannerMessage: String = ""
    @State private var bannerDismissTask: Task<Void, Never>?

    @State private var showMediaImporter = false
    @State private var showMediaFolderImporter = false
    @State private var showAppendFolderImporter = false
    @State private var showSubtitleImporter = false
    @State private var showFontImporter = false
    @State private var showClearAllAlert = false

    @State private var folderQueueItems: [MediaFolderQueueItem] = []
    @State private var activeFolderTitle: String = ""
    @State private var includeSubfoldersInScan: Bool = true
    @State private var queueFilter: MediaQueueFilter = .all
    @State private var queueSearchQuery: String = ""
    @State private var shuffleOrder: [Int] = []
    @State private var shuffleCursor: Int = 0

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

    // Touch-gesture baseline & delayed long-press boost states
    @State private var dragLockedIntent: TouchGestureIntent = .none
    @State private var dragStartMs: Int64 = 0
    @State private var dragStartBrightness: CGFloat = 0.75
    @State private var dragStartVolume: Int = 100
    @State private var dragActive: Bool = false
    @State private var preBoostSpeed: Double = 1.0
    @State private var longPressTask: Task<Void, Never>?
    @State private var isLongPressBoosting: Bool = false
    @State private var outroHandledItemId: String = ""

    // Source form state
    @State private var srcKind: MediaSourceKind = .webDav
    @State private var srcName: String = "家庭 NAS 片库"
    @State private var srcEndpoint: String = ""
    @State private var srcRootPath: String = "/Movies"
    @State private var srcUser: String = ""
    @State private var srcSecret: String = ""

    var body: some View {
        ZStack {
            VStack(spacing: 0) {
                if !bannerMessage.isEmpty {
                    HStack(spacing: 8) {
                        Text(bannerMessage)
                            .font(.caption)
                            .foregroundStyle(PinShotTheme.brandText)
                            .lineLimit(2)
                        Spacer()
                        Button {
                            bannerDismissTask?.cancel()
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

                if standalonePhotoViewerMode {
                    PhotoViewerWorkspaceView(
                        selectedTab: $selectedTab,
                        bannerMessage: $bannerMessage,
                        standaloneMode: $standalonePhotoViewerMode
                    )
                } else {
                    TabView(selection: $selectedTab) {
                        StudioLaunchpadView(
                            selectedTab: $selectedTab,
                            bannerMessage: $bannerMessage,
                            onOpenStandaloneViewer: { standalonePhotoViewerMode = true },
                            onOpenDocScanner: { initialTab in
                                docScannerInitialTab = initialTab
                                showDocScannerHub = true
                            }
                        )
                            .tabItem { Label("工作台", systemImage: "camera.viewfinder") }
                            .tag(0)

                        PhotoViewerWorkspaceView(
                            selectedTab: $selectedTab,
                            bannerMessage: $bannerMessage,
                            standaloneMode: $standalonePhotoViewerMode
                        )
                            .tabItem { Label("极速看图", systemImage: "photo.on.rectangle.angled") }
                            .tag(1)

                        pinsAndHistoryHubTab
                            .tabItem { Label("贴图历史", systemImage: "pin.fill") }
                            .tag(2)

                        mediaHubTab
                            .tabItem { Label("全能影音", systemImage: "play.rectangle.fill") }
                            .tag(3)

                        settingsAndProTab
                            .tabItem { Label("设置/Pro", systemImage: "slider.horizontal.3") }
                            .tag(4)
                    }
                    .tint(PinShotTheme.brandPrimary)
                }
            }
            .background(PinShotTheme.canvas)

            if let fp = studio.floatingPin {
                FloatingPinOverlayHUD(pin: fp) {
                    studio.floatingPin = nil
                }
            }
        }
        .onAppear {
            player.onTrackEnded = { handleTrackEnded() }
            player.onRemoteNext = { playAdjacent(1) }
            player.onRemotePrev = { playAdjacent(-1) }
            player.onPlaybackTick = { curMs, durMs in
                handlePlaybackTick(curMs: curMs, durMs: durMs)
            }
            checkAppGroupSharedQueue()
        }
        .onChange(of: bannerMessage) { msg in
            bannerDismissTask?.cancel()
            guard !msg.isEmpty else { return }
            bannerDismissTask = Task { @MainActor in
                try? await Task.sleep(nanoseconds: 3_500_000_000)
                guard !Task.isCancelled else { return }
                if bannerMessage == msg {
                    bannerMessage = ""
                }
            }
        }
        .onChange(of: player.isPlaying) { playing in
            if !playing {
                saveCurrentResumePosition()
            }
        }
        .onChange(of: scenePhase) { phase in
            if phase != .active {
                saveCurrentResumePosition()
            } else {
                checkAppGroupSharedQueue()
            }
        }
        .onOpenURL { url in
            handleIncomingURL(url)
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
        .background(
            ZStack {
                Color.clear
                    .frame(width: 0, height: 0)
                    .fileImporter(
                        isPresented: $showMediaFolderImporter,
                        allowedContentTypes: [.folder],
                        allowsMultipleSelection: false
                    ) { result in
                        if case .success(let urls) = result, let folderURL = urls.first {
                            importLocalMediaFolderURL(folderURL, appendToExisting: false)
                        }
                    }

                Color.clear
                    .frame(width: 0, height: 0)
                    .fileImporter(
                        isPresented: $showAppendFolderImporter,
                        allowedContentTypes: [.folder],
                        allowsMultipleSelection: false
                    ) { result in
                        if case .success(let urls) = result, let folderURL = urls.first {
                            importLocalMediaFolderURL(folderURL, appendToExisting: true)
                        }
                    }
            }
        )
        .alert("确认清除本机全部数据", isPresented: $showClearAllAlert) {
            Button("取消", role: .cancel) {}
            Button("确认清除", role: .destructive) {
                clearAllLocalData()
            }
        } message: {
            Text("此操作将永久删除已保存的历史作品、贴图与剪贴板记录、图床与云盘/NAS 凭据、海报墙索引、续播进度、生词本及偏好设置，且无法撤销。")
        }
        .fullScreenCover(isPresented: $showDocScannerHub) {
            DocScannerHubView(
                initialSubTab: docScannerInitialTab,
                sources: sources,
                bannerMessage: $bannerMessage,
                onClose: { showDocScannerHub = false },
                onOpenCloudConfig: {
                    showDocScannerHub = false
                    selectedTab = 3
                    mediaSubTab = 2
                }
            )
        }
        .sheet(isPresented: $showSharedRouteSheet) {
            IncomingSharedQuickRouteSheet(
                urls: pendingSharedURLs,
                onSelect: { intent in
                    showSharedRouteSheet = false
                    applySharedQuickRoute(intent, urls: pendingSharedURLs)
                },
                onDismiss: { showSharedRouteSheet = false }
            )
        }
        .sheet(isPresented: $showMediaKaraokeV17Sheet) {
            MediaKaraokeAndHdrV17Sheet(
                vocalMode: $vocalModeV17,
                lyricsOffsetMs: $lyricsOffsetMsV17,
                hdrMode: $hdrModeV17,
                toneCurve: $toneCurveV17,
                activeMediaURL: currentLocalMediaFileURL(),
                exportsDir: studio.exportsDir,
                onPlayIsolatedTrack: { isolatedURL, mode in
                    openLocalMediaURL(isolatedURL)
                    flashHud("正在试听\(mode.rawValue)")
                },
                onNotify: { msg in
                    bannerMessage = msg
                    flashHud(msg)
                },
                onSaveMetadata: { title, lyrics in
                    if let playPath = player.activeItem?.playURL,
                       !playPath.isEmpty,
                       let activeURL = (playPath.hasPrefix("/") ? URL(fileURLWithPath: playPath) : URL(string: playPath)),
                       activeURL.isFileURL,
                       let raw = try? Data(contentsOf: activeURL) {
                        var tags = CloudVaultAndKaraokeV17Core.readAudioTags(raw)
                        if !title.isEmpty { tags.title = title }
                        if !lyrics.isEmpty { tags.lyrics = lyrics }
                        let updated = CloudVaultAndKaraokeV17Core.writeAudioTags(raw, tags: tags)
                        try? updated.write(to: activeURL, options: .atomic)
                        flashHud("已写入 \(tags.format) 离线标签与内嵌歌词")
                    } else {
                        let hint = title.isEmpty ? "已应用人声分离/歌词偏移/HDR设置" : "已保存内嵌音频标签「\(title)」与歌词"
                        let _ = lyrics
                        flashHud(hint)
                    }
                },
                onDismiss: { showMediaKaraokeV17Sheet = false }
            )
        }
        .sheet(isPresented: $showVaultCollectionV18Sheet) {
            VaultCollectionShareV18Sheet(
                apiBase: "https://fwpt.cn/pinshot-api",
                accessToken: KeychainSecretStore.getSecret(forKey: "fwpt_oneid_access_token"),
                onNotify: { flashHud($0) },
                onDismiss: { showVaultCollectionV18Sheet = false }
            )
        }
    }

    // MARK: - Tab 2: Unified Pins & History Hub

    private var pinsAndHistoryHubTab: some View {
        VStack(spacing: 0) {
            Picker("贴图与历史", selection: $pinsHistorySubTab) {
                Text("贴图与剪贴板").tag(0)
                Text("历史与中转").tag(1)
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(PinShotTheme.canvas)

            if pinsHistorySubTab == 0 {
                PinsAndClipboardView(selectedTab: $selectedTab, bannerMessage: $bannerMessage)
            } else {
                HistoryAndShelfView(selectedTab: $selectedTab, bannerMessage: $bannerMessage)
            }
        }
        .background(PinShotTheme.canvas)
    }

    // MARK: - Tab 3: Unified Media Hub (Cinema Player + Poster Wall + Cloud/NAS)

    private var mediaHubTab: some View {
        VStack(spacing: 0) {
            if !screenLocked || mediaSubTab != 0 {
                HStack(spacing: 8) {
                    Picker("全能影音", selection: $mediaSubTab) {
                        Text("影院播放").tag(0)
                        Text("海报墙").tag(1)
                        Text("云盘/NAS").tag(2)
                    }
                    .pickerStyle(.segmented)
                    Button("K歌/HDR") { showMediaKaraokeV17Sheet = true }
                        .font(.caption2.bold())
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    Button("云合集") { showVaultCollectionV18Sheet = true }
                        .font(.caption2.bold())
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(PinShotTheme.canvas)
            }

            if mediaSubTab == 0 {
                playerTab
            } else if mediaSubTab == 1 {
                posterWallTab
            } else {
                sourcesTab
            }
        }
        .background(PinShotTheme.canvas)
    }

    // MARK: - Media SubTab 0: Cinema Player with Touch Gestures & iPad Keyboard Shortcuts

    private var playerTab: some View {
        VStack(spacing: 0) {
            if !screenLocked {
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(player.activeItem?.title ?? "PinShot 全能影音播放台")
                            .font(.subheadline.bold())
                            .foregroundStyle(PinShotTheme.textPrimary)
                            .lineLimit(1)
                        Text("\(player.activeEngine.rawValue) · \(prefs.repeatMode.label)")
                            .font(.caption2)
                            .foregroundStyle(PinShotTheme.textMuted)
                            .lineLimit(1)
                    }
                    Spacer()
                    Button("队列(\(activePlaybackQueue.count))") { showQueueSheet = true }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    Button("打开文件夹") { showMediaFolderImporter = true }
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
                            Text("内置双核硬软解播放引擎，通吃 MKV/AVI/RMVB/FLAC/APE/DTS 与 SMB/WebDAV/Emby")
                                .font(.caption)
                                .foregroundStyle(PinShotTheme.textMuted)
                                .multilineTextAlignment(.center)
                                .padding(.horizontal, 28)
                            HStack(spacing: 10) {
                                Button("打开文件夹") { showMediaFolderImporter = true }
                                    .buttonStyle(.borderedProminent)
                                Button("打开本地视频 / 音频") { showMediaImporter = true }
                                    .buttonStyle(.bordered)
                                Button("海报墙") { selectedTab = 3; mediaSubTab = 1 }
                                    .buttonStyle(.bordered)
                            }
                        }
                    } else if player.activeItem?.assetKind == .audio {
                        AudioLyricsOverlayView(
                            clock: player.clock,
                            title: player.activeItem?.title ?? "",
                            showSyncedLyrics: prefs.showSyncedLyricsInAudio,
                            subtitles: subtitles,
                            onSeek: { player.seek(toMs: $0) }
                        )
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

                    if let err = player.playbackError, !err.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("无法播放当前媒体")
                                .font(.subheadline.bold())
                                .foregroundStyle(Color(red: 248.0 / 255.0, green: 113.0 / 255.0, blue: 113.0 / 255.0))
                            Text(err)
                                .font(.caption)
                                .foregroundStyle(PinShotTheme.textPrimary)
                            HStack(spacing: 10) {
                                Button("重试播放") {
                                    player.retryLastItem()
                                }
                                .buttonStyle(.borderedProminent)
                                .frame(maxWidth: .infinity)
                                Button("关闭") {
                                    player.dismissError()
                                }
                                .buttonStyle(.bordered)
                                .frame(maxWidth: .infinity)
                            }
                        }
                        .padding(16)
                        .background(PinShotTheme.card.opacity(0.96))
                        .overlay(
                            RoundedRectangle(cornerRadius: 14)
                                .stroke(Color(red: 248.0 / 255.0, green: 113.0 / 255.0, blue: 113.0 / 255.0).opacity(0.65), lineWidth: 1)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                        .padding(20)
                    }

                    // Clickable Bilingual Subtitle Overlay (observes PlaybackClock independently)
                    if subtitleMode != "off",
                       !(player.activeItem?.assetKind == .audio && prefs.showSyncedLyricsInAudio) {
                        ActiveSubtitleOverlayView(
                            clock: player.clock,
                            subtitles: subtitles,
                            subtitleMode: subtitleMode,
                            fontSizePt: prefs.subtitleFontSizePt,
                            bgOpacity: prefs.subtitleBgOpacity,
                            fontName: player.registeredFontName,
                            screenLocked: screenLocked,
                            onTapWord: { word, cue in
                                if prefs.pauseOnWordLookup { player.pause() }
                                if prefs.autoSpeakOnWordLookup { player.speakEnglishWord(word) }
                                lookupSentence = cue.primaryText
                                lookupTranslation = cue.secondaryText
                                lookupHit = SubtitleStudyEngine.lookupWordOffline(word)
                            }
                        )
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
                                longPressTask?.cancel()
                                longPressTask = nil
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
                        longPressTask?.cancel()
                        let boostTarget = prefs.longPressSpeed
                        longPressTask = Task { @MainActor in
                            try? await Task.sleep(nanoseconds: 400_000_000)
                            guard !Task.isCancelled, !screenLocked, !dragActive else { return }
                            preBoostSpeed = player.playbackSpeed
                            isLongPressBoosting = true
                            player.setSpeed(boostTarget)
                            flashHud("长按极速 \(String(format: "%.1f", boostTarget))×")
                        }
                    } else {
                        longPressTask?.cancel()
                        longPressTask = nil
                        if isLongPressBoosting {
                            isLongPressBoosting = false
                            player.setSpeed(preBoostSpeed)
                            flashHud("恢复 \(String(format: "%.2f", preBoostSpeed))×")
                        }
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
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.togglePlayPause() }.keyboardShortcut(.space, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.togglePlayPause() }.keyboardShortcut("k", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.seek(toMs: player.currentMs - Int64(prefs.doubleTapSeekSec * 1000)) }.keyboardShortcut(.leftArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.seek(toMs: player.currentMs + Int64(prefs.doubleTapSeekSec * 1000)) }.keyboardShortcut(.rightArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.seek(toMs: player.currentMs - 30_000) }.keyboardShortcut("j", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.seek(toMs: player.currentMs + 30_000) }.keyboardShortcut("l", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; _ = player.stepFrame(delta: -1) }.keyboardShortcut(",", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; _ = player.stepFrame(delta: 1) }.keyboardShortcut(".", modifiers: [])
                }
                Group {
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setSpeed(1.0) }.keyboardShortcut("z", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setSpeed(player.playbackSpeed - 0.1) }.keyboardShortcut("x", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setSpeed(player.playbackSpeed - 0.1) }.keyboardShortcut("[", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setSpeed(player.playbackSpeed + 0.1) }.keyboardShortcut("c", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setSpeed(player.playbackSpeed + 0.1) }.keyboardShortcut("]", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setVolumePercent(player.volumePercent + 5, maxPct: prefs.maxVolumePercent) }.keyboardShortcut(.upArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setVolumePercent(player.volumePercent - 5, maxPct: prefs.maxVolumePercent) }.keyboardShortcut(.downArrow, modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; player.setVolumePercent(player.volumePercent > 0 ? 0 : 100, maxPct: prefs.maxVolumePercent) }.keyboardShortcut("m", modifiers: [])
                }
                Group {
                    Button("") {
                        guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }
                        subtitleMode = subtitleMode == "bilingual" ? "primary" : subtitleMode == "primary" ? "secondary" : subtitleMode == "secondary" ? "off" : "bilingual"
                        flashHud("字幕模式：\(subtitleMode)")
                    }.keyboardShortcut("s", modifiers: [])
                    Button("") {
                        guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }
                        abStartMs = player.currentMs
                        flashHud("已设 A 点")
                    }.keyboardShortcut("a", modifiers: [])
                    Button("") {
                        guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }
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
                        guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }
                        prefs.repeatMode = prefs.repeatMode.next()
                        savePrefs()
                        flashHud("循环：\(prefs.repeatMode.label)")
                    }.keyboardShortcut("r", modifiers: [])
                    Button("") {
                        guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }
                        prefs.aspectMode = prefs.aspectMode.next()
                        player.applyAspect(prefs.aspectMode)
                        savePrefs()
                        flashHud("比例：\(prefs.aspectMode.label)")
                    }.keyboardShortcut("v", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; _ = player.togglePiP() }.keyboardShortcut("p", modifiers: [])
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; playAdjacent(-1) }.keyboardShortcut("[", modifiers: .command)
                    Button("") { guard !screenLocked, selectedTab == 3, mediaSubTab == 0 else { return }; playAdjacent(1) }.keyboardShortcut("]", modifiers: .command)
                }
            }
            .opacity(0)
            .allowsHitTesting(false)
        )
        .sheet(isPresented: $showQueueSheet) {
            NavigationStack {
                VStack(spacing: 8) {
                    VStack(spacing: 8) {
                        HStack(spacing: 6) {
                            ForEach(MediaRepeatMode.allCases, id: \.rawValue) { mode in
                                let isActive = prefs.repeatMode.mediaRepeatMode == mode
                                Button(mode.label) {
                                    setRepeatMode(PlayerRepeatMode(mode))
                                }
                                .font(.caption2.weight(isActive ? .bold : .regular))
                                .buttonStyle(.bordered)
                                .tint(isActive ? PinShotTheme.brandPrimary : .secondary)
                                .controlSize(.mini)
                            }
                            Spacer()
                            if prefs.repeatMode == .shuffle && activePlaybackQueue.count > 1 {
                                Button("重新洗牌") {
                                    reshuffleActiveQueue()
                                }
                                .font(.caption2.bold())
                                .buttonStyle(.bordered)
                                .controlSize(.mini)
                            }
                        }

                        HStack(spacing: 6) {
                            ForEach(MediaQueueFilter.allCases, id: \.rawValue) { flt in
                                let selected = queueFilter == flt
                                Button(flt.label) {
                                    queueFilter = flt
                                }
                                .font(.caption2.weight(selected ? .bold : .regular))
                                .buttonStyle(.bordered)
                                .tint(selected ? PinShotTheme.brandPrimary : .secondary)
                                .controlSize(.mini)
                            }
                            TextField("搜索曲目或文件名…", text: $queueSearchQuery)
                                .textFieldStyle(.roundedBorder)
                                .font(.caption)
                        }

                        HStack(spacing: 8) {
                            Button("打开文件夹") {
                                showQueueSheet = false
                                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                                    showMediaFolderImporter = true
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.mini)

                            Button("追加文件夹") {
                                showQueueSheet = false
                                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                                    showAppendFolderImporter = true
                                }
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)

                            Toggle("含子目录", isOn: $includeSubfoldersInScan)
                                .font(.caption2)
                                .fixedSize()

                            Spacer()

                            if !folderQueueItems.isEmpty {
                                Button("清空队列", role: .destructive) {
                                    clearFolderPlaybackQueue()
                                }
                                .font(.caption2)
                                .buttonStyle(.bordered)
                                .controlSize(.mini)
                            }
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.top, 8)

                    List {
                        ForEach(displayedQueueItems) { item in
                            let isCur = item.id == player.activeItem?.id
                            Button {
                                openQueuePosterItem(item)
                                showQueueSheet = false
                            } label: {
                                HStack(spacing: 8) {
                                    Image(systemName: isCur ? "speaker.wave.2.fill" : (item.assetKind == .audio ? "music.note" : "film"))
                                        .font(.caption)
                                        .foregroundStyle(isCur ? PinShotTheme.brandText : .secondary)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(item.title)
                                            .font(.subheadline.weight(isCur ? .bold : .regular))
                                            .foregroundStyle(isCur ? PinShotTheme.brandText : PinShotTheme.textPrimary)
                                            .lineLimit(1)
                                        if !item.overview.isEmpty {
                                            Text(item.overview)
                                                .font(.caption2)
                                                .foregroundStyle(.secondary)
                                                .lineLimit(1)
                                        }
                                    }
                                    Spacer()
                                    Text(item.extensionName.uppercased())
                                        .font(.caption2.monospaced())
                                        .foregroundStyle(.secondary)
                                }
                            }
                        }
                        .onDelete { offsets in
                            removeDisplayedQueueItems(at: offsets)
                        }
                    }
                }
                .navigationTitle(activeFolderTitle.isEmpty ? "播放队列 (\(displayedQueueItems.count))" : "\(activeFolderTitle) (\(displayedQueueItems.count))")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .navigationBarLeading) {
                        HStack(spacing: 8) {
                            Button { playAdjacent(-1) } label: { Image(systemName: "backward.end.fill") }
                                .disabled(activePlaybackQueue.isEmpty)
                            Button { playAdjacent(1) } label: { Image(systemName: "forward.end.fill") }
                                .disabled(activePlaybackQueue.isEmpty)
                        }
                    }
                    ToolbarItem(placement: .navigationBarTrailing) {
                        Button("关闭") { showQueueSheet = false }
                    }
                }
            }
        }
    }

    private var bottomControlDeck: some View {
        VStack(spacing: 0) {
            Rectangle()
                .fill(PinShotTheme.borderSubtle)
                .frame(height: 1)
            VStack(spacing: 8) {
                PlaybackTimelineBar(
                    clock: player.clock,
                    isPlaying: player.isPlaying,
                    playbackSpeed: player.playbackSpeed,
                    onSeek: { player.seek(toMs: $0) },
                    onPrev: { playAdjacent(-1) },
                    onTogglePlayPause: { player.togglePlayPause() },
                    onNext: { playAdjacent(1) },
                    onStepFrame: { delta in
                        let t = player.stepFrame(delta: delta)
                        flashHud("逐帧 \(delta > 0 ? "+1F" : "-1F") (\(SubtitleStudyEngine.formatMsToClock(t)))")
                    },
                    onCycleSpeed: {
                        let next = player.playbackSpeed >= 2.5 ? 0.5 : player.playbackSpeed + 0.25
                        player.setSpeed(next)
                        flashHud("倍速 \(String(format: "%.2f", player.playbackSpeed))×")
                    }
                )

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Button(prefs.repeatMode.label) {
                            setRepeatMode(prefs.repeatMode.next())
                        }
                        if prefs.repeatMode == .shuffle && activePlaybackQueue.count > 1 {
                            Button("重新洗牌") {
                                reshuffleActiveQueue()
                            }
                        }
                        Button("人声分离") {
                            showMediaKaraokeV17Sheet = true
                        }
                        Button(prefs.aspectMode.label) {
                            prefs.aspectMode = prefs.aspectMode.next()
                            player.applyAspect(prefs.aspectMode)
                            savePrefs()
                            flashHud("比例：\(prefs.aspectMode.label)")
                        }
                        Button("画中画") {
                            flashHud(player.togglePiP() ? "画中画切换" : "当前封装格式暂不支持系统画中画")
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
                                selectedTab = 4
                            }
                        }
                        Button("画质:\(enhanceMode.rawValue)") {
                            if storeKit.isFeatureUnlocked(.proVideoEnhance) {
                                enhanceMode = enhanceMode.next()
                                flashHud("画质：\(enhanceMode.rawValue)")
                            } else {
                                bannerMessage = "轻量画质增强为 Pro 专业版功能"
                                selectedTab = 4
                            }
                        }
                        Button(sleepDeadline == nil ? "睡眠定时" : "定时中") {
                            let nextMin = prefs.sleepTimerMinutes == 0 ? 15 : prefs.sleepTimerMinutes == 15 ? 30 : prefs.sleepTimerMinutes == 30 ? 60 : 0
                            prefs.sleepTimerMinutes = nextMin
                            savePrefs()
                            sleepDeadline = nextMin > 0 ? Date().addingTimeInterval(TimeInterval(nextMin * 60)) : nil
                            flashHud(nextMin > 0 ? "睡眠定时：\(nextMin) 分钟后自动暂停" : "已关闭睡眠定时")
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
                                Button("打开文件夹") { showMediaFolderImporter = true }
                                    .buttonStyle(.borderedProminent)
                                    .controlSize(.small)
                                Button("打开本地文件") { showMediaImporter = true }
                                    .buttonStyle(.bordered)
                                    .controlSize(.small)
                                Button("配置云盘 / NAS") { selectedTab = 3; mediaSubTab = 2 }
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
                    HStack(spacing: 10) {
                        Button("打开文件夹") { showMediaFolderImporter = true }
                        Button("打开文件") { showMediaImporter = true }
                    }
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
                            selectedTab = 4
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
                            Button(src.kind == .smb ? "直连" : "刮削") {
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
                    Text("免费版永久支持 15 项标注（含手动马赛克/模糊）、5 张贴图、取色/扫码/PDF/双图对比、智能剪贴板、提词器及全格式影音播放；Pro 解锁无限贴图分组、录屏与视频转 GIF、滚动长图、端侧离线识字与智能脱敏、美化水印、SOP、个人图床、离线双语精听与云盘海报墙。")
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
                        Link("用户服务协议", destination: URL(string: "https://fwpt.cn/pinshot-terms.html")!)
                            .font(.caption)
                    }
                }

                StudioSettingsSectionsView(bannerMessage: $bannerMessage)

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

                Section("隐私安全与法律条款 (fwpt.cn)") {
                    Toggle("退出匿名版本兼容与活跃度统计", isOn: $telemetryOptOut)
                    Link("隐私政策", destination: URL(string: "https://fwpt.cn/pinshot-privacy.html")!)
                    Link("用户服务协议", destination: URL(string: "https://fwpt.cn/pinshot-terms.html")!)
                    Text("隐私与安全说明：所有媒体索引与播放偏好均保存在本机，云盘与 NAS 登录凭据均通过系统安全钥匙串本地加密存储，不上传第三方服务器。")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                    Button("清除本机全部缓存、片源与学习数据", role: .destructive) {
                        showClearAllAlert = true
                    }
                }
            }
            .navigationTitle("设置与 Pro 会员")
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

    private func handlePlaybackTick(curMs: Int64, durMs: Int64) {
        if abEnabled && abStartMs >= 0 && abEndMs > abStartMs && curMs >= abEndMs {
            player.seek(toMs: abStartMs)
        }
        if prefs.skipOutroSec > 0 && durMs > Int64((prefs.skipOutroSec + 15) * 1000) {
            let outroStart = durMs - Int64(prefs.skipOutroSec * 1000)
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

    private func checkAppGroupSharedQueue() {
        let imported = IosSharedImportBridge.consumePendingImports(into: studio.exportsDir)
        guard !imported.items.isEmpty else { return }
        pendingSharedURLs = imported.items
        switch imported.preferredRoute {
        case "ocr": applySharedQuickRoute(.ocr, urls: imported.items)
        case "convert": applySharedQuickRoute(.convert, urls: imported.items)
        case "viewer": applySharedQuickRoute(.viewer, urls: imported.items)
        case "vault": applySharedQuickRoute(.vault, urls: imported.items)
        case "pin": applySharedQuickRoute(.pin, urls: imported.items)
        default: showSharedRouteSheet = true
        }
    }

    private func applySharedQuickRoute(_ intent: IosQuickRouteIntent, urls: [URL]) {
        guard let first = urls.first else { return }
        switch intent {
        case .ocr:
            docScannerInitialTab = 1
            showDocScannerHub = true
            bannerMessage = "已接收 \(urls.count) 份文件，前往离线识字提取"
        case .convert:
            docScannerInitialTab = 2
            showDocScannerHub = true
            bannerMessage = "已接收 \(urls.count) 份文件，前往 Word·Excel·PDF 转换"
        case .viewer:
            studio.pendingIncomingViewerURL = first
            selectedTab = 1
            standalonePhotoViewerMode = true
            bannerMessage = "已在极速看图 / 归档直读中打开文件"
        case .vault:
            docScannerInitialTab = 3
            showDocScannerHub = true
            bannerMessage = "已准备 4 MB 分片与秒传，前往个人云空间上传"
        case .pin:
            let pin = PinCardItem(
                id: "pin_share_\(UUID().uuidString.prefix(6))",
                title: first.lastPathComponent,
                imagePath: first.path
            )
            studio.floatingPin = pin
            selectedTab = 2
            bannerMessage = "已置顶悬浮参考贴图「\(first.lastPathComponent)」"
        }
    }

    private func handleIncomingURL(_ url: URL) {
        if url.scheme?.lowercased() == "pinshot" {
            if url.host?.lowercased() == "oauth" || url.absoluteString.contains("code=") {
                NotificationCenter.default.post(name: Notification.Name("PinShotOAuthCallbackURL"), object: url)
                bannerMessage = "已接收云盘安全授权回调"
                return
            }
            checkAppGroupSharedQueue()
            if pendingSharedURLs.isEmpty {
                bannerMessage = "已通过系统快捷入口唤起瞬贴 PinShot"
            }
            return
        }
        let ext = url.pathExtension.lowercased()
        let viewerExts: Set<String> = [
            "png", "jpg", "jpeg", "webp", "heic", "heif", "gif", "bmp", "tif", "tiff",
            "ico", "cur", "exr", "hdr", "dng", "raw", "cr2", "cr3", "nef", "arw", "psd", "psb", "svg", "avif", "pdf",
            "zip", "cbz", "7z", "cb7", "rar", "cbr", "epub", "tar", "tgz", "gz", "zst", "tzst", "dwg", "dxf"
        ]
        if viewerExts.contains(ext) {
            let accessed = url.startAccessingSecurityScopedResource()
            defer { if accessed { url.stopAccessingSecurityScopedResource() } }
            let fname = url.lastPathComponent.isEmpty ? "file.\(ext)" : url.lastPathComponent
            let dest = studio.exportsDir.appendingPathComponent("open_\(UUID().uuidString.prefix(6))_\(fname)")
            if (try? FileManager.default.copyItem(at: url, to: dest)) != nil {
                pendingSharedURLs = [dest]
                showSharedRouteSheet = true
                return
            }
        }
        openLocalMediaURL(url)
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
        saveCurrentResumePosition()
        subtitles = []
        outroHandledItemId = ""
        abEnabled = false
        abStartMs = -1
        abEndMs = -1
        let savedResume = prefs.autoResume ? Self.loadResumePosition(for: item.id) : 0
        let startMs = savedResume > 5_000 ? savedResume : Int64(prefs.skipIntroSec * 1000)
        let matchedSource = sources.first(where: { $0.id == item.sourceId })
        player.playItem(
            item,
            securityScopedURL: securityScopedURL,
            startMs: startMs,
            aspect: prefs.aspectMode,
            smbUsername: matchedSource?.username ?? "",
            smbPassword: matchedSource?.secret ?? ""
        )
        if savedResume > 5_000 {
            flashHud("已从 \(SubtitleStudyEngine.formatMsToClock(savedResume)) 断点续播")
        }
        selectedTab = 3
        mediaSubTab = 0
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
        flashHud("已挂载 \(subtitles.count) 条双语字幕")
    }

    private var activePlaybackQueue: [MediaPosterItem] {
        if !folderQueueItems.isEmpty {
            let filtered = MediaFormatCatalog.filterMediaQueue(folderQueueItems, filter: queueFilter, query: "")
            let sourceList = filtered.isEmpty ? folderQueueItems : filtered
            return sourceList.map(Self.posterItem(fromFolderQueueItem:))
        }
        switch queueFilter {
        case .all:
            return posters
        case .audio:
            return posters.filter { $0.assetKind == .audio }
        case .video:
            return posters.filter { $0.assetKind == .video }
        }
    }

    private var displayedQueueItems: [MediaPosterItem] {
        let base = activePlaybackQueue
        let q = queueSearchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return base }
        return base.filter {
            $0.title.lowercased().contains(q)
                || $0.fileName.lowercased().contains(q)
                || $0.overview.lowercased().contains(q)
                || $0.extensionName.lowercased().contains(q)
        }
    }

    private static func posterItem(fromFolderQueueItem item: MediaFolderQueueItem) -> MediaPosterItem {
        let parsed = MediaFormatCatalog.parseMediaFilename(item.fileName)
        return MediaPosterItem(
            id: item.id,
            sourceId: "local_folder",
            sourceKind: .localFiles,
            title: item.title,
            mediaType: parsed.mediaType,
            assetKind: item.assetKind,
            year: parsed.year,
            overview: item.folderName,
            playURL: item.filePath.isEmpty ? item.fileURLString : item.filePath,
            fileName: item.fileName,
            extensionName: item.extensionName.isEmpty ? "mp4" : item.extensionName,
            resolution: parsed.resolution,
            hdrTag: parsed.hdrTag
        )
    }

    private func currentLocalMediaFileURL() -> URL? {
        guard let playPath = player.activeItem?.playURL, !playPath.isEmpty else { return nil }
        if playPath.hasPrefix("/") {
            return URL(fileURLWithPath: playPath)
        }
        if let u = URL(string: playPath), u.isFileURL {
            return u
        }
        return nil
    }

    private func setRepeatMode(_ nextMode: PlayerRepeatMode) {
        prefs.repeatMode = nextMode
        savePrefs()
        if nextMode == .shuffle {
            let queue = activePlaybackQueue
            let curIdx = queue.firstIndex(where: { $0.id == player.activeItem?.id }) ?? 0
            shuffleOrder = MediaFormatCatalog.buildShuffledOrder(count: queue.count, anchorIndex: queue.isEmpty ? nil : curIdx)
            shuffleCursor = 0
        }
        flashHud("播放模式：\(prefs.repeatMode.label)")
    }

    private func reshuffleActiveQueue() {
        let queue = activePlaybackQueue
        guard queue.count > 1 else { return }
        let curIdx = queue.firstIndex(where: { $0.id == player.activeItem?.id })
        shuffleOrder = MediaFormatCatalog.buildShuffledOrder(count: queue.count, anchorIndex: curIdx)
        shuffleCursor = 0
        if prefs.repeatMode != .shuffle {
            prefs.repeatMode = .shuffle
            savePrefs()
        }
        flashHud("已重新洗牌（共 \(queue.count) 首）")
    }

    private func clearFolderPlaybackQueue() {
        folderQueueItems = []
        activeFolderTitle = ""
        shuffleOrder = []
        shuffleCursor = 0
        player.releaseFolderSecurityScope()
        flashHud("已清空本地文件夹播放队列")
    }

    private func removeDisplayedQueueItems(at offsets: IndexSet) {
        let shown = displayedQueueItems
        let idsToRemove = Set(offsets.compactMap { shown.indices.contains($0) ? shown[$0].id : nil })
        guard !idsToRemove.isEmpty else { return }
        if !folderQueueItems.isEmpty {
            folderQueueItems.removeAll { idsToRemove.contains($0.id) }
        } else {
            posters.removeAll { idsToRemove.contains($0.id) }
        }
        shuffleOrder = []
        shuffleCursor = 0
    }

    private func importLocalMediaFolderURL(_ folderURL: URL, appendToExisting: Bool) {
        let includeSub = includeSubfoldersInScan
        let accessed = folderURL.startAccessingSecurityScopedResource()
        let scanned: [MediaFolderQueueItem] = {
            defer { if accessed { folderURL.stopAccessingSecurityScopedResource() } }
            return MediaFormatCatalog.scanMediaFolderRecursive(
                at: folderURL,
                recursive: includeSub,
                maxDepth: 12,
                maxItems: 5000
            )
        }()
        guard !scanned.isEmpty else {
            bannerMessage = "所选文件夹中未发现受支持的音频或视频文件"
            return
        }

        // Retain parent folder security scope across active folder playback
        player.retainFolderSecurityScope(folderURL)

        if appendToExisting && !folderQueueItems.isEmpty {
            let existingPaths = Set(folderQueueItems.map(\.filePath))
            let newItems = scanned.filter { !existingPaths.contains($0.filePath) }
            folderQueueItems.append(contentsOf: newItems)
            activeFolderTitle = "\(activeFolderTitle) + \(folderURL.lastPathComponent)"
        } else {
            folderQueueItems = scanned
            activeFolderTitle = folderURL.lastPathComponent.isEmpty ? "本地文件夹" : folderURL.lastPathComponent
        }

        let queue = activePlaybackQueue
        shuffleOrder = MediaFormatCatalog.buildShuffledOrder(count: queue.count, anchorIndex: 0)
        shuffleCursor = 0

        if !appendToExisting, let first = queue.first {
            openQueuePosterItem(first)
        }
        let msg = "已从文件夹载入 \(scanned.count) 个音视频（当前队列 \(folderQueueItems.count) 项）"
        bannerMessage = msg
        flashHud(msg)
        selectedTab = 3
        mediaSubTab = 0
    }

    private func openQueuePosterItem(_ item: MediaPosterItem) {
        let fileURL: URL? = {
            if item.sourceId == "local_folder" || item.sourceId == "local" {
                if item.playURL.hasPrefix("/") { return URL(fileURLWithPath: item.playURL) }
                return URL(string: item.playURL)
            }
            return nil
        }()
        openPosterItem(item, securityScopedURL: fileURL)
    }

    private func handleTrackEnded() {
        if let finished = player.activeItem {
            Self.saveResumePosition(for: finished.id, positionMs: 0, durationMs: max(1, player.durationMs))
        }
        let queue = activePlaybackQueue
        if prefs.repeatMode == .one, let item = player.activeItem {
            openQueuePosterItem(item)
            return
        }
        guard prefs.autoPlayNext, !queue.isEmpty else {
            player.pause()
            return
        }
        let cur = queue.firstIndex(where: { $0.id == player.activeItem?.id }) ?? 0
        let step = MediaFormatCatalog.stepQueueIndex(
            currentIndex: cur,
            count: queue.count,
            repeatMode: prefs.repeatMode.mediaRepeatMode,
            direction: 1,
            shuffleOrder: shuffleOrder,
            shuffleCursor: shuffleCursor,
            autoEnded: true
        )
        shuffleOrder = step.updatedOrder
        shuffleCursor = step.updatedCursor
        if let nextIdx = step.nextQueueIndex, queue.indices.contains(nextIdx) {
            openQueuePosterItem(queue[nextIdx])
        } else {
            player.pause()
        }
    }

    private func playAdjacent(_ dir: Int) {
        let queue = activePlaybackQueue
        guard !queue.isEmpty else { return }
        let cur = queue.firstIndex(where: { $0.id == player.activeItem?.id }) ?? 0
        let step = MediaFormatCatalog.stepQueueIndex(
            currentIndex: cur,
            count: queue.count,
            repeatMode: prefs.repeatMode.mediaRepeatMode,
            direction: dir,
            shuffleOrder: shuffleOrder,
            shuffleCursor: shuffleCursor,
            autoEnded: false
        )
        shuffleOrder = step.updatedOrder
        shuffleCursor = step.updatedCursor
        if let nextIdx = step.nextQueueIndex, queue.indices.contains(nextIdx) {
            openQueuePosterItem(queue[nextIdx])
        } else {
            flashHud("已到达顺序播放队列末尾")
        }
    }

    private func scrapeSource(_ src: MediaSourceConfig) async {
        guard storeKit.isFeatureUnlocked(.mediaPosterWall) else {
            bannerMessage = "请升级 Pro 解锁云盘 / NAS 刮削海报墙"
            selectedTab = 4
            return
        }
        let maxBodyBytes = 8 * 1024 * 1024
        let cleanEndpoint = src.endpoint.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if src.kind == .localFiles {
            bannerMessage = "本机文件请点击「打开文件」直接选择播放"
            return
        }
        if src.kind == .smb {
            guard let target = MediaSourceScraper.buildSmbTarget(endpoint: src.endpoint, rootPath: src.rootPath) else {
                bannerMessage = "SMB 局域网地址格式无效，请输入如 smb://192.168.1.10/Movies 或具体影片路径 smb://192.168.1.10/Movies/film.mkv"
                return
            }
            if target.isDirectMedia {
                let parsed = MediaFormatCatalog.parseMediaFilename(target.fileName)
                let assetKind: MediaAssetKind = MediaFormatCatalog.classifyAssetKind(target.fileName) == .audio ? .audio : .video
                let ext = MediaFormatCatalog.extractExtension(target.fileName)
                let item = MediaPosterItem(
                    id: "\(src.id)_smb_direct",
                    sourceId: src.id,
                    sourceKind: .smb,
                    title: parsed.cleanTitle.isEmpty ? src.name : parsed.cleanTitle,
                    mediaType: parsed.mediaType,
                    assetKind: assetKind,
                    year: parsed.year,
                    playURL: target.url,
                    fileName: target.fileName,
                    extensionName: ext.isEmpty ? "mkv" : ext,
                    resolution: parsed.resolution,
                    hdrTag: parsed.hdrTag
                )
                posters = posters.filter { $0.sourceId != src.id } + [item]
                bannerMessage = "已添加 SMB 直连片源「\(item.title)」，点击即可流式播放"
                selectedTab = 3
                mediaSubTab = 1
            } else {
                bannerMessage = "SMB 局域网支持直连播放：请在地址或起始路径中填写具体音视频文件（如 /Movies/film.mkv）；如需整目录自动刮削海报墙，请在 NAS 开启 WebDAV、Emby 或 Jellyfin 服务。"
            }
            return
        }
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
                selectedTab = 3
                mediaSubTab = 1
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
            selectedTab = 3
            mediaSubTab = 1
        } catch {
            bannerMessage = "连接片源失败：\(error.localizedDescription)"
        }
    }

    private func saveVocabHit(_ hit: WordLookupResult) {
        if !storeKit.isFeatureUnlocked(.aiSubtitleStudy) {
            bannerMessage = "精听生词本为 Pro 专业版功能"
            selectedTab = 4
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
        studio.clearAll()
        KeychainSecretStore.clearAll()
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_prefs_v1")
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_sources_v1")
        UserDefaults.standard.removeObject(forKey: "pinshot_ios_vocab_v1")
        UserDefaults.standard.removeObject(forKey: Self.resumeMapKey)
        prefs = PlayerPreferences()
        sleepDeadline = nil
        sources = []
        posters = []
        folderQueueItems = []
        activeFolderTitle = ""
        shuffleOrder = []
        shuffleCursor = 0
        player.releaseFolderSecurityScope()
        vocabCards = []
        subtitles = []
        bannerMessage = "已安全清除本机全部缓存、钥匙串凭据与学习数据"
    }

    private static let resumeMapKey = "pinshot_ios_resume_map_v1"

    private func saveCurrentResumePosition() {
        guard prefs.autoResume, let item = player.activeItem else { return }
        Self.saveResumePosition(for: item.id, positionMs: player.currentMs, durationMs: player.durationMs)
    }

    private static func loadResumeMap() -> [String: Int64] {
        guard let d = UserDefaults.standard.data(forKey: resumeMapKey),
              let map = try? JSONDecoder().decode([String: Int64].self, from: d) else { return [:] }
        return map
    }

    private static func loadResumePosition(for itemId: String) -> Int64 {
        guard !itemId.isEmpty else { return 0 }
        return max(0, loadResumeMap()[itemId] ?? 0)
    }

    private static func saveResumePosition(for itemId: String, positionMs: Int64, durationMs: Int64) {
        guard !itemId.isEmpty else { return }
        var map = loadResumeMap()
        if positionMs < 5_000 || (durationMs > 15_000 && positionMs >= durationMs - 3_000) {
            map.removeValue(forKey: itemId)
        } else {
            map[itemId] = positionMs
            if map.count > 200 {
                let keysToDrop = Array(map.keys.sorted().prefix(map.count - 200))
                for k in keysToDrop { map.removeValue(forKey: k) }
            }
        }
        if let d = try? JSONEncoder().encode(map) {
            UserDefaults.standard.set(d, forKey: resumeMapKey)
        }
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

private struct PlaybackTimelineBar: View {
    @ObservedObject var clock: PlaybackClock
    let isPlaying: Bool
    let playbackSpeed: Double
    let onSeek: (Int64) -> Void
    let onPrev: () -> Void
    let onTogglePlayPause: () -> Void
    let onNext: () -> Void
    let onStepFrame: (Int) -> Void
    let onCycleSpeed: () -> Void

    @State private var isScrubbing: Bool = false
    @State private var scrubPositionMs: Double = 0

    var body: some View {
        VStack(spacing: 8) {
            Slider(
                value: Binding(
                    get: { isScrubbing ? scrubPositionMs : Double(clock.currentMs) },
                    set: { scrubPositionMs = $0 }
                ),
                in: 0...Double(max(1, clock.durationMs)),
                onEditingChanged: { editing in
                    if editing {
                        isScrubbing = true
                        scrubPositionMs = Double(clock.currentMs)
                    } else {
                        isScrubbing = false
                        onSeek(Int64(scrubPositionMs))
                    }
                }
            )
            .tint(PinShotTheme.brandPrimary)

            HStack(spacing: 8) {
                Button(action: onPrev) {
                    Image(systemName: "backward.end.fill")
                        .foregroundStyle(PinShotTheme.textPrimary)
                        .frame(width: 36, height: 36)
                }
                .accessibilityLabel("上一曲或上一集")
                Button(action: onTogglePlayPause) {
                    Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                        .font(.subheadline.weight(.bold))
                        .foregroundStyle(.white)
                        .frame(width: 38, height: 38)
                        .background(PinShotTheme.brandPrimary)
                        .clipShape(Circle())
                }
                .accessibilityLabel(isPlaying ? "暂停播放" : "开始播放")
                Button(action: onNext) {
                    Image(systemName: "forward.end.fill")
                        .foregroundStyle(PinShotTheme.textPrimary)
                        .frame(width: 36, height: 36)
                }
                .accessibilityLabel("下一曲或下一集")
                Text("\(SubtitleStudyEngine.formatMsToClock(clock.currentMs)) / \(SubtitleStudyEngine.formatMsToClock(clock.durationMs))")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(PinShotTheme.textMuted)
                Spacer()
                Button("-1F") { onStepFrame(-1) }.buttonStyle(.bordered).controlSize(.mini)
                Button("+1F") { onStepFrame(1) }.buttonStyle(.bordered).controlSize(.mini)
                Button(String(format: "%.2f×", playbackSpeed), action: onCycleSpeed)
                    .font(.caption.monospacedDigit())
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
            }
        }
    }
}

private struct ActiveSubtitleOverlayView: View {
    @ObservedObject var clock: PlaybackClock
    let subtitles: [BilingualSubtitleCue]
    let subtitleMode: String
    let fontSizePt: Int
    let bgOpacity: Double
    let fontName: String
    let screenLocked: Bool
    let onTapWord: (String, BilingualSubtitleCue) -> Void

    @State private var activeCue: BilingualSubtitleCue?
    @State private var activeTokens: [SubtitleWordToken] = []

    var body: some View {
        Group {
            if let cue = activeCue {
                VStack {
                    Spacer()
                    VStack(spacing: 4) {
                        if subtitleMode != "secondary" {
                            WrapWordFlowView(tokens: activeTokens, fontSize: CGFloat(fontSizePt), fontName: fontName) { word in
                                guard !screenLocked else { return }
                                onTapWord(word, cue)
                            }
                        }
                        if (subtitleMode == "bilingual" || subtitleMode == "secondary") && !cue.secondaryText.isEmpty {
                            Text(cue.secondaryText)
                                .font(.system(size: CGFloat(max(12, fontSizePt - 3))))
                                .foregroundStyle(Color(red: 186.0 / 255.0, green: 230.0 / 255.0, blue: 253.0 / 255.0))
                                .multilineTextAlignment(.center)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(PinShotTheme.canvas.opacity(bgOpacity))
                    .clipShape(RoundedRectangle(cornerRadius: 10))
                    .padding(.horizontal, 12)
                    .padding(.bottom, 12)
                }
            }
        }
        .onAppear { syncCue(atMs: clock.currentMs) }
        .onChange(of: clock.currentMs) { ms in syncCue(atMs: ms) }
        .onChange(of: subtitles) { _ in syncCue(atMs: clock.currentMs) }
    }

    private func syncCue(atMs ms: Int64) {
        let next = SubtitleStudyEngine.findActiveCue(in: subtitles, atMs: ms)
        if next?.id != activeCue?.id {
            activeCue = next
            activeTokens = next.map { SubtitleStudyEngine.tokenizeSentence($0.primaryText) } ?? []
        }
    }
}

private struct AudioLyricsOverlayView: View {
    @ObservedObject var clock: PlaybackClock
    let title: String
    let showSyncedLyrics: Bool
    let subtitles: [BilingualSubtitleCue]
    let onSeek: (Int64) -> Void

    @State private var activeCueId: String?

    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: "music.note.list")
                .font(.system(size: 40))
                .foregroundStyle(PinShotTheme.brandText)
            Text(title)
                .font(.headline)
                .foregroundStyle(PinShotTheme.textPrimary)
            Text("Hi-Res 全格式无损精听")
                .font(.caption)
                .foregroundStyle(PinShotTheme.textMuted)
            if showSyncedLyrics && !subtitles.isEmpty {
                ScrollView {
                    LazyVStack(spacing: 6) {
                        ForEach(subtitles) { cue in
                            let isCur = activeCueId == cue.id
                            Button {
                                onSeek(cue.startMs)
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
        .onAppear { activeCueId = SubtitleStudyEngine.findActiveCue(in: subtitles, atMs: clock.currentMs)?.id }
        .onChange(of: clock.currentMs) { ms in
            let nextId = SubtitleStudyEngine.findActiveCue(in: subtitles, atMs: ms)?.id
            if nextId != activeCueId { activeCueId = nextId }
        }
        .onChange(of: subtitles) { _ in
            activeCueId = SubtitleStudyEngine.findActiveCue(in: subtitles, atMs: clock.currentMs)?.id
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
