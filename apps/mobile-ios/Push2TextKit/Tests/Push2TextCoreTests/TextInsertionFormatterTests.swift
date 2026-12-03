import XCTest
@testable import Push2TextCore

final class TextInsertionFormatterTests: XCTestCase {

    func testSmartSpacingAroundExistingContext() {
        XCTAssertEqual(TextInsertionFormatter.formatForInsertion(beforeCursor: nil, newText: "Привет"), "Привет")
        XCTAssertEqual(TextInsertionFormatter.formatForInsertion(beforeCursor: "Текст ", newText: "мир"), "мир")
        XCTAssertEqual(TextInsertionFormatter.formatForInsertion(beforeCursor: "(", newText: "внутри"), "внутри")
        XCTAssertEqual(TextInsertionFormatter.formatForInsertion(beforeCursor: "Привет", newText: "мир"), " мир")
        XCTAssertEqual(TextInsertionFormatter.formatForInsertion(beforeCursor: "Привет", newText: ","), ",")
        XCTAssertEqual(TextInsertionFormatter.formatForInsertion(beforeCursor: "Привет", newText: "  \n "), "")
    }
}
