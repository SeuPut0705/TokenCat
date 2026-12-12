import SwiftUI

// Short-lived view state. A new tap adds its own burst without restarting earlier particles.
struct PetReaction {
    static let duration = 0.8
    private(set) var taps: [Date] = []
    var active: Bool { !taps.isEmpty }

    mutating func tap(at date: Date) {
        taps.removeAll { date.timeIntervalSince($0) >= Self.duration }
        if taps.count == 8 { taps.removeFirst() }
        taps.append(date)
    }

    func frame(at date: Date) -> Int {
        guard let last = taps.last else { return 0 }
        let elapsed = max(0, date.timeIntervalSince(last))
        return min(PetSprites.frames - 1, Int(elapsed / Self.duration * Double(PetSprites.frames)))
    }

    func lift(at date: Date) -> CGFloat {
        var height = 0.0
        for tap in taps {
            let elapsed = date.timeIntervalSince(tap)
            guard elapsed >= 0, elapsed < 0.48 else { continue }
            // Ballistic hop and a smaller rebound after landing.
            let rebound = elapsed >= 0.32
            let t = rebound ? (elapsed - 0.32) / 0.16 : elapsed / 0.32
            height += (rebound ? 3.0 : 10.0) * 4 * t * (1 - t)
        }
        return CGFloat(min(10, height).rounded())
    }

    func draw(in context: inout GraphicsContext, size: CGSize, at date: Date, reduced: Bool) {
        let kit = DesignTokens.shared
        let center = Double(size.width) - 64
        if reduced {
            heart(&context, x: CGFloat(center - 53), y: 18, pixel: 2, color: kit.heart)
            return
        }
        for tap in taps {
            let t = date.timeIntervalSince(tap) / Self.duration
            guard t >= 0, t < 1 else { continue }
            let seed = Int(tap.timeIntervalSinceReferenceDate * 1000) % 97
            let opacity = min(1, (1 - t) * 3)
            for index in 0..<10 {
                let left = index.isMultiple(of: 2)
                let variation = Double((seed + index * 13) % 11)
                let spread = (left ? 13.0 : 6.0) + Double(index / 2) * (left ? 9.0 : 2.0)
                let distance = 28 + variation + spread * (2 - t) * t
                let x = CGFloat(center + (left ? -distance : distance)).rounded()
                let y = CGFloat(45 + variation - (80 + variation) * t + 45 * t * t).rounded()
                if index % 3 == 0 {
                    heart(&context, x: x, y: y, pixel: index < 4 ? 2 : 1, color: kit.heart.opacity(opacity))
                } else {
                    let radius = CGFloat(2 + index % 3)
                    var path = Path()
                    path.addRect(CGRect(x: x - radius, y: y - 1, width: radius * 2, height: 2))
                    path.addRect(CGRect(x: x - 1, y: y - radius, width: 2, height: radius * 2))
                    context.fill(path, with: .color(kit.gold.opacity(opacity)))
                }
            }
        }
    }

    private func heart(_ context: inout GraphicsContext, x: CGFloat, y: CGFloat,
                       pixel: CGFloat, color: Color) {
        var path = Path()
        for (row, start, length) in [(0, 1, 2), (0, 4, 2), (1, 0, 7), (2, 0, 7),
                                     (3, 1, 5), (4, 2, 3), (5, 3, 1)] {
            path.addRect(CGRect(x: x + CGFloat(start - 3) * pixel, y: y + CGFloat(row - 3) * pixel,
                                width: CGFloat(length) * pixel, height: pixel))
        }
        context.fill(path, with: .color(color))
    }
}
