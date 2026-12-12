import AppKit
import SwiftUI

@main
@MainActor
enum TokenPetApp {
    static func main() {
        if CommandLine.arguments.contains("--self-test") {
            exit(RustBridge.selfTest())
        }
        RustBridge.handleStartupArguments()
        let app = NSApplication.shared
        let delegate = MenuBarController()
        app.setActivationPolicy(.accessory)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }
}
