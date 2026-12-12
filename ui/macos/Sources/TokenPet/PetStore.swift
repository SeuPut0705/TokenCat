import AppKit
import Combine

enum Theme: String, CaseIterable {
    case system, light, dark

    var appearance: NSAppearance? {
        switch self {
        case .system: return nil
        case .light: return NSAppearance(named: .aqua)
        case .dark: return NSAppearance(named: .darkAqua)
        }
    }

    func title(_ language: Language) -> String {
        switch self {
        case .system: return language.text("시스템", "System")
        case .light: return language.text("라이트", "Light")
        case .dark: return language.text("다크", "Dark")
        }
    }
}

@MainActor
final class PetStore: ObservableObject {
    let bridge = RustBridge()
    let version = RustBridge.version
    var statusChanged: (() -> Void)?

    @Published private(set) var snapshot: HubSnapshot?
    @Published private(set) var config: HubConfig?
    @Published private(set) var update: UpdateInfo?
    @Published private(set) var checking = false
    @Published private(set) var installing = false
    @Published private(set) var saving = false
    @Published var problem: String?

    @Published var pet = Pet(rawValue: UserDefaults.standard.string(forKey: "pet") ?? "") ?? .snow {
        didSet {
            UserDefaults.standard.set(pet.rawValue, forKey: "pet")
            statusChanged?()
        }
    }

    @Published var theme = Theme(rawValue: UserDefaults.standard.string(forKey: "theme") ?? "") ?? .system {
        didSet {
            UserDefaults.standard.set(theme.rawValue, forKey: "theme")
            NSApp.appearance = theme.appearance
        }
    }

    var motion: Motion { Motion(mood: snapshot?.cat_mood ?? "sleeping") }
    var language: Language { config?.language ?? .ko }

    func start() {
        Task {
            do {
                config = try await bridge.start { [weak self] result in
                    guard let self else { return }
                    switch result {
                    case .success(let value):
                        if value != self.snapshot {
                            let changed = self.snapshot?.menuTitle != value.menuTitle ||
                                self.snapshot?.cat_mood != value.cat_mood
                            self.snapshot = value
                            if let info = value.update, self.update != info { self.update = info }
                            if changed { self.statusChanged?() }
                        }
                    case .failure(let error):
                        self.problem = error.localizedDescription
                    }
                }
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    func saveLanguage(_ language: Language) {
        guard var next = config, language != next.language, !saving else { return }
        next.language = language
        saving = true
        Task {
            defer { saving = false }
            do {
                try await bridge.save(next)
                config = next
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    func updateAction() {
        guard config != nil, !checking, !installing else { return }
        problem = nil
        if update?.update_available == true {
            installing = true
            Task {
                do {
                    try await bridge.applyUpdate()
                    NSApp.terminate(nil)
                } catch {
                    installing = false
                    problem = error.localizedDescription
                }
            }
        } else {
            checking = true
            Task {
                defer { checking = false }
                do { update = try await bridge.checkUpdate() }
                catch { problem = error.localizedDescription }
            }
        }
    }
}
