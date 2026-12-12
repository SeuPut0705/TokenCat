import SwiftUI

enum SparkSource {
    case speed(measured: Double?, working: Int)
    case row(state: String, speed: SpeedMeasurement)

    var count: Int {
        switch self {
        case let .speed(measured, working):
            let rate = min(250, max(0, measured ?? 0))
            guard rate > 0 else { return working > 0 ? 3 : 0 }
            return 5 + Int(rate / 20)
        case let .row(state, speed):
            guard state == "working" else { return 0 }
            let rate = speed.measured ? min(250, max(0, speed.output_tps ?? 0)) : 0
            return rate > 0 ? 3 + Int(rate / 40) : 2
        }
    }

    // The card canvas ends at the metric label. The row canvas occupies only
    // the trailing gutter, so even the longest localized status stays clear.
    func position(_ index: Int, progress: CGFloat, in size: CGSize) -> CGPoint {
        let lane = CGFloat(index * 7 % 17) / 16
        let x: CGFloat
        let y: CGFloat
        switch self {
        case .speed:
            x = 0.48 + lane * 0.43 - progress * (0.2 + lane * 0.18)
            y = 1 - progress
        case .row:
            x = 0.55 + lane * 0.45 - progress * 0.5
            y = 0.65 + lane * 0.35 - progress * 0.65
        }
        return CGPoint(x: ((size.width - 3) * x).rounded(),
                       y: ((size.height - 3) * y).rounded())
    }
}

struct SourceSparks: View {
    let source: SparkSource
    var phase = 0.0
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let count = source.count
        if !reduceMotion && count > 0 {
            TimelineView(.animation(minimumInterval: 1.0 / 24)) { tick in
                Canvas { context, size in
                    guard size.width >= 3, size.height >= 3 else { return }
                    let kit = DesignTokens.shared
                    let colors = [kit.emerald, kit.cyan, kit.gold]
                    let seconds = tick.date.timeIntervalSinceReferenceDate
                    for i in 0..<count {
                        let elapsed = seconds * (0.65 + Double(i % 4) * 0.11)
                        let t = CGFloat((elapsed + phase + Double(i) * 0.618).truncatingRemainder(dividingBy: 1))
                        let point = source.position(i, progress: t, in: size)
                        let color = colors[i % colors.count].opacity(0.75 * sin(Double(t) * .pi))
                        if case .speed = source, i % 3 == 0 {
                            let tail = source.position(i, progress: max(0, t - 0.24), in: size)
                            var path = Path()
                            path.move(to: tail)
                            path.addLine(to: point)
                            context.stroke(path, with: .linearGradient(
                                Gradient(colors: [.clear, color.opacity(0.55)]),
                                startPoint: tail, endPoint: point), lineWidth: 1)
                        }
                        let side: CGFloat = i % 4 == 0 ? 3 : 2
                        context.fill(Path(CGRect(x: point.x, y: point.y, width: side, height: side)),
                                     with: .color(color))
                    }
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
}
