import Foundation

public enum KeyboardStateAction: Equatable, Sendable {
    case none
    case startRecording
    case stopAndTranscribe
    case cancelRecording
    case requestHostAppHandoff
}

/// Pure-Swift state machine coordinating Push-to-Talk, Toggle, and Host App handoff modes.
public final class KeyboardStateMachine: @unchecked Sendable {
    private let lock = NSLock()
    private var _state: DictationState = .idle
    public var triggerMode: SpeechTriggerMode

    public init(triggerMode: SpeechTriggerMode = .pushToTalk) {
        self.triggerMode = triggerMode
    }

    public var state: DictationState {
        lock.lock()
        defer { lock.unlock() }
        return _state
    }

    public func pressDown(route: DictationExecutionRoute = .inExtension) -> KeyboardStateAction {
        lock.lock()
        defer { lock.unlock() }

        guard triggerMode == .pushToTalk else { return .none }
        switch _state {
        case .idle, .error:
            if route == .hostAppHandoff {
                _state = .waitingHostHandoff
                return .requestHostAppHandoff
            }
            _state = .recording(rms: 0)
            return .startRecording
        case .recording, .transcribing, .waitingHostHandoff:
            return .none
        }
    }

    public func pressUp() -> KeyboardStateAction {
        lock.lock()
        defer { lock.unlock() }

        guard triggerMode == .pushToTalk else { return .none }
        if case .recording = _state {
            _state = .transcribing
            return .stopAndTranscribe
        }
        return .none
    }

    public func tap(route: DictationExecutionRoute = .inExtension) -> KeyboardStateAction {
        lock.lock()
        defer { lock.unlock() }

        guard triggerMode == .toggle else { return .none }
        switch _state {
        case .idle, .error, .waitingHostHandoff:
            if route == .hostAppHandoff {
                _state = .waitingHostHandoff
                return .requestHostAppHandoff
            }
            _state = .recording(rms: 0)
            return .startRecording
        case .recording:
            _state = .transcribing
            return .stopAndTranscribe
        case .transcribing:
            return .none
        }
    }

    public func updateRms(_ rms: Float) {
        lock.lock()
        defer { lock.unlock() }
        if case .recording = _state {
            let clamped = min(max(rms, 0), 1)
            _state = .recording(rms: clamped)
        }
    }

    public func completeTranscription() {
        lock.lock()
        defer { lock.unlock() }
        _state = .idle
    }

    public func fail(message: String) {
        lock.lock()
        defer { lock.unlock() }
        _state = .error(message: message)
    }

    public func cancel() -> KeyboardStateAction {
        lock.lock()
        defer { lock.unlock() }
        if case .recording = _state {
            _state = .idle
            return .cancelRecording
        }
        _state = .idle
        return .none
    }
}
