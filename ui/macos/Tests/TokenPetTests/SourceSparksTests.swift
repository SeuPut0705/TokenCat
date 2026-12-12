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
        let slow = SparkSource.speed(measured: 10, working: 1)
        let fast = SparkSource.speed(measured: 180, working: 1)
        XCTAssertLessThan(slow.cyclesPerSecond, fast.cyclesPerSecond)
        XCTAssertLessThan(slow.streakLength, fast.streakLength)
    }

    func testTokenDensityGrowsByDecadeAndCaps() {
        XCTAssertEqual(SparkSource.tokens(0).count, 0)
        XCTAssertGreaterThan(SparkSource.tokens(1).count, 0)
        let first = SparkSource.tokens(100).count
        let second = SparkSource.tokens(1_000).count
        let third = SparkSource.tokens(10_000).count
        XCTAssertGreaterThan(second, first)
        XCTAssertEqual(second - first, third - second)
        XCTAssertEqual(SparkSource.tokens(10_000_000).count, SparkSource.tokens(.max).count)
    }

    func testSystemUsageAndMotion() {
        for source in [SparkSource.cpu, SparkSource.ram] {
            XCTAssertEqual(source(0).count, 0)
            XCTAssertGreaterThan(source(1).count, 0)
            XCTAssertLessThan(source(1).count, source(50).count)
            XCTAssertLessThan(source(50).count, source(100).count)
            XCTAssertEqual(source(100).count, source(255).count)
        }
        XCTAssertLessThan(SparkSource.cpu(10).cyclesPerSecond, SparkSource.cpu(90).cyclesPerSecond)
        XCTAssertLessThan(SparkSource.ram(90).cyclesPerSecond, SparkSource.cpu(10).cyclesPerSecond)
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
        let footer = CGSize(width: 40, height: 12)
        let sources: [(SparkSource, CGSize)] = [
            (card, CGSize(width: 90, height: 38)), (row, CGSize(width: 9, height: 26)),
            (.tokens(.max), CGSize(width: 90, height: 16)), (.cpu(100), footer), (.ram(100), footer)
        ]
        for (source, size) in sources {
            for i in 0..<source.count {
                let start = source.position(i, progress: 0, in: size)
                XCTAssertGreaterThanOrEqual(start.y, (size.height - 3) * 0.6)
                let end = source.position(i, progress: 1, in: size)
                XCTAssertLessThan(end.y, start.y)
                switch source {
                case .speed, .row:
                    XCTAssertGreaterThanOrEqual(start.x, (size.width - 3) * 0.45)
                    XCTAssertLessThan(end.x, start.x)
                default:
                    XCTAssertEqual(start.y, size.height - 3)
                }
                for step in 0...20 {
                    let point = source.position(i, progress: CGFloat(step) / 20, in: size)
                    XCTAssertGreaterThanOrEqual(point.x, 0)
                    XCTAssertGreaterThanOrEqual(point.y, 0)
                    XCTAssertLessThanOrEqual(point.x + 3, size.width)
                    XCTAssertLessThanOrEqual(point.y + 3, size.height)
                }
            }
        }
    }
}
