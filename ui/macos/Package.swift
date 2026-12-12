// swift-tools-version: 5.9
import Foundation
import PackageDescription

// Keep only the static archive here. Cargo also emits a dylib in its release directory.
let archiveDirectory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .appendingPathComponent(".build/rust").path

let package = Package(
    name: "TokenPet",
    platforms: [.macOS(.v13)],
    targets: [
        .systemLibrary(name: "TokenCatFFI"),
        .executableTarget(
            name: "TokenPet",
            dependencies: ["TokenCatFFI"],
            linkerSettings: [
                .unsafeFlags(["-L", archiveDirectory]),
                .linkedLibrary("tokencat_ffi"),
                .linkedFramework("AppKit"),
                .linkedFramework("SwiftUI"),
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("SystemConfiguration")
            ]
        ),
        .testTarget(name: "TokenPetTests", dependencies: ["TokenPet"])
    ]
)
