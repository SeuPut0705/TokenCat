import SwiftUI

// Visual intensity only. Numeric speed is always rendered from the measured field.
struct StageActivity: Equatable {
    enum Level { case rest, work, flow, turbo }
    let level: Level
    let motion: Motion
    let working: Int
    let particles: Int
    let streaks: Int
    let velocity: Double
    let frameRate: Double

    init(mood: String, measured: Double?, working: Int) {
        self.working = working
        let speed = min(250, max(0, measured ?? 0))
        let load = min(8, max(0, working))
        let base = Motion(mood: mood)
        if base == .run || speed >= 100 || working >= 3 {
            level = .turbo
            motion = .run
            particles = 24 + load + Int(speed / 25)
            streaks = 9 + load + Int(speed / 50)
            velocity = 2.1 + speed / 220 + Double(load) * 0.08
            frameRate = 15 + speed / 50 + Double(load) * 0.5
        } else if speed >= 40 {
            level = .flow
            motion = .run
            particles = 10 + load + Int(speed / 12)
            streaks = 2 + load + Int(speed / 30)
            velocity = 0.9 + speed / 110 + Double(load) * 0.06
            frameRate = 9 + speed / 20 + Double(load) * 0.4
        } else if base == .walk || working > 0 {
            level = .work
            motion = .walk
            particles = 2 + load * 2 + Int(speed / 10)
            streaks = 0
            velocity = 0.4 + speed / 80 + Double(load) * 0.12
            frameRate = 5 + speed / 15 + Double(load) * 0.5
        } else {
            level = .rest
            motion = base
            particles = base == .sleep ? 8 : 0
            streaks = 0
            velocity = 0.18
            frameRate = 1 / base.interval
        }
    }
}

// Integrate tempo changes at the snapshot boundary, so a new sample never
// multiplies the entire lifetime of the popover by the new speed.
struct StageClock {
    var origin: Date
    var frames = 0.0
    var distance = 0.0

    func position(at date: Date, activity: StageActivity) -> StageClock {
        let seconds = max(0, date.timeIntervalSince(origin))
        return StageClock(origin: date, frames: frames + seconds * activity.frameRate,
                          distance: distance + seconds * activity.velocity)
    }
}

struct PetStageCard: View {
    let pet: Pet
    let activity: StageActivity
    let language: Language
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var clock = StageClock(origin: Date())
    @State private var reaction = PetReaction()

