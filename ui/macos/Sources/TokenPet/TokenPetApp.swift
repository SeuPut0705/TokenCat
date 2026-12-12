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
        let delegate = AppDelegate()
        app.setActivationPolicy(.accessory)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }
}

@MainActor
private final class AppDelegate: NSObject, NSApplicationDelegate, NSPopoverDelegate {
    private let store = PetStore()
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let popover = NSPopover()

    func applicationDidFinishLaunching(_ notification: Notification) {
        popover.behavior = .transient
        popover.delegate = self
        item.button?.target = self
        item.button?.action = #selector(toggle)
        item.button?.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
        store.statusChanged = { [weak self] in self?.refreshItem() }
        NSApp.appearance = store.theme.appearance
        refreshItem()
        store.start()
    }

    private func refreshItem() {
        guard let button = item.button else { return }
        let title = store.snapshot?.menuTitle ?? ""
        let icon = PetSprites.image(store.pet, store.motion, frame: 0)
        if button.image !== icon { button.image = icon }
        if button.title != title { button.title = title }
        button.imagePosition = title.isEmpty ? .imageOnly : .imageLeft
        button.toolTip = "TokenPet " + title
        button.setAccessibilityLabel(button.toolTip)
    }

    @objc private func toggle() {
        guard let button = item.button else { return }
        if popover.isShown {
            popover.performClose(nil)
        } else {
            popover.contentViewController = NSHostingController(rootView: PopoverView(store: store))
            popover.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
            popover.contentViewController?.view.window?.makeKey()
        }
    }

    func popoverDidClose(_ notification: Notification) {
        // Release the timeline and cancel the view's metrics task between visits.
        popover.contentViewController = nil
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        store.bridge.shutdown { sender.reply(toApplicationShouldTerminate: true) }
        return .terminateLater
    }
}
