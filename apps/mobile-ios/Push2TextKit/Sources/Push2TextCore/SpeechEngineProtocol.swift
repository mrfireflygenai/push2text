import Foundation

public enum SpeechTriggerMode: String, Codable, Equatable, Sendable {
    case pushToTalk
    case toggle
}

public enum DictationState: Equatable, Sendable {
    case idle
    case recording(rms: Float)
    case transcribing
    case waitingHostHandoff
    case error(message: String)
}

public struct MobileReplacementRule: Codable, Equatable, Sendable {
    public var pattern: String
    public var replacement: String
    public var caseSensitive: Bool
    public var stripTrailingPeriod: Bool

    public init(
        pattern: String,
        replacement: String,
        caseSensitive: Bool = false,
        stripTrailingPeriod: Bool = false
    ) {
        self.pattern = pattern
        self.replacement = replacement
        self.caseSensitive = caseSensitive
        self.stripTrailingPeriod = stripTrailingPeriod
    }
}

public struct SpeechTranscriptionMetrics: Equatable, Sendable {
    public let audioDurationMs: UInt64
    public let vadMs: UInt64
    public let featuresMs: UInt64
    public let inferMs: UInt64
    public let processingMs: UInt64
    public let rtf: Float
    public let chunks: UInt32

    public init(
        audioDurationMs: UInt64,
        vadMs: UInt64,
        featuresMs: UInt64,
        inferMs: UInt64,
        processingMs: UInt64,
        rtf: Float,
        chunks: UInt32
    ) {
        self.audioDurationMs = audioDurationMs
        self.vadMs = vadMs
        self.featuresMs = featuresMs
        self.inferMs = inferMs
        self.processingMs = processingMs
        self.rtf = rtf
        self.chunks = chunks
    }
}

public struct SpeechTranscriptionOutput: Equatable, Sendable {
    public let text: String
    public let metrics: SpeechTranscriptionMetrics

    public init(text: String, metrics: SpeechTranscriptionMetrics) {
        self.text = text
        self.metrics = metrics
    }
}

public protocol Push2TextSpeechEngine: Sendable {
    func transcribeFloat32(
        samples: [Float],
        sampleRate: UInt32,
        rules: [MobileReplacementRule],
        allowMultiline: Bool
    ) throws -> SpeechTranscriptionOutput
}
