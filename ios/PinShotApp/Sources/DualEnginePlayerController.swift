import AVFoundation
import AVKit
import CoreText
import Foundation
import MediaPlayer
import PinShotCore
import SwiftUI
import UIKit

#if canImport(MobileVLCKit)
import MobileVLCKit
#endif

enum ActivePlaybackEngine: String {
    case avPlayer = "系统硬件解码"
    case vlcKit = "全格式增强解码"
}

@MainActor
final class PlaybackClock: ObservableObject {
    @Published var currentMs: Int64 = 0
    @Published var durationMs: Int64 = 1
}

enum IosVideoEnhanceMode: String, CaseIterable {
    case original = "原画直出"
    case lecture = "网课超清"
    case cinema = "影院鲜明"
    case night = "暗部夜视"

    func next() -> IosVideoEnhanceMode {
        let all = Self.allCases
        return all[(all.firstIndex(of: self)! + 1) % all.count]
    }
}

@MainActor
final class DualEnginePlayerController: NSObject, ObservableObject {
    @Published var isPlaying: Bool = false
    @Published var playbackSpeed: Double = 1.0
    @Published var volumePercent: Int = 100
    @Published var activeEngine: ActivePlaybackEngine = .avPlayer
    @Published var activeItem: MediaPosterItem?
    @Published var registeredFontName: String = ""
    @Published var playbackError: String? = nil

    // High-frequency timeline clock separated so VideoSurfaceRepresentable does not re-run updateUIView at 4Hz
    let clock = PlaybackClock()
    var currentMs: Int64 { clock.currentMs }
    var durationMs: Int64 { clock.durationMs }

    let avPlayer = AVPlayer()
    let avPlayerLayer = AVPlayerLayer()
    private var pipController: AVPictureInPictureController?
    private let speechSynthesizer = AVSpeechSynthesizer()
    private var avTimeObserver: Any?
    private var avItemStatusObserver: NSKeyValueObservation?
    private var vlcTimer: Timer?
    private var activeSecurityScopedURL: URL?
    private var activeFolderSecurityScopedURL: URL?
    private var lastSecurityScopedURL: URL?
    private var lastAspect: VideoAspectMode = .fit
    private var lastSmbUsername: String = ""
    private var lastSmbPassword: String = ""
    private var audioSessionConfigured = false
    private var remoteTargets: [(MPRemoteCommand, Any)] = []
    private var lastPublishedDurationMs: Int64 = 0
    var onTrackEnded: (() -> Void)?
    var onRemoteNext: (() -> Void)?
    var onRemotePrev: (() -> Void)?
    var onPlaybackTick: ((Int64, Int64) -> Void)?

    #if canImport(MobileVLCKit)
    let vlcPlayer = VLCMediaPlayer()
    #endif

