import AppKit

enum Pet: String, CaseIterable {
    case snow, cheese, tuxedo, calico, shiba, fox

    func title(_ language: Language) -> String {
        PetCatalog.shared.title(self, language)
    }

    func defaultName(_ language: Language) -> String {
        switch self {
        case .snow: return language == .ko ? "스노우" : "Snow"
        case .cheese: return language == .ko ? "치즈" : "Cheese"
        case .tuxedo: return language == .ko ? "턱시도" : "Tuxedo"
        case .calico: return language == .ko ? "삼색이" : "Calico"
        case .shiba: return language == .ko ? "시바" : "Shiba"
        case .fox: return language == .ko ? "여우" : "Fox"
        }
    }

    // Base coat, shadow, marking.
    fileprivate var palette: (UInt32, UInt32, UInt32) {
        switch self {
        case .snow: return (0xFFFDF7, 0xCCD7E7, 0xE6EDF8)
        case .cheese: return (0xFFBC53, 0xDA8532, 0xC77427)
        case .tuxedo: return (0x454459, 0x302E41, 0xFAF8ED)
        case .calico: return (0xFFF9EA, 0xE4CAB9, 0xF39941)
        case .shiba: return (0xE99B50, 0xBF6D35, 0xFFF0D3)
        case .fox: return (0xF26B35, 0xBC4426, 0x392F40)
        }
    }
}

enum Motion: String, CaseIterable {
    case idle, waiting, alert, happy
    case walk = "working"
    case run = "hyper"
    case sleep = "sleeping"

    init(mood: String) {
        switch mood {
        case "hyper": self = .run
        case "working": self = .walk
        case "sleeping": self = .sleep
        case "waiting": self = .waiting
        case "alert": self = .alert
        default: self = .idle
        }
    }

    var interval: TimeInterval {
        switch self {
        case .run: return 0.085
        case .walk: return 0.14
        case .idle: return 0.42
        case .sleep: return 0.65
        case .waiting, .alert: return 0.2
        case .happy: return 0.09
        }
    }
}

enum PetSprites {
    static let width = 32
    static let height = 22
    static let frames = 8

    // Pixels are packed 0xRRGGBBAA. Draw at integer coordinates with a one-pixel silhouette.
    static func grid(_ pet: Pet, _ motion: Motion, frame: Int) -> [UInt32] {
        PetCatalog.shared.grid(pet, motion, frame: frame)
    }

