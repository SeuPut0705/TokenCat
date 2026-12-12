import SwiftUI

enum SparkSource {
    case speed(measured: Double?, working: Int)
    case tokens(UInt64)
    case cpu(UInt8)
    case ram(UInt8)
    case row(state: String, speed: SpeedMeasurement)

    private var speedFraction: Double {
        guard case let .speed(measured, _) = self else { return 0 }
        return min(250, max(0, measured ?? 0)) / 250
    }

    var count: Int {
        switch self {
        case let .speed(_, working):
            guard speedFraction > 0 else { return working > 0 ? 3 : 0 }
            return 5 + Int(speedFraction * 12)
        case let .tokens(total):
            return total == 0 ? 0 : min(16, 2 + Int(2 * log10(Double(total))))
        case let .cpu(percent), let .ram(percent):
            return percent == 0 ? 0 : 1 + Int(min(100, percent)) * 6 / 100
        case let .row(state, speed):
            guard state == "working" else { return 0 }
            let rate = speed.measured ? min(250, max(0, speed.output_tps ?? 0)) : 0
            return rate > 0 ? 3 + Int(rate / 40) : 2
        }
    }

    var cyclesPerSecond: Double {
        switch self {
        case .speed: return 0.65 + 1.45 * speedFraction
        case .tokens: return 0.48
        case let .cpu(percent): return 0.85 + Double(min(100, percent)) / 100
        case .ram: return 0.42
        case .row: return 0.72
        }
    }

    var streakLength: CGFloat {
        guard case .speed = self else { return 0 }
        return 0.1 + 0.3 * CGFloat(speedFraction)
    }

    var colors: [Color] {
        let kit = DesignTokens.shared
        switch self {
        case .speed, .row: return [kit.emerald, kit.cyan]
        case .tokens: return [kit.gold, kit.amber]
        case .cpu: return [.orange, kit.error]
        case .ram: return [kit.violet, kit.indigo]
        }
    }

    // Metric canvases end above their labels. Rows use only the trailing gutter.
    func position(_ index: Int, progress: CGFloat, in size: CGSize) -> CGPoint {
        let lane = CGFloat(index * 7 % 17) / 16
        let x: CGFloat
        let y: CGFloat
        switch self {
        case .speed:
            x = 0.48 + lane * 0.43 - progress * (0.2 + lane * 0.18)
            y = 1 - progress
        case .tokens:
            x = 0.2 + lane * 0.6 + (lane - 0.5) * progress * 0.3
            y = 1 - progress
        case .cpu:
            x = 0.12 + lane * 0.76 + 0.06 * sin(progress * 7 + CGFloat(index))
            y = 1 - progress * progress
        case .ram:
            x = 0.12 + lane * 0.76 + 0.1 * sin(progress * .pi + CGFloat(index))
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
    @State private var origin = Date()
    @State private var cycles = 0.0

    var body: some View {
        let count = source.count
        let rate = source.cyclesPerSecond
        if !reduceMotion && count > 0 {
            TimelineView(.animation(minimumInterval: 1.0 / 24)) { tick in
                let elapsed = cycles + max(0, tick.date.timeIntervalSince(origin)) * rate
                Canvas { context, size in
                    guard size.width >= 3, size.height >= 3 else { return }
                    let colors = source.colors
                    for i in 0..<count {
                        let age = elapsed * (1 + Double(i % 4) * 0.08) + phase + Double(i) * 0.618
                        let t = CGFloat(age.truncatingRemainder(dividingBy: 1))
                        let point = source.position(i, progress: t, in: size)
                        let color = colors[i % colors.count].opacity(0.75 * sin(Double(t) * .pi))
                        if case .speed = source, i % 3 == 0, t > 0 {
                            let tail = source.position(i, progress: max(0, t - source.streakLength), in: size)
                            var path = Path()
                            path.move(to: tail)
                            path.addLine(to: point)
                            context.stroke(path, with: .linearGradient(
                                Gradient(colors: [.clear, color.opacity(0.55)]),
                                startPoint: tail, endPoint: point), lineWidth: 1)
                        }
                        let rect = CGRect(x: point.x, y: point.y, width: 3, height: 3)
                        switch source {
                        case .tokens:
                            var star = Path()
                            star.addRect(rect.insetBy(dx: 1, dy: 0))
                            star.addRect(rect.insetBy(dx: 0, dy: 1))
                            context.fill(star, with: .color(color))
                        case .ram:
                            context.stroke(Path(ellipseIn: rect.insetBy(dx: 0.5, dy: 0.5)),
                                           with: .color(color), lineWidth: 1)
                        case .cpu:
                            context.fill(Path(CGRect(x: point.x, y: point.y, width: 1, height: 3)),
                                         with: .color(color))
                        case .speed, .row:
                            let side: CGFloat = i % 4 == 0 ? 3 : 2
                            context.fill(Path(CGRect(x: point.x, y: point.y, width: side, height: side)),
                                         with: .color(color))
                        }
                    }
                }
            }
            .onChange(of: rate) { [rate] _ in
                // Carry forward the previous tempo so live samples never reset the flight.
                let now = Date()
                cycles += max(0, now.timeIntervalSince(origin)) * rate
                origin = now
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
}
