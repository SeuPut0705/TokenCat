import SwiftUI

struct DesignTokens {
    static let shared = DesignTokens(data: KitResources.data("tokens"))
    let popoverWidth: CGFloat = 340
    let rowHeight: CGFloat = 38
    let surface, border, text, secondary, accent, emerald, gold, error, cyan, violet: Color
    let radius, smallRadius, sm, md, lg: CGFloat
    let title, heading, body, caption: Font
    let menuFont: NSFont
    let amber, indigo, heart, claude, codex, antigravity, momo, neutral, iconInk: Color

    private struct File: Decodable {
        let light, dark: [String: String]
        let radius, spacing, typography: [String: CGFloat]
    }

    init(data: Data?) {
        let file = data.flatMap { try? JSONDecoder().decode(File.self, from: $0) }
        func color(_ key: String, _ light: UInt32, _ dark: UInt32) -> Color {
            Self.adaptive(light: KitResources.rgb(file?.light[key]) ?? light,
                          dark: KitResources.rgb(file?.dark[key]) ?? dark)
        }
        func size(_ value: CGFloat?, _ fallback: CGFloat) -> CGFloat {
            guard let value, (1...64).contains(value) else { return fallback }
            return value
        }
        surface = color("surface", 0xFAFBFE, 0x171A21)
        border = color("edge", 0xCDD4DD, 0x414650)
        text = color("primary", 0x161B29, 0xF3F5FB)
        secondary = color("secondary", 0x556379, 0xA5AFC2)
        accent = color("accent", 0x18765F, 0x73EAC4)
        emerald = color("mint", 0x007457, 0x63E6BC)
        gold = color("gold", 0xBC7213, 0xFFCE65)
        error = color("coral", 0xAE3630, 0xFF9288)
        cyan = color("cyan", 0x0084A1, 0x69DCF9)
        violet = color("violet", 0x8447CB, 0xC09BFF)
        amber = color("amber", 0x995800, 0xFFC675)
        indigo = color("indigo", 0x5044B8, 0xB8B3FF)
        heart = color("heart", 0xE53D70, 0xFF7299)
        claude = color("claude", 0xBC552F, 0xCE6C49)
        codex = color("codex", 0x3864B4, 0x4173CA)
        antigravity = color("antigravity", 0x644BC9, 0x7960D9)
        momo = color("momo", 0xAF3379, 0xBD528B)
        neutral = color("neutral", 0x62748A, 0x536073)
        iconInk = color("iconInk", 0xFFFFFF, 0xFFFFFF)

        radius = size(file?.radius["card"], 12)
        smallRadius = size(file?.radius["button"], 8)
        sm = size(file?.spacing["sm"], 4)
        md = size(file?.spacing["md"], 8)
        lg = size(file?.spacing["lg"], 12)
        title = .system(size: size(file?.typography["title"], 18), weight: .bold, design: .rounded)
        heading = .system(size: size(file?.typography["label"], 13), weight: .semibold)
        let bodySize = size(file?.typography["body"], 12)
        body = .system(size: bodySize)
        caption = .system(size: size(file?.typography["caption"], 11))
        menuFont = .monospacedDigitSystemFont(ofSize: bodySize, weight: .medium)
    }

    func transition(_ reduceMotion: Bool) -> Animation? {
        guard !reduceMotion else { return nil }
        if #available(macOS 14.0, *) { return .snappy(duration: 0.22) }
        return .spring(response: 0.25, dampingFraction: 0.88)
    }

    func stageColor(_ level: StageActivity.Level) -> Color {
        switch level {
        case .rest: return violet
        case .work: return emerald
        case .flow: return cyan
        case .turbo: return gold
        }
    }

    private static func adaptive(light: UInt32, dark: UInt32) -> Color {
        func color(_ rgb: UInt32) -> NSColor {
            NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
                    blue: CGFloat(rgb & 255) / 255, alpha: 1)
        }
        let lightColor = color(light)
        let darkColor = color(dark)
        return Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? darkColor : lightColor
        })
    }
}
