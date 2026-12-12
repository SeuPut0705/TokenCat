import SwiftUI

struct MetricStrip: View {
    let snapshot: HubSnapshot?
    let language: Language
    private let kit = DesignTokens.shared

    var body: some View {
        SectionCard {
            HStack(spacing: kit.sm) {
                metric(.active, "sparkles", snapshot.map { String($0.active_session_count) })
                Divider()
                metric(.today, "square.stack.3d.up.fill",
                       snapshot?.total_tokens_today.formatted(.number.notation(.compactName)),
                       cost: snapshot?.total_cost_usd_today.map { language.format(.cost, String(format: "$%.2f", $0)) } ?? language[.missing])
                    .overlay(alignment: .top) {
                        SourceSparks(source: .tokens(snapshot?.total_tokens_today ?? 0))
                            .frame(height: 2 * kit.md)
                            .offset(y: -2 * kit.md)
                    }
                Divider()
                metric(.speed, "bolt.fill", Display.speed(snapshot?.aggregate_measured_tps))
                    .overlay(alignment: .top) {
                        SourceSparks(source: .speed(measured: snapshot?.aggregate_measured_tps,
                                                    working: snapshot?.working_session_count ?? 0))
                            .frame(height: 38)
                            .offset(y: -38)
                    }
            }
            .frame(height: 45)
        }
    }

    private func metric(_ key: CopyKey, _ icon: String, _ value: String?, cost: String? = nil) -> some View {
        VStack(spacing: 1) {
            Label(language[key], systemImage: icon).labelStyle(.titleAndIcon)
                .font(kit.caption).foregroundStyle(kit.secondary)
            Text(value ?? language[.missing]).font(kit.heading).monospacedDigit()
            if let cost { Text(cost).font(kit.caption).foregroundStyle(kit.secondary) }
        }
        .frame(maxWidth: .infinity)
        .lineLimit(1).minimumScaleFactor(0.75)
    }
}

struct LiveSessions: View {
    let snapshot: HubSnapshot?
    let language: Language
    private let kit = DesignTokens.shared

    var body: some View {
        let sessions = snapshot?.sessions.filter { $0.state != "done" } ?? []
        VStack(alignment: .leading, spacing: kit.sm) {
            Text(language[.sessions]).font(kit.heading)
            if sessions.isEmpty {
                Label(language[.empty], systemImage: "moon.zzz")
                    .foregroundStyle(kit.secondary)
                    .frame(maxWidth: .infinity).padding(.vertical, kit.lg)
            } else {
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(sessions) { session in
                            SessionRow(session: session, language: language)
                                .frame(height: kit.rowHeight)
                                .overlay(alignment: .bottom) {
                                    if session.id != sessions.last?.id { Divider() }
                                }
                        }
                    }
                }
                .frame(height: CGFloat(min(sessions.count, 5)) * kit.rowHeight)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct SessionRow: View {
    let session: SessionRecord
    let language: Language
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let kit = DesignTokens.shared

    private var status: (key: CopyKey, color: Color, busy: Bool) {
        switch session.state {
        case "thinking": return (.thinking, kit.violet, true)
        case "working": return (.working, kit.emerald, true)
        case "waiting": return (.waiting, kit.gold, false)
        case "error": return (.error, kit.error, false)
        default: return (.idle, kit.secondary, false)
        }
    }

    var body: some View {
        HStack(spacing: kit.md) {
            Image(systemName: session.provider.symbol)
                .foregroundStyle(kit.iconInk)
                .frame(width: 24, height: 24)
                .background(session.provider.badge, in: RoundedRectangle(cornerRadius: kit.smallRadius))
                .overlay(alignment: .bottomTrailing) {
                    TimelineView(.animation(minimumInterval: 1.0 / 24, paused: reduceMotion || !status.busy)) { tick in
                        let alpha = 0.72 + 0.28 * sin(tick.date.timeIntervalSinceReferenceDate * 4)
                        Circle().fill(status.color)
                            .opacity(status.busy && !reduceMotion ? alpha : 1)
                            .frame(width: 7, height: 7)
                    }
                    .accessibilityHidden(true)
                }
            VStack(alignment: .leading, spacing: 1) {
                Text(session.provider.title(language)).font(kit.body.weight(.semibold))
                Text(session.label.isEmpty ? (session.model ?? "") : session.label)
                    .font(kit.caption).foregroundStyle(kit.secondary).truncationMode(.middle)
            }
            Spacer(minLength: kit.sm)
            VStack(alignment: .trailing, spacing: 1) {
                Text(session.speed.text).monospacedDigit()
                Text(language[status.key]).font(kit.caption).foregroundStyle(kit.secondary)
            }
            .fixedSize()
        }
        .lineLimit(1)
        .padding(.leading, kit.sm)
        .padding(.trailing, 10)
        .overlay(alignment: .trailing) {
            SourceSparks(source: .row(state: session.state, speed: session.speed),
                         phase: Double(session.id.hashValue & 255) / 256)
                .frame(width: 9)
        }
        .accessibilityElement(children: .combine)
    }
}

private extension Provider {
    var badge: Color {
        let palette = DesignTokens.shared
        switch self {
        case .named("claude_code"): return palette.claude
        case .named("codex"): return palette.codex
        case .named("antigravity"): return palette.antigravity
        case .named("momo"): return palette.momo
        default: return palette.neutral
        }
    }

    var symbol: String {
        switch self {
        case .named("claude_code"): return "asterisk"
        case .named("codex"): return "terminal"
        case .named("antigravity"): return "paperplane.fill"
        case .named("momo"): return "bubble.left.and.bubble.right.fill"
        case .named("generic_llm"): return "network"
        case .named("ollama"), .named("lm_studio"): return "desktopcomputer"
        default: return "sparkles"
        }
    }
}
