import XCTest
@testable import TokenPet

final class KitTests: XCTestCase {
    func testCatalogAndMissingKeys() {
        let strings = I18nCatalog(data: Data(#"{"ko":{"updates":"새 소식"},"en":{"workingCount":"{0} busy"}}"#.utf8))
        XCTAssertEqual(strings.string(.update, .ko), "새 소식")
        XCTAssertEqual(strings.string(.busy, .en), "{0} busy")
        XCTAssertEqual(strings.string(.quit, .en), "Quit")
        let defaults = I18nCatalog(data: Data("invalid".utf8))
        for key in CopyKey.allCases {
            XCTAssertFalse(defaults.string(key, .en).isEmpty)
            XCTAssertFalse(defaults.string(key, .ko).isEmpty)
        }
    }

    func testDesignTokens() {
        let json = """
        {"light":{"accent":"#123abc"},"dark":{"accent":"#654fed"},
         "typography":{"body":14},"spacing":{"md":6},"radius":{"card":15,"button":-1}}
        """
        let tokens = DesignTokens(data: Data(json.utf8))
        XCTAssertEqual(tokens.radius, 15)
        XCTAssertEqual(tokens.smallRadius, 8)
        XCTAssertEqual(tokens.md, 6)
        XCTAssertEqual(tokens.menuFont.pointSize, 14)
        XCTAssertEqual(DesignTokens(data: nil).popoverWidth, 340)
        XCTAssertEqual(KitResources.rgb("#123abc"), 0x123ABC)
        XCTAssertNil(KitResources.rgb("#xyzw"))
    }

    func testPetPaletteAndFrameFallback() throws {
        let pixel = "a" + String(repeating: ".", count: 31)
        let rows = Array(repeating: pixel, count: 22)
        let entry: [String: Any] = [
            "id": "snow", "name": ["ko": "눈송이"], "description": ["en": "Cat"],
            "palette": ["a": "#102030"],
            "frames": ["hyper": Array(repeating: rows, count: 8),
                       "idle": Array(repeating: ["a"], count: 8)]
        ]
        let file: [String: Any] = ["width": 32, "height": 22, "pets": [entry]]
        let pets = PetCatalog(data: try JSONSerialization.data(withJSONObject: file))
        XCTAssertEqual(pets.title(.snow, .ko), "눈송이")
        XCTAssertEqual(pets.title(.snow, .en), "Snow")
        XCTAssertEqual(pets.detail(.snow, .en), "Cat")
        XCTAssertEqual(pets.grid(.snow, .run, frame: 0)[0], 0x102030FF)
        XCTAssertEqual(pets.grid(.snow, .run, frame: 0)[1], 0)
        XCTAssertEqual(pets.grid(.snow, .idle, frame: 0), PetSprites.fallback(.snow, .idle, frame: 0))
        XCTAssertEqual(pets.grid(.fox, .walk, frame: 5), PetSprites.fallback(.fox, .walk, frame: 5))
    }
}
