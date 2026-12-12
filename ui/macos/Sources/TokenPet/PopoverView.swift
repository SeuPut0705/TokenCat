import SwiftUI

struct PopoverView: View {
    @ObservedObject var store: PetStore
    @State private var settings = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let kit = DesignTokens.shared

    var body: some View {
        VStack(spacing: kit.md) {
            PopoverHeader(language: store.language, settings: $settings)
            if let problem = store.problem {
                ProblemBanner(problem: problem, dismissible: store.config != nil) { store.problem = nil }
            }
            if settings {
                SettingsView(store: store)
            } else {
                PetStageCard(pet: store.pet, activity: store.activity, language: store.language)
                MetricStrip(snapshot: store.snapshot, language: store.language)
                if store.update?.update_available == true { UpdateBanner(store: store) }
                LiveSessions(snapshot: store.snapshot, language: store.language)
            }
            Divider()
            StatusFooter(store: store, showMetrics: !settings)
        }
        .padding(kit.lg)
        .frame(width: kit.popoverWidth)
        .font(kit.body)
        .foregroundStyle(kit.text)
        .tint(kit.accent)
        .background(Vibrancy())
        .animation(kit.transition(reduceMotion), value: store.activity.level)
        .animation(kit.transition(reduceMotion), value: store.update?.update_available)
    }
}
