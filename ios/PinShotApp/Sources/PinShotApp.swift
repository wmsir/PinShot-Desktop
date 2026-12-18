import PinShotCore
import SwiftUI

@main
struct PinShotApp: App {
    @StateObject private var storeKit = StoreKitManager()
    @StateObject private var playerController = DualEnginePlayerController()

    var body: some Scene {
        WindowGroup {
            PinShotRootView()
                .environmentObject(storeKit)
                .environmentObject(playerController)
                .preferredColorScheme(.dark)
                .task {
                    await FwptTelemetryService.pingOnStartupIfAllowed()
                }
        }
    }
}
