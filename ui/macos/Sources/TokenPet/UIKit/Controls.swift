import SwiftUI

struct Vibrancy: NSViewRepresentable {
    func makeNSView(context: Context) -> NSVisualEffectView {
        let effect = NSVisualEffectView()
        effect.material = .popover
        effect.blendingMode = .behindWindow
        effect.state = .active
        return effect
    }

    func updateNSView(_ view: NSVisualEffectView, context: Context) {}
}

struct SectionCard<Content: View>: View {
    @ViewBuilder var content: () -> Content
    private let kit = DesignTokens.shared

    var body: some View {
        content()
            .padding(kit.md)
            .background(kit.surface, in: RoundedRectangle(cornerRadius: kit.radius))
            .overlay(RoundedRectangle(cornerRadius: kit.radius).strokeBorder(kit.border))
    }
}

struct SegmentedPill<Value: Hashable>: View {
    let label: String
    @Binding var selection: Value
    let values: [Value]
    let title: (Value) -> String
    private let kit = DesignTokens.shared

    var body: some View {
        HStack(spacing: kit.md) {
            Text(label).font(kit.heading)
            Spacer()
            Picker(label, selection: $selection) {
                ForEach(values, id: \.self) { item in
                    Text(title(item)).tag(item)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .frame(width: 216)
        }
    }
}

struct PetSkinCard: View {
    let pet: Pet
    let language: Language
    @Binding var selection: Pet
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let kit = DesignTokens.shared

    var body: some View {
        let selected = pet == selection
        Button {
            withAnimation(kit.transition(reduceMotion)) { selection = pet }
        } label: {
            VStack(spacing: kit.sm) {
                Image(nsImage: PetSprites.image(pet, .idle, frame: 0))
                    .resizable().interpolation(.none).frame(width: 64, height: 44)
                Text(pet.title(language)).font(kit.caption.weight(.medium))
            }
            .frame(maxWidth: .infinity).padding(.vertical, kit.sm)
            .background(selected ? kit.accent.opacity(0.14) : kit.border.opacity(0.35),
                        in: RoundedRectangle(cornerRadius: kit.smallRadius))
            .overlay(RoundedRectangle(cornerRadius: kit.smallRadius)
                .strokeBorder(selected ? kit.accent : .clear, lineWidth: 1.5))
        }
        .buttonStyle(.plain)
        .help(PetCatalog.shared.detail(pet, language))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

struct UpdateBanner: View {
    @ObservedObject var store: PetStore
    private let kit = DesignTokens.shared

    var body: some View {
        let language = store.language
        let available = store.update?.update_available == true
        SectionCard {
            HStack(spacing: kit.md) {
                Image(systemName: "arrow.down.circle.fill").foregroundStyle(kit.indigo)
                VStack(alignment: .leading, spacing: 1) {
                    Text(language[.update]).font(kit.heading)
                    if available, let version = store.update?.latest_version {
                        Text(language.format(.available, version)).font(kit.caption)
                    } else if store.update != nil {
                        Text(language[.latest]).font(kit.caption).foregroundStyle(kit.secondary)
                    }
                }
                Spacer()
                if store.installing || store.checking {
                    ProgressView().controlSize(.small)
                    Text(language[store.installing ? .installing : .checking])
                } else {
                    Button(language[available ? .install : .check]) { store.updateAction() }
                        .buttonStyle(.borderedProminent).tint(kit.indigo)
                        .disabled(store.config == nil)
                }
            }
        }
    }
}
