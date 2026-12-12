import Foundation

// Keep wire names verbatim, including acronyms and the keys in env_overrides.
struct HubSnapshot: Decodable, Equatable {
    let schema_version: UInt32
    let app_version: String
    let cat_mood: String
    let sessions: [SessionRecord]
    let active_session_count: Int
    let working_session_count: Int
    let total_tokens_today: UInt64
    let total_cost_usd_today: Double?
    let aggregate_measured_tps: Double?
    let update: UpdateInfo?

    var menuTitle: String {
        Display.menuTitle(active: active_session_count, measured: aggregate_measured_tps)
    }
}

struct SessionRecord: Decodable, Identifiable, Equatable {
    let id: String
    let label: String
    let provider: Provider
    let model: String?
    let state: String
    let speed: SpeedMeasurement
}

enum Provider: Decodable, Equatable {
    case named(String)
    case custom(String)

    init(from decoder: Decoder) throws {
        let value = try decoder.singleValueContainer()
        if let name = try? value.decode(String.self) {
            self = .named(name)
        } else {
            struct Custom: Decodable { let custom: String }
            self = .custom(try value.decode(Custom.self).custom)
        }
    }

    func title(_ language: Language) -> String {
        switch self {
        case .custom(let name): return name
        case .named("generic_llm"): return language.text("미확인 AI", "Unknown AI")
        case .named("claude_code"): return "Claude Code"
        case .named("lm_studio"): return "LM Studio"
        case .named("open_code"): return "OpenCode"
        case .named("omp"): return "omp"
        case .named(let name): return name.replacingOccurrences(of: "_", with: " ").capitalized
        }
    }
}

struct SpeedMeasurement: Decodable, Equatable {
    let output_tps: Double?
    let measured: Bool

    var text: String { Display.speed(measured ? output_tps : nil) ?? "—" }
}

struct UpdateInfo: Decodable, Equatable {
    let current_version: String
    let latest_version: String?
    let update_available: Bool
}

struct SystemMetrics: Decodable, Equatable {
    let cpu_percent: UInt8
    let ram_percent: UInt8
    let disk_percent: UInt8
}

// Save replaces the entire configuration. Preserve all collector settings.
struct HubConfig: Codable, Equatable {
    let bind_addr: String
    let enable_os_detector: Bool
    let enable_otlp: Bool
    let enable_momo: Bool
    let auto_check_updates: Bool
    var language: Language
    let idle_timeout_secs: UInt64
    let stale_timeout_secs: UInt64
    let env_overrides: [String: String]
}

enum Language: String, Codable {
    case ko, en

    func text(_ ko: String, _ en: String) -> String { self == .ko ? ko : en }
}

enum Display {
    static func speed(_ value: Double?) -> String? {
        guard let value, value.isFinite, value >= 0 else { return nil }
        if value < 10, value != value.rounded() { return String(format: "%.1ft/s", value) }
        return String(format: "%.0ft/s", value.rounded())
    }

    static func menuTitle(active: Int, measured: Double?) -> String {
        guard active > 0 else { return "" }
        return "AI \(active)" + (speed(measured).map { " · \($0)" } ?? "")
    }
}
