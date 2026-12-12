import SwiftUI

struct SettingsView: View {
    @ObservedObject var store: PetStore
    private var language: Language { store.language }
    private let kit = DesignTokens.shared

    var body: some View {
        VStack(spacing: kit.md) {
            SectionCard {
                VStack(spacing: kit.md) {
                    SegmentedPill(label: language[.theme], selection: $store.theme, values: Theme.allCases) {
                        $0.title(language)
                    }
                    SegmentedPill(label: language[.language],
                                  selection: Binding(get: { language }, set: store.saveLanguage),
                                  values: [Language.ko, .en]) { language[$0 == .ko ? .korean : .english] }
                        .disabled(store.config == nil || store.saving)
                }
            }
            SectionCard {
                VStack(alignment: .leading, spacing: kit.md) {
                    Text(language[.character]).font(kit.heading)
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: kit.sm), count: 3),
                              spacing: kit.sm) {
                        ForEach(Pet.allCases, id: \.self) { pet in
                            PetSkinCard(pet: pet, language: language, selection: $store.pet)
                        }
                    }
                }
            }
            UpdateBanner(store: store)
        }
    }
}
