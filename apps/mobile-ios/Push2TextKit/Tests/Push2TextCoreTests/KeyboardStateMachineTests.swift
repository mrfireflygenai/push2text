import XCTest
@testable import Push2TextCore

final class KeyboardStateMachineTests: XCTestCase {

    func testPushToTalkAndToggleFlows() {
        let sm = KeyboardStateMachine(triggerMode: .pushToTalk)
        XCTAssertEqual(sm.state, .idle)

        XCTAssertEqual(sm.pressDown(route: .inExtension), .startRecording)
        XCTAssertEqual(sm.state, .recording(rms: 0))

        sm.updateRms(0.42)
        XCTAssertEqual(sm.state, .recording(rms: 0.42))

        XCTAssertEqual(sm.pressUp(), .stopAndTranscribe)
        XCTAssertEqual(sm.state, .transcribing)

        sm.completeTranscription()
        XCTAssertEqual(sm.state, .idle)

        sm.triggerMode = .toggle
        XCTAssertEqual(sm.tap(route: .inExtension), .startRecording)
        XCTAssertEqual(sm.tap(route: .inExtension), .stopAndTranscribe)
        sm.fail(message: "Model missing")
        XCTAssertEqual(sm.state, .error(message: "Model missing"))

        XCTAssertEqual(sm.tap(route: .hostAppHandoff), .requestHostAppHandoff)
        XCTAssertEqual(sm.state, .waitingHostHandoff)
    }
}
