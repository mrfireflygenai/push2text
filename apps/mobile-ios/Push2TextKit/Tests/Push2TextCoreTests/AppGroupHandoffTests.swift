import XCTest
@testable import Push2TextCore

final class AppGroupHandoffTests: XCTestCase {

    func testOneShotConsumeAndExpiration() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("p2t-ios-handoff-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }

        let fileURL = dir.appendingPathComponent("pending.json")
        let handoff = AppGroupHandoff(fileURL: fileURL, ttlSeconds: 60)
        let now = Date(timeIntervalSince1970: 1_700_000_000)

        try handoff.writePendingResult(text: "Голосовой ввод", now: now)
        XCTAssertEqual(
            handoff.consumePendingResult(now: now.addingTimeInterval(10)),
            "Голосовой ввод"
        )
        // Must be deleted after first consumption (one-shot privacy guarantee).
        XCTAssertNil(handoff.consumePendingResult(now: now.addingTimeInterval(11)))

        try handoff.writePendingResult(text: "Просрочено", now: now)
        XCTAssertNil(handoff.consumePendingResult(now: now.addingTimeInterval(120)))
    }
}
