import Foundation

enum KitResources {
    static func data(_ name: String, in bundle: Bundle = .main) -> Data? {
        guard let url = bundle.url(forResource: name, withExtension: "json", subdirectory: "kit") else {
            return nil
        }
        return try? Data(contentsOf: url)
    }

    static func rgb(_ hex: String?) -> UInt32? {
        guard let hex else { return nil }
        let digits = hex.hasPrefix("#") ? hex.dropFirst() : hex[...]
        guard digits.count == 6 else { return nil }
        return UInt32(digits, radix: 16)
    }
}
