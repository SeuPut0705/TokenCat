import SwiftUI

struct PopoverHeader: View {
    let language: Language
    @Binding var settings: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let kit = DesignTokens.shared

    var body: some View {
        HStack(spacing: kit.md) {
            Text(language[.brand]).font(kit.title).help(language[.localizedBrand])
            Spacer()
            HStack(spacing: 0) {
                tab(false, .live, "waveform.path.ecg")
                tab(true, .settings, "gearshape")
            }
            .padding(2)
            .background(kit.border.opacity(0.5), in: Capsule())
        }
    }

    private func tab(_ value: Bool, _ key: CopyKey, _ icon: String) -> some View {
        Button {
            withAnimation(kit.transition(reduceMotion)) { settings = value }
        } label: {
            Label(language[key], systemImage: icon)
                .labelStyle(.titleAndIcon).font(kit.caption.weight(.semibold))
                .foregroundStyle(settings == value ? kit.text : kit.secondary)
                .padding(.horizontal, kit.md).padding(.vertical, kit.sm)
                .background(settings == value ? kit.surface : .clear, in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(settings == value ? .isSelected : [])
    }
}

struct ProblemBanner: View {
    let problem: String
    let dismissible: Bool
    let dismiss: () -> Void

    var body: some View {
        let kit = DesignTokens.shared
        HStack(spacing: kit.md) {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(kit.gold)
            Text(problem).lineLimit(2).font(kit.caption).help(problem)
            Spacer()
            if dismissible {
                Button(action: dismiss) { Image(systemName: "xmark") }.buttonStyle(.plain)
            }
        }
    }
}

struct StatusFooter: View {
    @ObservedObject var store: PetStore
    let showMetrics: Bool
    @State private var metrics: SystemMetrics?
    private let kit = DesignTokens.shared

    var body: some View {
        HStack(spacing: kit.md) {
            Text(store.language.format(.version, store.version))
            Spacer(minLength: 0)
            if showMetrics, let metrics {
                counter("cpu", metrics.cpu_percent, .cpu)
                    .overlay(alignment: .top) {
                        SourceSparks(source: .cpu(metrics.cpu_percent))
                            .frame(height: 12).offset(y: -12)
                    }
                counter("memorychip", metrics.ram_percent, .memory)
                    .overlay(alignment: .top) {
                        SourceSparks(source: .ram(metrics.ram_percent))
                            .frame(height: 12).offset(y: -12)
                    }
                counter("internaldrive", metrics.disk_percent, .disk)
                    .foregroundStyle(metrics.disk_percent >= 90 ? kit.amber : kit.secondary)
            }
            Spacer(minLength: 0)
            Button { NSApp.terminate(nil) } label: {
                Label(store.language[.quit], systemImage: "power").labelStyle(.iconOnly)
            }
            .help(store.language[.quit])
            .buttonStyle(.plain).keyboardShortcut("q")
        }
        .padding(.top, showMetrics ? max(0, 12 - kit.md) : 0)
        .font(kit.caption).foregroundStyle(kit.secondary)
        .task(id: showMetrics && store.config != nil) {
            guard showMetrics, store.config != nil else { return }
            while !Task.isCancelled {
                metrics = try? await store.bridge.metrics()
                do { try await Task.sleep(for: .seconds(2)) } catch { break }
            }
        }
    }

    private func counter(_ icon: String, _ value: UInt8, _ key: CopyKey) -> some View {
        HStack(spacing: 3) {
            Image(systemName: icon)
            Text("\(value)%").monospacedDigit()
        }
        .help(store.language[key])
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(store.language[key] + " \(value)%")
    }
}
