import PinShotCore
import SwiftUI

@main
struct PinShotApp: App {
    @StateObject private var storeKit = StoreKitManager()
    @StateObject private var playerController = DualEnginePlayerController()
    @StateObject private var studio = StudioStore()

    var body: some Scene {
        WindowGroup {
            PinShotRootView()
                .environmentObject(storeKit)
                .environmentObject(playerController)
                .environmentObject(studio)
                .preferredColorScheme(.dark)
                .task {
                    await FwptTelemetryService.pingOnStartupIfAllowed()
                }
        }
    }
}
