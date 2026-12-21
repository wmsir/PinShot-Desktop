import Foundation
import UIKit

/// Lightweight, non-blocking FWPT platform fleet telemetry reporter for PinShot iOS.
///
/// Sends minimal anonymous device check-ins (`appKey: "pinshot"`, persisted random anonymous UUID,
/// app version, generic device model, OS version, arch, locale) to
/// `https://fwpt.cn/api/v1/inquiry/device-ping`.
/// Respects user opt-out preference in UserDefaults, never collects personal hostnames or media data,
/// rate-limits pings to at most once every 30 minutes, and silently ignores all network failures.
enum FwptTelemetryService {
    static let defaultPingURL = URL(string: "https://fwpt.cn/api/v1/inquiry/device-ping")!
    static let anonDeviceIdKey = "pinshot_fwpt_anon_device_id_v1"
    static let optOutKey = "pinshot_fwpt_telemetry_opt_out_v1"
    static let lastPingAtKey = "pinshot_fwpt_last_ping_at_v1"
    private static let minPingIntervalSeconds: TimeInterval = 30 * 60

    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 6
        config.timeoutIntervalForResource = 8
        config.waitsForConnectivity = false
        return URLSession(configuration: config)
    }()

    struct DevicePingPayload: Encodable {
        let appKey: String
        let deviceId: String
        let appVersion: String
        let os: String
        let osVersion: String
        let arch: String
        let channel: String
        let deviceName: String
        let deviceModel: String
        let locale: String
    }

    static var isOptedOut: Bool {
        get { UserDefaults.standard.bool(forKey: optOutKey) }
        set { UserDefaults.standard.set(newValue, forKey: optOutKey) }
    }

    static func getOrCreateAnonymousDeviceId(defaults: UserDefaults = .standard) -> String {
        if let existing = defaults.string(forKey: anonDeviceIdKey)?
            .trimmingCharacters(in: .whitespacesAndNewlines),
           existing.count >= 12,
           existing.count <= 64,
           existing.allSatisfy({ $0.isLetter || $0.isNumber || $0 == "_" || $0 == "-" }) {
            return existing
        }
        let generated = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
        defaults.set(generated, forKey: anonDeviceIdKey)
        return generated
    }

    private static func hardwareModelIdentifier() -> String {
        var systemInfo = utsname()
        uname(&systemInfo)
        let machine = withUnsafePointer(to: &systemInfo.machine) {
            $0.withMemoryRebound(to: CChar.self, capacity: 1) { ptr in
                String(validatingUTF8: ptr)
            }
        }
        return (machine ?? "iOS").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func cpuArchitecture() -> String {
        #if arch(arm64)
        return "arm64"
        #elseif arch(x86_64)
        return "x86_64"
        #else
        return "arm64"
        #endif
    }

    @MainActor
    private static func collectDeviceMetadata() -> (osVersion: String, genericModel: String) {
        let dev = UIDevice.current
        // Use generic device model ("iPhone" / "iPad") rather than dev.name to avoid leaking user names.
        return (osVersion: "iOS \(dev.systemVersion)", genericModel: dev.model)
    }

    static func pingOnStartupIfAllowed(
        endpoint: URL = defaultPingURL,
        force: Bool = false
    ) async {
        let defaults = UserDefaults.standard
        if defaults.bool(forKey: optOutKey) {
            return
        }
        let now = Date().timeIntervalSince1970
        let lastPing = defaults.double(forKey: lastPingAtKey)
        if !force && lastPing > 0 && (now - lastPing) < minPingIntervalSeconds {
            return
        }

        let meta = await collectDeviceMetadata()
        let anonId = getOrCreateAnonymousDeviceId(defaults: defaults)
        let appVersion = (Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String)?
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .prefix(40)
            .description ?? "1.12.10"
        let hwModel = String(hardwareModelIdentifier().prefix(64))
        let genericName = String("\(meta.genericModel) (\(hwModel))".prefix(64))
        let localeRaw = Locale.preferredLanguages.first ?? Locale.current.identifier
        let locale = String(localeRaw.replacingOccurrences(of: "_", with: "-").prefix(24))

        let payload = DevicePingPayload(
            appKey: "pinshot",
            deviceId: anonId,
            appVersion: appVersion.isEmpty ? "1.12.10" : appVersion,
            os: "ios",
            osVersion: String(meta.osVersion.prefix(48)),
            arch: cpuArchitecture(),
            channel: "ios-appstore",
            deviceName: genericName,
            deviceModel: hwModel,
            locale: locale.isEmpty ? "en" : locale
        )

        guard let body = try? JSONEncoder().encode(payload) else {
            return
        }
        var request = URLRequest(url: endpoint)
        request.httpMethod = "POST"
        request.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        request.setValue("PinShot-iOS/\(payload.appVersion)", forHTTPHeaderField: "User-Agent")
        request.httpBody = body

        do {
            let (_, response) = try await session.data(for: request)
            if let http = response as? HTTPURLResponse, (200...299).contains(http.statusCode) {
                defaults.set(now, forKey: lastPingAtKey)
            }
        } catch {
            // Silently ignore telemetry network failures
        }
    }
}
