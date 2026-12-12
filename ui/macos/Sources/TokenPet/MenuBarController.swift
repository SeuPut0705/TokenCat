import SwiftUI

@MainActor
final class MenuBarController: NSObject, NSApplicationDelegate, NSPopoverDelegate {
    private let store = PetStore()
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let popover = NSPopover()

    func applicationDidFinishLaunching(_ notification: Notification) {
        popover.behavior = .transient
        popover.delegate = self
        item.button?.target = self
        item.button?.action = #selector(toggle)
        item.button?.font = DesignTokens.shared.menuFont
        store.statusChanged = { [weak self] in self?.refreshItem() }
        NSApp.appearance = store.theme.appearance
        refreshItem()
        store.start()
    }

    private func refreshItem() {
        guard let button = item.button else { return }
        let title = store.menuTitle
        let icon = PetSprites.image(store.pet, store.activity.motion, frame: 0)
        if button.image !== icon { button.image = icon }
        if button.title != title { button.title = title }
        button.imagePosition = title.isEmpty ? .imageOnly : .imageLeft
        button.toolTip = store.language.menuLabel(title)
        button.setAccessibilityLabel(button.toolTip)
    }

    @objc private func toggle() {
        guard let button = item.button else { return }
        if popover.isShown {
            popover.performClose(nil)
        } else {
            let content = PopoverView(store: store).fixedSize()
            popover.contentViewController = NSHostingController(rootView: content)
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
