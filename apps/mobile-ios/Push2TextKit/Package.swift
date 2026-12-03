// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Push2TextKit",
    platforms: [
        .iOS(.v15),
        .macOS(.v13),
    ],
    products: [
        .library(
            name: "Push2TextCore",
            targets: ["Push2TextCore"]
        ),
    ],
    targets: [
        // Pure-Swift core logic (state machine, formatting, Jetsam budget guard, handoff)
        // testable via `swift test` on macOS/CI without needing an iPhone or XCFramework build.
        .target(
            name: "Push2TextCore"
        ),
        .testTarget(
            name: "Push2TextCoreTests",
            dependencies: ["Push2TextCore"]
        ),
    ]
)