    var body: some View {
        let tokens = DesignTokens.shared
        let accent = tokens.stageColor(activity.level)
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: tokens.sm) {
                Label(pet.title(language), systemImage: reaction.active ? "heart.fill" : activity.symbol)
                    .font(tokens.title).foregroundStyle(tokens.text)
                Text(reaction.active ? language[.happy] : language.activity(activity)).font(tokens.caption)
                    .foregroundStyle(tokens.secondary).lineLimit(1).minimumScaleFactor(0.78)
            }
            .padding(.leading, tokens.lg)
            Spacer(minLength: 0)
            stage
        }
        .background(LinearGradient(colors: [tokens.surface, accent.opacity(0.16)],
                                   startPoint: .leading, endPoint: .trailing))
        .clipShape(RoundedRectangle(cornerRadius: tokens.radius))
        .overlay(RoundedRectangle(cornerRadius: tokens.radius).strokeBorder(tokens.border))
    }

    private var stage: some View {
        let slow = activity.level == .rest && !reaction.active
        let action = language.format(.petAction, pet.title(language))
        return TimelineView(.animation(minimumInterval: slow ? 1.0 / 12 : 1.0 / 60,
                                       paused: reduceMotion)) { tick in
            let position = clock.position(at: tick.date, activity: activity)
            let motion = reaction.active ? Motion.happy : activity.motion
            let frame = reaction.active ? reaction.frame(at: tick.date) : Int(position.frames)
            ZStack(alignment: .trailing) {
                Canvas { context, size in
                    drawEffects(in: &context, size: size, phase: position.distance, tokens: DesignTokens.shared)
                }
                Button {
                    reaction.tap(at: Date())
                } label: {
                    Image(nsImage: PetSprites.image(pet, motion, frame: reduceMotion ? 0 : frame))
                        .resizable().interpolation(.none)
                        .frame(width: 96, height: 66)
                        .offset(y: 4 - (reduceMotion ? 0 : reaction.lift(at: tick.date)))
                        .frame(width: 96, height: 78)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(action)
                .help(action)
                .padding(.trailing, 16)
                if reaction.active {
                    Canvas { context, size in
                        reaction.draw(in: &context, size: size, at: tick.date, reduced: reduceMotion)
                    }
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                }
            }
        }
        .frame(width: 174, height: 78)
        .onChange(of: activity) { [activity] _ in
            clock = clock.position(at: Date(), activity: activity)
        }
        .task(id: reaction.taps.last) {
            guard reaction.active else { return }
            // SwiftUI cancels the old expiry on a repeat click or when the stage disappears.
            do { try await Task.sleep(for: .seconds(PetReaction.duration)) } catch { return }
            guard !Task.isCancelled else { return }
            reaction = PetReaction()
        }
    }

    // Stable seeds keep the same particles in flight between snapshots.
    private func drawEffects(in context: inout GraphicsContext, size: CGSize,
                             phase: Double, tokens: DesignTokens) {
        let x = Double(size.width) - 64
        let floorY = Double(size.height) - 7
        context.fill(Path(ellipseIn: CGRect(x: x - 34, y: floorY, width: 68, height: 5)),
                     with: .color(tokens.text.opacity(0.12)))
        guard !reduceMotion else { return }
        if activity.motion == .sleep {
            guard !reaction.active else { return }
            for index in 0..<activity.particles {
                let star = CGPoint(x: Double((index * 47 + 11) % 166), y: Double((index * 17 + 5) % 32 + 4))
                let alpha = 0.45 + 0.3 * sin(phase * 8 + Double(index))
                sparkle(&context, at: star, radius: 2, color: tokens.violet.opacity(alpha))
            }
            for index in 0..<2 {
                let t = (phase + Double(index) * 0.5).truncatingRemainder(dividingBy: 1)
                let glyph = Text(index == 0 ? "z" : "Z").font(tokens.caption).bold()
                    .foregroundColor(tokens.secondary.opacity(sin(t * .pi)))
                context.draw(glyph, at: CGPoint(x: x + 28 + 20 * t, y: 29 - 23 * t))
            }
            return
        }

        let turbo = activity.level == .turbo
        let colors = turbo ? [tokens.gold, tokens.cyan, tokens.violet] : [tokens.cyan, tokens.emerald]
        for i in 0..<activity.streaks {
            let depth = Double(i % 3)
            let t = (phase * (0.48 + depth * 0.16) + Double(i) * 0.381).truncatingRemainder(dividingBy: 1)
            let y = Double(6 + (i * 19) % 49)
            let length = (turbo ? 28.0 : 16.0) + depth * 7
            let rect = CGRect(x: (1 - t) * x - length, y: y, width: length, height: 1 + depth * 0.35)
            let color = colors[i % colors.count].opacity(sin(.pi * t) * 0.6)
            context.fill(Path(roundedRect: rect, cornerRadius: 1),
                         with: .linearGradient(Gradient(colors: [.clear, color]),
                                               startPoint: CGPoint(x: rect.minX, y: y),
                                               endPoint: CGPoint(x: rect.maxX, y: y)))
        }
        for i in 0..<activity.particles {
            let t = (phase * (0.55 + Double(i % 5) * 0.1) + Double(i) * 0.618).truncatingRemainder(dividingBy: 1)
            let color = colors[i % colors.count].opacity(sin(.pi * t) * 0.95)
            if i % 3 == 0 {
                let dust = CGRect(x: x - 16 - t * 68, y: floorY - sin(t * .pi) * Double(5 + i % 10),
                                  width: 4 - t * 2, height: 3 - t)
                context.fill(Path(ellipseIn: dust), with: .color(color))
            } else {
                let y = Double(9 + i * 13 % 40) + 4 * sin(t * .pi * 2 + Double(i))
                let point = CGPoint(x: (x - 8) * (1 - t), y: y)
                sparkle(&context, at: point, radius: CGFloat(2 + i % 3), color: color)
            }
        }
    }

    private func sparkle(_ context: inout GraphicsContext, at point: CGPoint, radius: CGFloat, color: Color) {
        var path = Path()
        path.addRect(CGRect(x: point.x - radius, y: point.y - 0.75, width: radius * 2, height: 1.5))
        path.addRect(CGRect(x: point.x - 0.75, y: point.y - radius, width: 1.5, height: radius * 2))
        context.fill(path, with: .color(color))
    }
}

private extension StageActivity {
    var symbol: String {
        switch motion {
        case .sleep: return "moon.stars.fill"
        case .alert, .waiting: return "bell.badge.fill"
        case .happy: return "heart.fill"
        case .walk: return "sparkles"
        case .run: return "bolt.fill"
        case .idle: return "pawprint.fill"
        }
    }
}
