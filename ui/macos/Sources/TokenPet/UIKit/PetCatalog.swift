import Foundation

struct PetCatalog {
    static let shared = PetCatalog(data: KitResources.data("pets"))

    private struct File: Decodable {
        let width: Int
        let height: Int
        let pets: [Entry]
    }

    private struct Entry: Decodable {
        let id: String
        let name: [String: String]
        let description: [String: String]
        let palette: [String: String]
        let frames: [String: [[String]]]
    }

    private let entries: [Pet: Entry]

    init(data: Data?) {
        var result: [Pet: Entry] = [:]
        if let data, let file = try? JSONDecoder().decode(File.self, from: data),
           file.width == PetSprites.width, file.height == PetSprites.height {
            for entry in file.pets {
                if let pet = Pet(rawValue: entry.id) { result[pet] = entry }
            }
        }
        entries = result
    }

    func title(_ pet: Pet, _ language: Language) -> String {
        entries[pet]?.name[language.rawValue] ?? pet.defaultName(language)
    }

    func detail(_ pet: Pet, _ language: Language) -> String {
        entries[pet]?.description[language.rawValue] ?? title(pet, language)
    }

    func grid(_ pet: Pet, _ motion: Motion, frame: Int) -> [UInt32] {
        let index = frame % PetSprites.frames
        guard let entry = entries[pet], let frames = entry.frames[motion.rawValue],
              frames.count == PetSprites.frames, let pixels = Self.pixels(frames[index], palette: entry.palette)
        else { return PetSprites.fallback(pet, motion, frame: index) }
        return pixels
    }

    // A malformed frame never reaches CGImage. Decode on first use, then PetSprites caches the image.
    private static func pixels(_ rows: [String], palette: [String: String]) -> [UInt32]? {
        guard rows.count == PetSprites.height else { return nil }
        var colors: [UInt8: UInt32] = [46: 0] // '.' is transparent.
        for (symbol, hex) in palette {
            guard symbol.utf8.count == 1, let byte = symbol.utf8.first, byte != 46,
                  let rgb = KitResources.rgb(hex) else { return nil }
            colors[byte] = (rgb << 8) | 0xFF
        }
        var result: [UInt32] = []
        result.reserveCapacity(PetSprites.height * PetSprites.width)
        for row in rows {
            guard row.utf8.count == PetSprites.width else { return nil }
            for symbol in row.utf8 {
                guard let color = colors[symbol] else { return nil }
                result.append(color)
            }
        }
        return result.contains(where: { $0 != 0 }) ? result : nil
    }
}
