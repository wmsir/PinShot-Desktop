// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PinShotCore",
    platforms: [
        .iOS(.v16),
        .macOS(.v13),
    ],
    products: [
        .library(name: "PinShotCore", targets: ["PinShotCore"]),
    ],
    targets: [
        .target(name: "PinShotCore"),
        .testTarget(name: "PinShotCoreTests", dependencies: ["PinShotCore"]),
    ]
)