    override init() {
        super.init()
        avPlayerLayer.player = avPlayer
        avPlayerLayer.videoGravity = .resizeAspect
        configureRemoteCommands()
        if AVPictureInPictureController.isPictureInPictureSupported() {
            pipController = AVPictureInPictureController(playerLayer: avPlayerLayer)
        }
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleAvItemEnded(_:)),
            name: .AVPlayerItemDidPlayToEndTime,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleAvItemFailed(_:)),
            name: .AVPlayerItemFailedToPlayToEndTime,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleAudioInterruption(_:)),
            name: AVAudioSession.interruptionNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleAudioRouteChange(_:)),
            name: AVAudioSession.routeChangeNotification,
            object: nil
        )
        installAvTimeObserver()
    }

    deinit {
        avItemStatusObserver?.invalidate()
        vlcTimer?.invalidate()
        if let obs = avTimeObserver {
            avPlayer.removeTimeObserver(obs)
        }
        for (cmd, token) in remoteTargets {
            cmd.removeTarget(token)
        }
        activeSecurityScopedURL?.stopAccessingSecurityScopedResource()
        activeFolderSecurityScopedURL?.stopAccessingSecurityScopedResource()
        NotificationCenter.default.removeObserver(self)
    }

    func retainFolderSecurityScope(_ folderURL: URL?) {
        activeFolderSecurityScopedURL?.stopAccessingSecurityScopedResource()
        activeFolderSecurityScopedURL = nil
        if let folder = folderURL, folder.startAccessingSecurityScopedResource() {
            activeFolderSecurityScopedURL = folder
        }
    }

    func releaseFolderSecurityScope() {
        activeFolderSecurityScopedURL?.stopAccessingSecurityScopedResource()
        activeFolderSecurityScopedURL = nil
    }

    private func ensureAudioSessionActive() {
        let session = AVAudioSession.sharedInstance()
        do {
            if !audioSessionConfigured {
                try session.setCategory(.playback, mode: .moviePlayback, options: [.allowAirPlay, .allowBluetoothA2DP])
                audioSessionConfigured = true
            }
            try session.setActive(true)
        } catch {
            // Best-effort audio session activation
        }
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        func bind(_ cmd: MPRemoteCommand, _ handler: @escaping (MPRemoteCommandEvent) -> MPRemoteCommandHandlerStatus) {
            cmd.isEnabled = true
            let tok = cmd.addTarget(handler: handler)
            remoteTargets.append((cmd, tok))
        }
        bind(center.playCommand) { [weak self] _ in
            Task { @MainActor in self?.play() }
            return .success
        }
        bind(center.pauseCommand) { [weak self] _ in
            Task { @MainActor in self?.pause() }
            return .success
        }
        bind(center.togglePlayPauseCommand) { [weak self] _ in
            Task { @MainActor in self?.togglePlayPause() }
            return .success
        }
        bind(center.nextTrackCommand) { [weak self] _ in
            Task { @MainActor in self?.onRemoteNext?() }
            return .success
        }
        bind(center.previousTrackCommand) { [weak self] _ in
            Task { @MainActor in self?.onRemotePrev?() }
            return .success
        }
        bind(center.changePlaybackPositionCommand) { [weak self] event in
            if let posEvent = event as? MPChangePlaybackPositionCommandEvent {
                Task { @MainActor in self?.seek(toMs: Int64(posEvent.positionTime * 1000.0)) }
                return .success
            }
            return .commandFailed
        }
    }

    @objc private func handleAvItemEnded(_ note: Notification) {
        let finishedId = (note.object as? AnyObject).map(ObjectIdentifier.init)
        Task { @MainActor in
            let currentId = self.avPlayer.currentItem.map(ObjectIdentifier.init)
            guard finishedId == nil || finishedId == currentId else { return }
            if self.isPlaying { self.isPlaying = false }
            self.updateNowPlayingInfo()
            self.onTrackEnded?()
        }
    }

    @objc private func handleAvItemFailed(_ note: Notification) {
        let failedId = (note.object as? AnyObject).map(ObjectIdentifier.init)
        let errMsg = (note.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error)?.localizedDescription
            ?? "媒体播放中断，请检查网络连接或片源地址"
        Task { @MainActor [weak self] in
            guard let self else { return }
            let currentId = self.avPlayer.currentItem.map(ObjectIdentifier.init)
            guard failedId == nil || failedId == currentId else { return }
            self.isPlaying = false
            self.playbackError = "播放失败：\(errMsg)"
            self.updateNowPlayingInfo()
        }
    }

    @objc private func handleAudioInterruption(_ note: Notification) {
        guard let info = note.userInfo,
              let typeRaw = info[AVAudioSessionInterruptionTypeKey] as? UInt,
              let type = AVAudioSession.InterruptionType(rawValue: typeRaw) else { return }
        if type == .began {
            Task { @MainActor in self.pause() }
        } else if type == .ended {
            let optRaw = info[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
            if AVAudioSession.InterruptionOptions(rawValue: optRaw).contains(.shouldResume) {
                Task { @MainActor in self.play() }
            }
        }
    }

    @objc private func handleAudioRouteChange(_ note: Notification) {
        guard let info = note.userInfo,
              let reasonRaw = info[AVAudioSessionRouteChangeReasonKey] as? UInt,
              let reason = AVAudioSession.RouteChangeReason(rawValue: reasonRaw),
              reason == .oldDeviceUnavailable else { return }
        Task { @MainActor in self.pause() }
    }

    private func installAvTimeObserver() {
        let interval = CMTime(seconds: 0.25, preferredTimescale: 600)
        avTimeObserver = avPlayer.addPeriodicTimeObserver(forInterval: interval, queue: .main) { [weak self] time in
            Task { @MainActor in
                guard let self, self.activeEngine == .avPlayer else { return }
                let cur = CMTimeGetSeconds(time)
                if cur.isFinite && cur >= 0 {
                    let ms = Int64(cur * 1000.0)
                    if self.clock.currentMs != ms { self.clock.currentMs = ms }
                }
                let dur = CMTimeGetSeconds(self.avPlayer.currentItem?.duration ?? .zero)
                if dur.isFinite && dur > 0 {
                    let durMs = Int64(dur * 1000.0)
                    if self.clock.durationMs != durMs {
                        self.clock.durationMs = durMs
                        if self.lastPublishedDurationMs != durMs {
                            self.lastPublishedDurationMs = durMs
                            self.updateNowPlayingInfo()
                        }
                    }
                }
                let playing = self.avPlayer.rate > 0
                if self.isPlaying != playing {
                    self.isPlaying = playing
                    if playing && self.playbackError != nil {
                        self.playbackError = nil
                    }
                    self.updateNowPlayingInfo()
                }
                self.onPlaybackTick?(self.clock.currentMs, self.clock.durationMs)
            }
        }
    }

    private func startVlcTimerIfNeeded() {
        guard activeEngine == .vlcKit else { return }
        vlcTimer?.invalidate()
        vlcTimer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.pollVlcState()
            }
        }
    }

    private func stopVlcTimer() {
        vlcTimer?.invalidate()
        vlcTimer = nil
    }

    private func pollVlcState() {
        guard activeEngine == .vlcKit else {
            stopVlcTimer()
            return
        }
        #if canImport(MobileVLCKit)
        if vlcPlayer.state == .error {
            isPlaying = false
            playbackError = "播放失败：无法解码或连接当前媒体流，请检查地址、网络或认证凭据"
            stopVlcTimer()
            updateNowPlayingInfo()
            return
        }
        let cur = Int64(vlcPlayer.time.intValue)
        let dur = Int64(vlcPlayer.media?.length.intValue ?? 0)
        if cur >= 0 && clock.currentMs != cur { clock.currentMs = cur }
        if dur > 0 && clock.durationMs != dur {
            clock.durationMs = dur
            if lastPublishedDurationMs != dur {
                lastPublishedDurationMs = dur
                updateNowPlayingInfo()
            }
        }
        let playing = vlcPlayer.isPlaying
        if isPlaying != playing {
            isPlaying = playing
            if playing && playbackError != nil {
                playbackError = nil
            }
            updateNowPlayingInfo()
            if !playing && cur > 0 && dur > 0 && cur >= dur - 600 {
                stopVlcTimer()
                onTrackEnded?()
            }
        }
        onPlaybackTick?(clock.currentMs, clock.durationMs)
        #endif
    }

    private func updateNowPlayingInfo() {
        guard let item = activeItem else {
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            return
        }
        let info: [String: Any] = [
            MPMediaItemPropertyTitle: item.title,
            MPMediaItemPropertyArtist: "品图 PinShot",
            MPMediaItemPropertyAlbumTitle: item.extensionName.uppercased(),
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(clock.currentMs) / 1000.0,
            MPMediaItemPropertyPlaybackDuration: Double(max(1, clock.durationMs)) / 1000.0,
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? playbackSpeed : 0.0
        ]
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    private static func sanitizeHeaderToken(_ raw: String) -> String {
        raw.replacingOccurrences(of: "\r", with: "")
            .replacingOccurrences(of: "\n", with: "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func dismissError() {
        playbackError = nil
    }

    func retryLastItem() {
        guard let item = activeItem else { return }
        let resumeAt = clock.currentMs
        let scoped = lastSecurityScopedURL
        let aspect = lastAspect
        let user = lastSmbUsername
        let pass = lastSmbPassword
        playItem(
            item,
            securityScopedURL: scoped,
            startMs: resumeAt,
            aspect: aspect,
            smbUsername: user,
            smbPassword: pass
        )
    }

    func playItem(
        _ item: MediaPosterItem,
        securityScopedURL: URL? = nil,
        startMs: Int64 = 0,
        aspect: VideoAspectMode = .fit,
        smbUsername: String = "",
        smbPassword: String = ""
    ) {
        stopAll()
        if let scoped = securityScopedURL, scoped.startAccessingSecurityScopedResource() {
            activeSecurityScopedURL = scoped
        }
        lastSecurityScopedURL = securityScopedURL
        lastAspect = aspect
        lastSmbUsername = smbUsername
        lastSmbPassword = smbPassword
        ensureAudioSessionActive()
        activeItem = item
        playbackError = nil
        clock.currentMs = max(0, startMs)
        clock.durationMs = 1
        lastPublishedDurationMs = 0
        applyAspect(aspect)

        let url: URL? = item.playURL.hasPrefix("/") ? URL(fileURLWithPath: item.playURL) : URL(string: item.playURL)
        guard let mediaURL = url else {
            playbackError = "播放失败：媒体地址格式无效"
            isPlaying = false
            return
        }

        #if canImport(MobileVLCKit)
        let shouldUseVlc = MediaFormatCatalog.prefersVlcEngine(item.fileName) || MediaFormatCatalog.prefersVlcEngine(item.playURL)
        #else
        let shouldUseVlc = false
        #endif

        let cleanAuth = Self.sanitizeHeaderToken(item.authHeader)
        let cleanSmbUser = Self.sanitizeHeaderToken(smbUsername)
        let cleanSmbPass = Self.sanitizeHeaderToken(smbPassword)

        if shouldUseVlc {
            #if canImport(MobileVLCKit)
            activeEngine = .vlcKit
            let media = VLCMedia(url: mediaURL)
            media.addOption(":http-user-agent=PinShot-iOS/1.18.0")
            let scheme = mediaURL.scheme?.lowercased() ?? ""
            if scheme == "smb" || item.sourceKind == .smb {
                if !cleanSmbUser.isEmpty {
                    media.addOption(":smb-user=\(cleanSmbUser)")
                }
                if !cleanSmbPass.isEmpty {
                    media.addOption(":smb-pwd=\(cleanSmbPass)")
                }
            }
            if !cleanAuth.isEmpty {
                if cleanAuth.lowercased().hasPrefix("x-emby-token:") {
                    let token = String(cleanAuth.dropFirst("x-emby-token:".count)).trimmingCharacters(in: .whitespaces)
                    if !token.isEmpty {
                        media.addOption(":http-header=X-Emby-Token: \(token)")
                    }
                } else {
                    media.addOption(":http-header=Authorization: \(cleanAuth)")
                    if cleanAuth.lowercased().hasPrefix("basic ") {
                        let b64 = String(cleanAuth.dropFirst(6)).trimmingCharacters(in: .whitespaces)
                        if let rawData = Data(base64Encoded: b64),
                           let decoded = String(data: rawData, encoding: .utf8),
                           let sep = decoded.firstIndex(of: ":") {
                            let httpUser = Self.sanitizeHeaderToken(String(decoded[..<sep]))
                            let httpPwd = Self.sanitizeHeaderToken(String(decoded[decoded.index(after: sep)...]))
                            if !httpUser.isEmpty {
                                media.addOption(":http-user=\(httpUser)")
                            }
                            if !httpPwd.isEmpty {
                                media.addOption(":http-pwd=\(httpPwd)")
                            }
                        }
                    }
                }
            }
            vlcPlayer.media = media
            vlcPlayer.play()
            if startMs > 0 {
                vlcPlayer.time = VLCTime(int: Int32(min(startMs, Int64(Int32.max))))
            }
            vlcPlayer.rate = Float(playbackSpeed)
            isPlaying = true
            startVlcTimerIfNeeded()
            #endif
        } else {
            activeEngine = .avPlayer
            var headers: [String: String] = [:]
            if !cleanAuth.isEmpty {
                if cleanAuth.lowercased().hasPrefix("x-emby-token:") {
                    let token = String(cleanAuth.dropFirst("x-emby-token:".count)).trimmingCharacters(in: .whitespaces)
                    if !token.isEmpty { headers["X-Emby-Token"] = token }
                } else {
                    headers["Authorization"] = cleanAuth
                }
            }
            let asset = AVURLAsset(url: mediaURL, options: headers.isEmpty ? nil : ["AVURLAssetHTTPHeaderFieldsKey": headers])
            let playerItem = AVPlayerItem(asset: asset)
            avItemStatusObserver = playerItem.observe(\.status, options: [.new]) { [weak self] observedItem, _ in
                guard observedItem.status == .failed else { return }
                let failedId = ObjectIdentifier(observedItem)
                let message = observedItem.error?.localizedDescription ?? "媒体加载失败，请检查文件格式或网络连接"
                Task { @MainActor [weak self] in
                    guard let self,
                          self.avPlayer.currentItem.map(ObjectIdentifier.init) == failedId else { return }
                    self.isPlaying = false
                    self.playbackError = "播放失败：\(message)"
                    self.updateNowPlayingInfo()
                }
            }
            avPlayer.replaceCurrentItem(with: playerItem)
            if startMs > 0 {
                avPlayer.seek(to: CMTime(value: startMs, timescale: 1000), toleranceBefore: .zero, toleranceAfter: .zero)
            }
            avPlayer.playImmediately(atRate: Float(playbackSpeed))
            isPlaying = true
        }
        updateNowPlayingInfo()
    }

    func stopAll() {
        avItemStatusObserver?.invalidate()
        avItemStatusObserver = nil
        stopVlcTimer()
        avPlayer.pause()
        avPlayer.replaceCurrentItem(with: nil)
        #if canImport(MobileVLCKit)
        vlcPlayer.stop()
        #endif
        activeSecurityScopedURL?.stopAccessingSecurityScopedResource()
        activeSecurityScopedURL = nil
        lastSecurityScopedURL = nil
        activeItem = nil
        playbackError = nil
        isPlaying = false
        clock.currentMs = 0
        clock.durationMs = 1
        lastPublishedDurationMs = 0
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
    }

    func play() {
        ensureAudioSessionActive()
        switch activeEngine {
        case .avPlayer:
            avPlayer.playImmediately(atRate: Float(playbackSpeed))
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.play()
            vlcPlayer.rate = Float(playbackSpeed)
            startVlcTimerIfNeeded()
            #endif
        }
        isPlaying = true
        updateNowPlayingInfo()
    }

    func pause() {
        switch activeEngine {
        case .avPlayer:
            avPlayer.pause()
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.pause()
            stopVlcTimer()
            #endif
        }
        isPlaying = false
        updateNowPlayingInfo()
    }

    func togglePlayPause() {
        if isPlaying { pause() } else { play() }
    }

    func seek(toMs targetMs: Int64) {
        let upper = max(0, clock.durationMs)
        let clamped = upper > 1 ? max(0, min(upper, targetMs)) : max(0, targetMs)
        clock.currentMs = clamped
        switch activeEngine {
        case .avPlayer:
            avPlayer.seek(to: CMTime(value: clamped, timescale: 1000), toleranceBefore: .zero, toleranceAfter: .zero)
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.time = VLCTime(int: Int32(min(clamped, Int64(Int32.max))))
            #endif
        }
        updateNowPlayingInfo()
    }

    func stepFrame(delta: Int) -> Int64 {
        pause()
        let next = SubtitleStudyEngine.stepFrameMs(currentMs: clock.currentMs, durationMs: max(1, clock.durationMs), fps: 24.0, deltaFrames: delta)
        seek(toMs: next)
        return next
    }

    func setSpeed(_ speed: Double) {
        let clamped = SubtitleStudyEngine.clampPlaybackSpeed(speed)
        playbackSpeed = clamped
        switch activeEngine {
        case .avPlayer:
            if isPlaying { avPlayer.rate = Float(clamped) }
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.rate = Float(clamped)
            #endif
        }
        updateNowPlayingInfo()
    }

    func setVolumePercent(_ pct: Int, maxPct: Int = 200) {
        let clamped = max(0, min(max(100, maxPct), pct))
        volumePercent = clamped
        switch activeEngine {
        case .avPlayer:
            avPlayer.volume = Float(min(100, clamped)) / 100.0
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.audio?.volume = Int32(clamped)
            #endif
        }
    }

    func applyAspect(_ mode: VideoAspectMode) {
        switch mode {
        case .fit: avPlayerLayer.videoGravity = .resizeAspect
        case .fill: avPlayerLayer.videoGravity = .resizeAspectFill
        case .ratio16x9, .ratio21x9: avPlayerLayer.videoGravity = .resize
        }
    }

    func togglePiP() -> Bool {
        guard activeEngine == .avPlayer, let pip = pipController else { return false }
        if pip.isPictureInPictureActive {
            pip.stopPictureInPicture()
        } else {
            pip.startPictureInPicture()
        }
        return true
    }

    func speakEnglishWord(_ word: String) {
        speechSynthesizer.stopSpeaking(at: .immediate)
        let utt = AVSpeechUtterance(string: word)
        utt.voice = AVSpeechSynthesisVoice(language: "en-US")
        utt.rate = 0.48
        speechSynthesizer.speak(utt)
    }

    func registerExternalFont(from url: URL) -> String? {
        guard let provider = CGDataProvider(url: url as CFURL),
              let cgFont = CGFont(provider) else { return nil }
        CTFontManagerRegisterGraphicsFont(cgFont, nil)
        let name = cgFont.postScriptName as String? ?? ""
        if !name.isEmpty {
            registeredFontName = name
        }
        return name.isEmpty ? nil : name
    }
}

struct VideoSurfaceRepresentable: UIViewRepresentable {
    @ObservedObject var controller: DualEnginePlayerController

    final class HostView: UIView {
        var avLayer: AVPlayerLayer?
        override func layoutSubviews() {
            super.layoutSubviews()
            avLayer?.frame = bounds
        }
    }

    func makeUIView(context: Context) -> HostView {
        let view = HostView()
        view.backgroundColor = .black
        controller.avPlayerLayer.frame = view.bounds
        view.layer.addSublayer(controller.avPlayerLayer)
        view.avLayer = controller.avPlayerLayer
        #if canImport(MobileVLCKit)
        controller.vlcPlayer.drawable = view
        #endif
        return view
    }

    func updateUIView(_ uiView: HostView, context: Context) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let shouldHideAv = (controller.activeEngine != .avPlayer)
        if controller.avPlayerLayer.isHidden != shouldHideAv {
            controller.avPlayerLayer.isHidden = shouldHideAv
        }
        if controller.avPlayerLayer.frame != uiView.bounds {
            controller.avPlayerLayer.frame = uiView.bounds
        }
        CATransaction.commit()
        #if canImport(MobileVLCKit)
        if controller.activeEngine == .vlcKit, (controller.vlcPlayer.drawable as? UIView) !== uiView {
            controller.vlcPlayer.drawable = uiView
        }
        #endif
    }
}
