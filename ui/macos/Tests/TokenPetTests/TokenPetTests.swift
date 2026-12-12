import XCTest
@testable import TokenPet

final class TokenPetTests: XCTestCase {
    func testSnapshotAndSessions() throws {
        let json = """
        {
          "schema_version": 1, "app_version": "2.0.2", "generated_at": "2026-05-01T01:02:03Z",
          "cat_mood": "working", "active_session_count": 3, "working_session_count": 1,
          "total_tokens_today": 12345678901, "total_cost_usd_today": 2.25,
          "aggregate_measured_tps": 84.3, "collectors": [],
          "sessions": [
            {"id":"a","label":"Project","provider":"claude_code","model":"Opus","state":"working",
             "speed":{"output_tps":84.3,"measured":true,"sample_window_ms":1000}},
            {"id":"b","label":"OS","provider":"generic_llm","model":null,"state":"idle","usage":null,
             "sources":["os_network_detector"],"speed":{"measured":false,"output_tps":null}},
            {"id":"c","label":"Local","provider":{"custom":"My Agent"},"state":"waiting",
             "speed":{"measured":false}}
          ],
          "update":{"current_version":"2.0.2","latest_version":"2.1.0","update_available":true}
        }
        """
        let snapshot = try JSONDecoder().decode(HubSnapshot.self, from: Data(json.utf8))
        XCTAssertEqual(snapshot.menuTitle, "AI 3 · 84t/s")
        XCTAssertEqual(snapshot.working_session_count, 1)
        XCTAssertEqual(snapshot.total_tokens_today, 12_345_678_901)
        XCTAssertEqual(snapshot.total_cost_usd_today, 2.25)
        XCTAssertEqual(snapshot.update?.latest_version, "2.1.0")
        XCTAssertEqual(snapshot.sessions.map(\.speed.text), ["84t/s", "—", "—"])
        XCTAssertEqual(snapshot.sessions.map { $0.provider.title(.en) }, ["Claude Code", "Unknown AI", "My Agent"])
        XCTAssertEqual(Motion(mood: snapshot.cat_mood), .walk)

        let unknown = json.replacingOccurrences(of: "84.3", with: "null")
            .replacingOccurrences(of: "2.25", with: "null")
            .replacingOccurrences(of: "\"measured\":true", with: "\"measured\":false")
        let second = try JSONDecoder().decode(HubSnapshot.self, from: Data(unknown.utf8))
        XCTAssertNil(second.total_cost_usd_today)
        XCTAssertNil(second.aggregate_measured_tps)
        XCTAssertEqual(second.menuTitle, "AI 3")
    }

    func testSystemMetrics() throws {
        let json = #"{"cpu_percent":0,"ram_percent":73,"disk_percent":100}"#
        let metrics = try JSONDecoder().decode(SystemMetrics.self, from: Data(json.utf8))
        XCTAssertEqual(metrics, SystemMetrics(cpu_percent: 0, ram_percent: 73, disk_percent: 100))
    }

    func testLanguageSavePreservesFullConfig() throws {
        let json = """
        {
          "bind_addr":"127.0.0.1:16493", "enable_os_detector":false, "enable_otlp":true,
          "enable_momo":false, "auto_check_updates":false, "language":"ko",
          "idle_timeout_secs":30, "stale_timeout_secs":900,
          "env_overrides":{"CODEX_HOME":"/tmp/user_settings"}
        }
        """
        var config = try JSONDecoder().decode(HubConfig.self, from: Data(json.utf8))
        XCTAssertEqual(config.language, .ko)
        config.language = .en
        let saved = try JSONEncoder().encode(config)
        let expected = json.replacingOccurrences(of: "\"ko\"", with: "\"en\"")
        XCTAssertEqual(try JSONSerialization.jsonObject(with: saved) as? NSDictionary,
                       try JSONSerialization.jsonObject(with: Data(expected.utf8)) as? NSDictionary)
    }

    func testMenuTitleAndSpeed() {
        XCTAssertEqual(Display.menuTitle(active: 0, measured: nil), "")
        XCTAssertEqual(Display.menuTitle(active: 0, measured: 84), "")
        XCTAssertEqual(Display.menuTitle(active: 3, measured: nil), "AI 3")
        XCTAssertEqual(Display.menuTitle(active: 3, measured: 83.8), "AI 3 · 84t/s")
        XCTAssertEqual(Display.menuTitle(active: 1, measured: 4.3), "AI 1 · 4.3t/s")
        XCTAssertEqual(Display.menuTitle(active: 1, measured: 0), "AI 1 · 0t/s")
        XCTAssertEqual(SpeedMeasurement(output_tps: 42, measured: false).text, "—")
        XCTAssertNil(Display.speed(.infinity))
    }

    func testSixAnimatedPets() {
        XCTAssertEqual(Pet.allCases.count, 6)
        let portraits = Pet.allCases.map { PetSprites.grid($0, .idle, frame: 0) }
        XCTAssertEqual(Set(portraits).count, 6)
        for pet in Pet.allCases {
            for motion in Motion.allCases {
                let frames = (0..<PetSprites.frames).map { PetSprites.grid(pet, motion, frame: $0) }
                for pixels in frames {
                    XCTAssertEqual(pixels.count, PetSprites.width * PetSprites.height)
                    XCTAssertTrue(pixels.contains(0))
                    XCTAssertTrue(pixels.contains { $0 != 0 })
                    XCTAssertTrue(pixels.allSatisfy { $0 == 0 || ($0 & 0xFF) == 0xFF })
                }
                XCTAssertGreaterThan(Set(frames).count, 1, "\(pet) \(motion)")
                XCTAssertEqual(frames[0], PetSprites.grid(pet, motion, frame: PetSprites.frames))
            }
        }
    }
}
