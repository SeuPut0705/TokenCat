import XCTest
@testable import TokenPet

final class SourceSparksTests: XCTestCase {
    func testSpeedIntensity() {
        func count(_ rate: Double?) -> Int {
            SparkSource.speed(measured: rate, working: 1).count
        }
        XCTAssertEqual(SparkSource.speed(measured: nil, working: 0).count, 0)
        XCTAssertGreaterThan(count(nil), 0)
        XCTAssertLessThan(count(nil), count(10))
        XCTAssertLessThan(count(10), count(100))
        XCTAssertEqual(count(250), count(10_000))
    }

    func testWorkingRowsOnlyUseMeasuredSpeed() {
        func count(_ rate: Double?, measured: Bool = true, state: String = "working") -> Int {
            SparkSource.row(state: state, speed: SpeedMeasurement(output_tps: rate, measured: measured)).count
        }
        for state in ["idle", "thinking", "waiting", "error", "done"] {
            XCTAssertEqual(count(200, state: state), 0)
        }
        XCTAssertGreaterThan(count(nil), 0)
        XCTAssertEqual(count(nil), count(180, measured: false))
        XCTAssertLessThan(count(nil), count(10))
        XCTAssertLessThan(count(10), count(100))
        XCTAssertEqual(count(250), count(10_000))
    }

    func testSpawnAndFlightStayInSourceCanvas() {
        let card = SparkSource.speed(measured: 250, working: 1)
        let row = SparkSource.row(state: "working", speed: SpeedMeasurement(output_tps: 250, measured: true))
        for (source, size) in [(card, CGSize(width: 90, height: 38)), (row, CGSize(width: 9, height: 26))] {
            for i in 0..<source.count {
                let start = source.position(i, progress: 0, in: size)
                XCTAssertGreaterThanOrEqual(start.x, (size.width - 3) * 0.45)
                XCTAssertGreaterThanOrEqual(start.y, (size.height - 3) * 0.6)
                if case .speed = source { XCTAssertEqual(start.y, size.height - 3) }
                for step in 0...20 {
                    let point = source.position(i, progress: CGFloat(step) / 20, in: size)
                    XCTAssertGreaterThanOrEqual(point.x, 0)
                    XCTAssertGreaterThanOrEqual(point.y, 0)
                    XCTAssertLessThanOrEqual(point.x + 3, size.width)
                    XCTAssertLessThanOrEqual(point.y + 3, size.height)
                }
                let end = source.position(i, progress: 1, in: size)
                XCTAssertLessThan(end.x, start.x)
                XCTAssertLessThan(end.y, start.y)
            }
        }
    }
}