    static func fallback(_ pet: Pet, _ motion: Motion, frame: Int) -> [UInt32] {
        var pixels = [UInt32](repeating: 0, count: width * height)
        let (fur, shade, mark) = pet.palette
        let ink: UInt32 = 0x252237
        let white: UInt32 = 0xFFFAED
        let blush: UInt32 = 0xFD8F90
        let i = frame % frames
        let moving = motion == .walk || motion == .run
        let sleeping = motion == .sleep
        let jump = (motion == .alert || motion == .happy) && (i == 1 || i == 2)
        let bob = moving && i % 4 == 2 ? -1 : 0
        let breath = i >= 3 && i <= 5 ? 1 : 0
        let y = sleeping ? 3 : (jump ? -1 : bob)
        let head = y + (sleeping ? 1 : (motion == .idle ? breath : 0))

        func line(_ x: Int, _ row: Int, _ length: Int, _ color: UInt32) {
            assert(x > 0 && x + length < width && row > 0 && row < height - 1)
            for column in x..<(x + length) {
                pixels[(row + 2) * width + column + 1] = (color << 8) | 0xFF
            }
        }

        // Curled Shiba tail, brush with a white tip for the fox, taper for cats.
        let lift = [0, 1, 1, 2, 2, 1, 1, 0][i]
        if sleeping {
            line(4, 12 + breath, 4, fur)
            line(3, 13 + breath, 7, fur)
            line(3, 14 + breath, 3, pet == .fox ? white : shade)
        } else {
            let tail = 6 + y - lift
            for row in tail...(10 + y) {
                let x = min(6, 2 + (row - tail) / 2)
                let wide = pet == .fox || pet == .shiba
                line(x, row, wide ? 5 : 3, pet == .fox && row < tail + 2 ? white : fur)
            }
            if pet == .shiba {
                line(4, tail - 1, 4, fur)
                line(7, tail, 2, white)
                line(8, tail + 1, 1, white)
            } else if pet == .cheese || pet == .calico {
                line(2, tail + 1, 3, mark)
            }
            line(6, 10 + y, 3, fur)
        }

        // Four independent paws. Diagonal pairs share phase, and lift on the return stroke.
        for (leg, x) in [8, 12, 17, 21].enumerated() {
            let phase = (i + (leg == 0 || leg == 3 ? 0 : 4)) % frames
            let stride = motion == .run ? 2 : 1
            let dx = moving ? [0, 1, 1, 1, 0, -1, -1, -1][phase] * stride : 0
            let up = moving ? [0, 1, 2, 1, 0, 0, 0, 0][phase] : 0
            let foot = 16 - up - (jump ? 1 : 0)
            let legColor = leg == 0 || leg == 2 ? shade : fur
            for row in (12 + y)...foot {
                let offset = row < foot - 1 ? dx / 2 : dx
                line(x + offset, row, 2, legColor)
            }
            line(x + dx, foot, 2, pet == .fox ? mark : (pet == .tuxedo ? white : legColor))
        }

        let back = 7 + y + (!moving && !jump ? breath : 0)
        line(9, back, 11, fur)
        for row in (back + 1)...(12 + y) { line(7, row, 15, fur) }
        line(8, 13 + y, 13, shade)
        if pet == .cheese || pet == .calico {
            line(10, back, 2, mark)
            line(10, back + 1, 2, mark)
            line(11, back + 2, 1, mark)
            line(14, back + 1, 2, pet == .calico ? ink : mark)
            line(14, back + 2, 2, pet == .calico ? ink : mark)
        }
        if pet == .tuxedo || pet == .shiba || pet == .fox {
            line(16, 12 + y, 6, white)
            line(16, 13 + y, 5, white)
        }

        for side in [0, 1] {
            let ear = side == 0 ? 16 : 25
            let dir = side == 0 ? 1 : -1
            for row in 0...3 {
                let x = min(ear, ear + dir * row)
                let color = pet == .fox && row < 2 ? mark : fur
                line(x, 2 + head + row, row + 1, color)
            }
            line(ear + dir, 5 + head, 1, blush)
        }
        line(17, 5 + head, 8, fur)
        for row in 6...10 { line(15, row + head, 12, fur) }
        line(16, 11 + head, 10, fur)
        line(18, 12 + head, 6, white)
        if pet == .calico || pet == .cheese {
            line(16, 5 + head, 4, mark)
            line(15, 6 + head, 4, mark)
            line(23, 6 + head, 3, pet == .calico ? ink : mark)
        }
        let eyes = pet == .tuxedo ? white : ink
        for x in [19, 24] {
            if motion == .happy {
                line(x - 1, 8 + head, 2, eyes)
                line(x - 2, 9 + head, 1, eyes)
                line(x + 1, 9 + head, 1, eyes)
            } else if sleeping || (motion == .idle && i == 6) {
                line(x - 1, 9 + head, 2, eyes)
            } else {
                line(x, 8 + head, 1, eyes)
                line(x, 9 + head, 1, eyes)
            }
            if pet == .shiba { line(x - 1, 7 + head, 2, white) }
        }
        line(17, 10 + head, 2, blush)
        line(25, 10 + head, 1, blush)
        line(20, 11 + head, pet == .fox || pet == .shiba ? 8 : 5, white)
        line(pet == .fox || pet == .shiba ? 27 : 22, 10 + head, 1, ink)
        if (motion == .alert || motion == .waiting) && i < 5 {
            for row in 1...3 { line(12, row, 1, 0xFFB330) }
            line(12, 5, 1, 0xFFB330)
        }

        let fill = pixels
        for index in fill.indices where fill[index] != 0 {
            for neighbor in [index - 1, index + 1, index - width, index + width] {
                if fill[neighbor] == 0 { pixels[neighbor] = (ink << 8) | 0xFF }
            }
        }
        return pixels
    }

    @MainActor private static var cache: [String: NSImage] = [:]

    @MainActor static func image(_ pet: Pet, _ motion: Motion, frame: Int) -> NSImage {
        let index = frame % frames
        let key = "\(pet.rawValue)-\(motion.rawValue)-\(index)"
        if let image = cache[key] { return image }
        let pixels = grid(pet, motion, frame: index).map { $0.bigEndian }
        let data = pixels.withUnsafeBytes { Data($0) }
        let cg = CGImage(
            width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
            bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
            provider: CGDataProvider(data: data as CFData)!, decode: nil,
            shouldInterpolate: false, intent: .defaultIntent
        )!
        let image = NSImage(cgImage: cg, size: NSSize(width: CGFloat(width), height: CGFloat(height)))
        cache[key] = image
        return image
    }
}
