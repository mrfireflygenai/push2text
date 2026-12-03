import XCTest
@testable import Push2TextCore

final class ReplacementRuleStoreTests: XCTestCase {

    func testJsonRoundTrip() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("p2t-ios-rules-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = ReplacementRuleStore(fileURL: dir.appendingPathComponent("rules.json"))
        let rules = [
            MobileReplacementRule(
                pattern: "гигаам",
                replacement: "GigaAM",
                caseSensitive: false,
                stripTrailingPeriod: true
            ),
            MobileReplacementRule(
                pattern: "точка",
                replacement: ".",
                caseSensitive: true,
                stripTrailingPeriod: false
            ),
        ]

        try store.save(rules)
        XCTAssertEqual(store.load(), rules)
    }
}
