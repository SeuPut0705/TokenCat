import SwiftUI

struct PetStageCard: View {
    let pet: Pet
    let motion: Motion
    let language: Language
    let working: Int
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var activity: String {
        switch motion {
        case .walk, .run: return language.text("AI \(working)개 작업 중", "\(working) working")
        case .sleep: return language.text("새 세션을 기다려요", "Waiting for a session")
        case .idle: return language.text("잠시 쉬고 있어요", "Taking a break")
        case .alert: return language.text("세션을 확인해 주세요", "Check your sessions")
        }
    }

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text(pet.title(language)).font(.system(.title3, design: .rounded, weight: .bold))
                Text(activity).font(.callout).foregroundStyle(.secondary)
            }
            Spacer()
            ZStack(alignment: .bottom) {
                Ellipse().fill(.primary.opacity(0.1)).frame(width: 68, height: 6)
                TimelineView(.animation(minimumInterval: motion.interval, paused: reduceMotion)) { time in
                    let frame = reduceMotion ? 0 : Int(time.date.timeIntervalSince1970 / motion.interval)
                    Image(nsImage: PetSprites.image(pet, motion, frame: frame))
                        .resizable().interpolation(.none)
                        .frame(width: 90, height: 54)
                }
                .frame(width: 90, height: 54)
            }
            .accessibilityHidden(true)
        }
        .padding(.horizontal, 18).padding(.vertical, 10)
        .background(LinearGradient(colors: [.mint.opacity(0.2), .cyan.opacity(0.08)],
                                   startPoint: .topLeading, endPoint: .bottomTrailing),
                    in: RoundedRectangle(cornerRadius: 14))
    }
}

struct MetricStrip: View {
    let snapshot: HubSnapshot?
    let language: Language

    var body: some View {
        PillContainer {
            HStack(spacing: 8) {
                metric(language.text("활성 AI", "Active AI"), snapshot.map { String($0.active_session_count) })
                Divider()
                metric(language.text("오늘 토큰", "Today’s tokens"),
                       snapshot?.total_tokens_today.formatted(.number.notation(.compactName)),
                       detail: snapshot?.total_cost_usd_today.map { String(format: "$%.2f", $0) } ?? "—")
                Divider()
                metric(language.text("실측 속도", "Speed"), Display.speed(snapshot?.aggregate_measured_tps))
            }
            .frame(height: 51)
        }
    }

    private func metric(_ label: String, _ value: String?, detail: String? = nil) -> some View {
        VStack(spacing: 2) {
            Text(label).font(.caption).foregroundStyle(.secondary)
            Text(value ?? "—").font(.system(.headline, design: .rounded)).monospacedDigit()
            if let detail { Text(detail).font(.caption2).foregroundStyle(.secondary) }
        }
        .frame(maxWidth: .infinity)
        .lineLimit(1).minimumScaleFactor(0.8)
    }
}

struct SessionRow: View {
    let session: SessionRecord
    let language: Language

    private var status: (text: String, color: Color) {
        switch session.state {
        case "thinking": return (language.text("생각 중", "Thinking"), .purple)
        case "working": return (language.text("작업 중", "Working"), .green)
        case "waiting": return (language.text("응답 대기", "Waiting"), .orange)
        case "error": return (language.text("오류", "Error"), .red)
        default: return (language.text("대기 중", "Idle"), .secondary)
        }
    }

    var body: some View {
        HStack(spacing: 9) {
            Circle().fill(status.color).frame(width: 7, height: 7)
            VStack(alignment: .leading, spacing: 3) {
                Text(session.provider.title(language)).fontWeight(.semibold)
                Text(session.label.isEmpty ? (session.model ?? "") : session.label)
                    .font(.caption).foregroundStyle(.secondary).truncationMode(.middle)
            }
            Spacer(minLength: 4)
            VStack(alignment: .trailing, spacing: 3) {
                Text(session.speed.text).monospacedDigit()
                Text(status.text).font(.caption).foregroundStyle(.secondary)
            }
            .fixedSize()
        }
        .lineLimit(1)
        .padding(.vertical, 6).padding(.horizontal, 3)
        .accessibilityElement(children: .combine)
    }
}
