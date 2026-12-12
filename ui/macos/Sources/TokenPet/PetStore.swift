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

    var menuTitle: String { snapshot?.menuTitle ?? "" }
    var activity: StageActivity {
        StageActivity(mood: snapshot?.cat_mood ?? "sleeping",
                      measured: snapshot?.aggregate_measured_tps,
                      working: snapshot?.working_session_count ?? 0)
    }
    var language: Language { config?.language ?? .ko }

    func start() {
        Task {
            do {
                config = try await bridge.start { [weak self] result in
                    guard let self else { return }
                    switch result {
                    case .success(let value):
                        if value != self.snapshot {
                            let oldMotion = self.activity.motion
                            let oldTitle = self.menuTitle
                            self.snapshot = value
                            if let info = value.update, self.update != info { self.update = info }
                            if oldMotion != self.activity.motion || oldTitle != self.menuTitle {
                                self.statusChanged?()
                            }
                        }
                    case .failure(let error):
                        self.problem = error.localizedDescription
                    }
                }
                statusChanged?()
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
                statusChanged?()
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
