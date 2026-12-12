import Foundation

enum CopyKey: String, CaseIterable {
    case brand, localizedBrand = "tray", live, settings, theme, language, character, update = "updates"
    case system, light, dark, korean, english, latest = "current", installing = "applying", checking, install = "apply", check
    case active, today, speed, sessions, empty, cpu, memory = "ram", disk, quit = "exit", unknown
    case thinking, working, waiting, error, idle, busy = "workingCount", asleep = "sleeping", alert, petAction, happy, version, missing, available, cost, ai
}

struct I18nCatalog {
    static let shared = I18nCatalog(data: KitResources.data("i18n"))
    private let values: [String: [String: String]]

    init(data: Data?) {
        values = data.flatMap { try? JSONDecoder().decode([String: [String: String]].self, from: $0) } ?? [:]
    }

    func string(_ key: CopyKey, _ language: Language) -> String {
        if let value = values[language.rawValue]?[key.rawValue], !value.isEmpty { return value }
        let pair = Self.fallback(key)
        return language == .ko ? pair.0 : pair.1
    }

    private static func fallback(_ key: CopyKey) -> (String, String) {
        switch key {
        case .brand: return ("TokenPet", "TokenPet")
        case .localizedBrand: return ("TokenPet · 토큰펫", "TokenPet")
        case .live: return ("라이브", "Live")
        case .settings: return ("설정", "Settings")
        case .theme: return ("테마", "Theme")
        case .language: return ("언어", "Language")
        case .character: return ("캐릭터", "Character")
        case .update: return ("업데이트", "Updates")
        case .system: return ("시스템", "System")
        case .light: return ("라이트", "Light")
        case .dark: return ("다크", "Dark")
        case .korean: return ("한국어", "한국어")
        case .english: return ("English", "English")
        case .latest: return ("최신 버전입니다", "You're up to date")
        case .installing: return ("설치 중…", "Installing…")
        case .checking: return ("확인 중…", "Checking…")
        case .install: return ("업데이트", "Update")
        case .check: return ("지금 확인", "Check now")
        case .active: return ("활성 AI", "Active AI")
        case .today: return ("오늘의 토큰", "Today's tokens")
        case .speed: return ("생성 속도", "Output speed")
        case .sessions: return ("실시간 세션", "Live sessions")
        case .empty: return ("아직 열린 AI 세션이 없어요", "No open AI sessions yet")
        case .cpu: return ("CPU", "CPU")
        case .memory: return ("RAM", "RAM")
        case .disk: return ("DISK", "DISK")
        case .quit: return ("종료", "Quit")
        case .unknown: return ("미확인 AI", "Unknown AI")
        case .thinking: return ("생각 중", "Thinking")
        case .working: return ("작업 중", "Working")
        case .waiting: return ("응답 대기", "Waiting")
        case .error: return ("오류", "Error")
        case .idle: return ("휴식 중", "Idle")
        case .busy: return ("{0}개 작업 중", "{0} working")
        case .asleep: return ("자는 중", "Sleeping")
        case .alert: return ("알림", "Alert")
        case .petAction: return ("{0} 쓰다듬기", "Pet {0}")
        case .happy: return ("행복해요", "Happy")
        case .version: return ("v{0}", "v{0}")
        case .missing: return ("—", "—")
        case .available: return ("새 버전 {0}", "Version {0} available")
        case .cost: return ("예상 {0}", "Est. {0}")
        case .ai: return ("AI", "AI")
        }
    }
}

extension Language {
    subscript(_ key: CopyKey) -> String { I18nCatalog.shared.string(key, self) }

    func format(_ key: CopyKey, _ value: String) -> String {
        self[key].replacingOccurrences(of: "{0}", with: value)
    }

    func activity(_ state: StageActivity) -> String {
        switch state.motion {
        case .walk, .run: return format(.busy, String(state.working))
        case .idle: return self[.idle]
        case .waiting: return self[.waiting]
        case .happy: return self[.happy]
        case .sleep: return self[.asleep]
        case .alert: return self[.alert]
        }
    }

    func menuLabel(_ title: String) -> String {
        title.isEmpty ? self[.localizedBrand] : self[.localizedBrand] + " " + title
    }
}

extension Theme {
    func title(_ language: Language) -> String {
        switch self {
        case .system: return language[.system]
        case .light: return language[.light]
        case .dark: return language[.dark]
        }
    }
}

extension Provider {
    func title(_ language: Language) -> String {
        switch self {
        case .custom(let name): return name
        case .named("generic_llm"): return language[.unknown]
        case .named("claude_code"): return "Claude Code"
        case .named("lm_studio"): return "LM Studio"
        case .named("open_code"): return "OpenCode"
        case .named("omp"): return "omp"
        case .named(let name): return name.replacingOccurrences(of: "_", with: " ").capitalized
        }
    }
}
