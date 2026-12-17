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
    case avPlayer = "AVPlayer 硬件解码"
    case vlcKit = "VLCKit 全格式解码"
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
    @Published var currentMs: Int64 = 0
    @Published var durationMs: Int64 = 1
    @Published var playbackSpeed: Double = 1.0
    @Published var volumePercent: Int = 100
    @Published var activeEngine: ActivePlaybackEngine = .avPlayer
    @Published var activeItem: MediaPosterItem?
    @Published var registeredFontName: String = ""

    let avPlayer = AVPlayer()
    let avPlayerLayer = AVPlayerLayer()
    private var pipController: AVPictureInPictureController?
    private let speechSynthesizer = AVSpeechSynthesizer()
    private var timer: Timer?
    var onTrackEnded: (() -> Void)?
    var onRemoteNext: (() -> Void)?
    var onRemotePrev: (() -> Void)?

    #if canImport(MobileVLCKit)
    let vlcPlayer = VLCMediaPlayer()
    #endif

    override init() {
        super.init()
        avPlayerLayer.player = avPlayer
        avPlayerLayer.videoGravity = .resizeAspect
        configureAudioSession()
        configureRemoteCommands()
        if AVPictureInPictureController.isPictureInPictureSupported() {
            pipController = AVPictureInPictureController(playerLayer: avPlayerLayer)
        }
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleAvItemEnded),
            name: .AVPlayerItemDidPlayToEndTime,
            object: nil
        )
        startPollingTimer()
    }

    deinit {
        timer?.invalidate()
        NotificationCenter.default.removeObserver(self)
    }

    private func configureAudioSession() {
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback, mode: .moviePlayback, options: [.allowAirPlay, .allowBluetoothA2DP])
            try session.setActive(true)
        } catch {
            // Best-effort audio session activation
        }
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.playCommand.isEnabled = true
        center.playCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.play() }
            return .success
        }
        center.pauseCommand.isEnabled = true
        center.pauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.pause() }
            return .success
        }
        center.togglePlayPauseCommand.isEnabled = true
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.togglePlayPause() }
            return .success
        }
        center.nextTrackCommand.isEnabled = true
        center.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.onRemoteNext?() }
            return .success
        }
        center.previousTrackCommand.isEnabled = true
        center.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.onRemotePrev?() }
            return .success
        }
        center.changePlaybackPositionCommand.isEnabled = true
        center.changePlaybackPositionCommand.addTarget { [weak self] event in
            if let posEvent = event as? MPChangePlaybackPositionCommandEvent {
                Task { @MainActor in self?.seek(toMs: Int64(posEvent.positionTime * 1000.0)) }
                return .success
            }
            return .commandFailed
        }
    }

    @objc private func handleAvItemEnded() {
        Task { @MainActor in
            self.isPlaying = false
            self.onTrackEnded?()
        }
    }

    private func startPollingTimer() {
        timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.pollPlaybackState()
            }
        }
    }

    private func pollPlaybackState() {
        switch activeEngine {
        case .avPlayer:
            let cur = CMTimeGetSeconds(avPlayer.currentTime())
            let dur = CMTimeGetSeconds(avPlayer.currentItem?.duration ?? .zero)
            if cur.isFinite && cur >= 0 { currentMs = Int64(cur * 1000.0) }
            if dur.isFinite && dur > 0 { durationMs = Int64(dur * 1000.0) }
            isPlaying = avPlayer.rate > 0
        case .vlcKit:
            #if canImport(MobileVLCKit)
            let cur = Int64(vlcPlayer.time.intValue)
            let dur = Int64(vlcPlayer.media?.length.intValue ?? 0)
            if cur >= 0 { currentMs = cur }
            if dur > 0 { durationMs = dur }
            isPlaying = vlcPlayer.isPlaying
            #endif
        }
        updateNowPlayingInfo()
    }

    private func updateNowPlayingInfo() {
        guard let item = activeItem else { return }
        let info: [String: Any] = [
            MPMediaItemPropertyTitle: item.title,
            MPMediaItemPropertyArtist: "瞬贴 PinShot",
            MPMediaItemPropertyAlbumTitle: item.extensionName.uppercased(),
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(currentMs) / 1000.0,
            MPMediaItemPropertyPlaybackDuration: Double(max(1, durationMs)) / 1000.0,
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? playbackSpeed : 0.0
        ]
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    func playItem(_ item: MediaPosterItem, startMs: Int64 = 0, aspect: VideoAspectMode = .fit) {
        stopAll()
        activeItem = item
        applyAspect(aspect)

        let url: URL? = item.playURL.hasPrefix("/") ? URL(fileURLWithPath: item.playURL) : URL(string: item.playURL)
        guard let mediaURL = url else { return }

        #if canImport(MobileVLCKit)
        let shouldUseVlc = MediaFormatCatalog.prefersVlcEngine(item.fileName) || MediaFormatCatalog.prefersVlcEngine(item.playURL)
        #else
        let shouldUseVlc = false
        #endif

        if shouldUseVlc {
            #if canImport(MobileVLCKit)
            activeEngine = .vlcKit
            let media = VLCMedia(url: mediaURL)
            if !item.authHeader.isEmpty {
                media.addOption(":http-user-agent=PinShot-iOS/1.12.1")
            }
            vlcPlayer.media = media
            vlcPlayer.play()
            if startMs > 0 {
                vlcPlayer.time = VLCTime(int: Int32(min(startMs, Int64(Int32.max))))
            }
            vlcPlayer.rate = Float(playbackSpeed)
            isPlaying = true
            #endif
        } else {
            activeEngine = .avPlayer
            var headers: [String: String] = [:]
            if !item.authHeader.isEmpty {
                headers["Authorization"] = item.authHeader
            }
            let asset = AVURLAsset(url: mediaURL, options: headers.isEmpty ? nil : ["AVURLAssetHTTPHeaderFieldsKey": headers])
            let playerItem = AVPlayerItem(asset: asset)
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
        avPlayer.pause()
        avPlayer.replaceCurrentItem(with: nil)
        #if canImport(MobileVLCKit)
        vlcPlayer.stop()
        #endif
        isPlaying = false
    }

    func play() {
        switch activeEngine {
        case .avPlayer:
            avPlayer.playImmediately(atRate: Float(playbackSpeed))
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.play()
            vlcPlayer.rate = Float(playbackSpeed)
            #endif
        }
        isPlaying = true
    }

    func pause() {
        switch activeEngine {
        case .avPlayer:
            avPlayer.pause()
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.pause()
            #endif
        }
        isPlaying = false
    }

    func togglePlayPause() {
        if isPlaying { pause() } else { play() }
    }

    func seek(toMs targetMs: Int64) {
        let clamped = max(0, min(max(durationMs, targetMs), targetMs))
        currentMs = clamped
        switch activeEngine {
        case .avPlayer:
            avPlayer.seek(to: CMTime(value: clamped, timescale: 1000), toleranceBefore: .zero, toleranceAfter: .zero)
        case .vlcKit:
            #if canImport(MobileVLCKit)
            vlcPlayer.time = VLCTime(int: Int32(min(clamped, Int64(Int32.max))))
            #endif
        }
    }

    func stepFrame(delta: Int) -> Int64 {
        pause()
        let next = SubtitleStudyEngine.stepFrameMs(currentMs: currentMs, durationMs: max(1, durationMs), fps: 24.0, deltaFrames: delta)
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
        controller.avPlayerLayer.isHidden = (controller.activeEngine != .avPlayer)
        controller.avPlayerLayer.frame = uiView.bounds
        #if canImport(MobileVLCKit)
        if controller.activeEngine == .vlcKit {
            controller.vlcPlayer.drawable = uiView
        }
        #endif
    }
}
