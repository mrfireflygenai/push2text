import XCTest
@testable import Push2TextCore

final class MemoryBudgetGuardTests: XCTestCase {

    func testRoutesLargeModelsToHostAppHandoff() {
        let guardBudget = MemoryBudgetGuard(maxExtensionModelBytes: 42 * 1024 * 1024)
        XCTAssertEqual(guardBudget.route(forTotalModelBytes: 0), .hostAppHandoff)
        XCTAssertEqual(guardBudget.route(forTotalModelBytes: 25 * 1024 * 1024), .inExtension)
        XCTAssertEqual(guardBudget.route(forTotalModelBytes: 230 * 1024 * 1024), .hostAppHandoff)
    }
}
