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

struct PillContainer<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        content()
            .padding(12)
            .background(.primary.opacity(0.045), in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(.primary.opacity(0.08)))
    }
}

struct SegmentedToggle<Value: Hashable>: View {
    let label: String
    @Binding var selection: Value
    let values: [Value]
    let title: (Value) -> String

    var body: some View {
        Picker(label, selection: $selection) {
            ForEach(values, id: \.self) { item in
                Text(title(item)).tag(item)
            }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
    }
}

struct PetSkinCard: View {
    let pet: Pet
    let language: Language
    @Binding var selection: Pet

    var body: some View {
        let selected = pet == selection
        Button { selection = pet } label: {
            VStack(spacing: 3) {
                Image(nsImage: PetSprites.image(pet, .idle, frame: 0))
                    .resizable().interpolation(.none).frame(width: 60, height: 36)
                Text(pet.title(language)).font(.caption.weight(.medium))
            }
            .frame(maxWidth: .infinity).padding(.vertical, 6)
            .background(selected ? Color.accentColor.opacity(0.14) : Color.primary.opacity(0.04),
                        in: RoundedRectangle(cornerRadius: 10))
            .overlay(RoundedRectangle(cornerRadius: 10)
                .strokeBorder(selected ? Color.accentColor : .clear, lineWidth: 1.5))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

struct UpdateBanner: View {
    @ObservedObject var store: PetStore

    var body: some View {
        let language = store.language
        let available = store.update?.update_available == true
        let version = store.update?.latest_version ?? ""
        HStack(spacing: 8) {
            Image(systemName: "arrow.down.circle.fill").foregroundStyle(Color.accentColor)
            VStack(alignment: .leading, spacing: 2) {
                Text(language.text("업데이트", "Update")).fontWeight(.medium)
                if available {
                    Text("TokenPet \(version)").font(.caption)
                } else if store.update != nil {
                    Text(language.text("최신 버전입니다", "Up to date")).font(.caption).foregroundStyle(.secondary)
                }
            }
            Spacer()
            if store.installing || store.checking {
                ProgressView().controlSize(.small)
                Text(store.installing ? language.text("설치 중", "Installing") : language.text("확인 중", "Checking"))
            } else {
                Button(available ? language.text("지금 설치", "Install now") : language.text("확인", "Check")) {
                    store.updateAction()
                }
                .buttonStyle(.borderedProminent)
                .disabled(store.config == nil)
            }
        }
    }
}
