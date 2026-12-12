import XCTest
@testable import TokenPet

final class StageTests: XCTestCase {
    func testPetHopAndLanding() {
        let start = Date(timeIntervalSinceReferenceDate: 1_000)
        var reaction = PetReaction()
        XCTAssertFalse(reaction.active)
        reaction.tap(at: start)
        XCTAssertTrue(reaction.active)
        XCTAssertEqual(reaction.lift(at: start), 0)
        XCTAssertEqual(reaction.lift(at: start.addingTimeInterval(0.16)), 10)
        XCTAssertEqual(reaction.lift(at: start.addingTimeInterval(0.32)), 0)
        XCTAssertEqual(reaction.lift(at: start.addingTimeInterval(0.40)), 3)
        XCTAssertEqual(reaction.lift(at: start.addingTimeInterval(0.49)), 0)
        XCTAssertEqual(reaction.frame(at: start.addingTimeInterval(0.79)), 7)
    }

    func testRepeatClicksOverlapAndExpire() {
        let start = Date(timeIntervalSinceReferenceDate: 1_000)
        var reaction = PetReaction()
        reaction.tap(at: start)
        let second = start.addingTimeInterval(0.12)
        let previousHeight = reaction.lift(at: second)
        reaction.tap(at: second)
        XCTAssertEqual(reaction.taps, [start, second])
        XCTAssertEqual(reaction.lift(at: second), previousHeight)
        XCTAssertEqual(reaction.frame(at: second), 0)
        for n in 1...15 {
            let date = second.addingTimeInterval(Double(n) * 0.02)
            reaction.tap(at: date)
            XCTAssertLessThanOrEqual(reaction.lift(at: date), 10)
        }
        XCTAssertEqual(reaction.taps.count, 8)
        let next = second.addingTimeInterval(1.5)
        reaction.tap(at: next)
        XCTAssertEqual(reaction.taps, [next])
    }

    func testPhaseIsContinuousWhenSpeedChanges() {
        let work = StageActivity(mood: "working", measured: 10, working: 1)
        let turbo = StageActivity(mood: "working", measured: 110, working: 1)
        let start = Date()
        let sample = start.addingTimeInterval(20)
        let clock = StageClock(origin: start).position(at: sample, activity: work)
        XCTAssertEqual(clock.position(at: sample, activity: turbo).distance, clock.distance)
        let next = clock.position(at: sample.addingTimeInterval(1), activity: turbo)
        XCTAssertEqual(next.frames, clock.frames + turbo.frameRate)
    }

    func testActivityThresholdsAndIntensity() {
        let speeds: [Double?] = [nil, 39, 40, 99, 100, 200]
        let stages = speeds.map { StageActivity(mood: "working", measured: $0, working: 1) }
        XCTAssertEqual(stages.map(\.level), [.work, .work, .flow, .flow, .turbo, .turbo])
        XCTAssertEqual(stages.map(\.motion), [.walk, .walk, .run, .run, .run, .run])
        for (a, b) in zip(stages, stages.dropFirst()) {
            XCTAssertLessThan(a.particles, b.particles)
            XCTAssertLessThan(a.velocity, b.velocity)
            XCTAssertLessThan(a.frameRate, b.frameRate)
            XCTAssertLessThanOrEqual(a.streaks, b.streaks)
        }
    }

    func testConcurrencyWithoutSpeed() {
        let one = StageActivity(mood: "working", measured: nil, working: 1)
        let two = StageActivity(mood: "working", measured: nil, working: 2)
        let three = StageActivity(mood: "working", measured: nil, working: 3)
        XCTAssertLessThan(one.particles, two.particles)
        XCTAssertLessThan(one.velocity, two.velocity)
        XCTAssertEqual(three.level, .turbo)
        XCTAssertEqual(three.motion, .run)
        XCTAssertGreaterThan(three.streaks, two.streaks)
        XCTAssertNil(Display.speed(nil))
        XCTAssertEqual(Display.menuTitle(active: 3, measured: nil), "AI 3")
    }

    func testRestAndHyper() {
        let sleep = StageActivity(mood: "sleeping", measured: nil, working: 0)
        XCTAssertEqual(sleep.motion, .sleep)
        XCTAssertEqual(sleep.level, .rest)
        XCTAssertGreaterThan(sleep.particles, 0)
        XCTAssertEqual(sleep.streaks, 0)
        XCTAssertEqual(StageActivity(mood: "idle", measured: nil, working: 0).particles, 0)
        XCTAssertEqual(StageActivity(mood: "alert", measured: nil, working: 0).motion, .alert)
        XCTAssertEqual(StageActivity(mood: "hyper", measured: nil, working: 1).level, .turbo)
    }
}
