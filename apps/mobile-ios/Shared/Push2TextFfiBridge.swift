import Foundation
import Push2TextCore
#if canImport(AVFoundation)
import AVFoundation
#endif

/// UniFFI bridge wrapping `Push2TextAsrFFI.Push2TextEngine` behind `Push2TextSpeechEngine`.
/// Never logs or prints dictated text.
public final class Push2TextFfiSpeechEngine: Push2TextSpeechEngine, @unchecked Sendable {
    private let engine: Push2TextEngine

    public init(
        modelDir: URL,
        vadModelPath: URL?,
        ortDylibPath: URL? = nil,
        intraOpThreads: UInt32 = 2
    ) throws {
        let cfg = FfiAsrConfig(
            modelDir: modelDir.path,
            vadModelPath: vadModelPath?.path,
            ortDylibPath: ortDylibPath?.path,
            intraOpThreads: intraOpThreads,
            expectedModelSha256: nil,
            expectedWeightsSha256: nil,
            expectedVadSha256: nil
        )
        self.engine = try Push2TextEngine(config: cfg)
    }

    public static func validateModels(at modelDir: URL) throws -> FfiModelValidation {
        try validateModelDir(modelDir: modelDir.path)
    }

    public static func ffiCoreVersion() -> String {
        coreVersion()
    }

    public func transcribeFloat32(
        samples: [Float],
        sampleRate: UInt32,
        rules: [MobileReplacementRule],
        allowMultiline: Bool
    ) throws -> SpeechTranscriptionOutput {
        let ffiRules = rules.map {
            FfiReplacementRule(
                pattern: $0.pattern,
                replacement: $0.replacement,
                caseSensitive: $0.caseSensitive,
                stripTrailingPeriod: $0.stripTrailingPeriod
            )
        }
        let res = try engine.transcribeF32WithSampleRate(
            samples: samples,
            sampleRate: sampleRate,
            rules: ffiRules,
            allowMultiline: allowMultiline
        )
        let metrics = SpeechTranscriptionMetrics(
            audioDurationMs: res.audioDurationMs,
            vadMs: res.vadMs,
            featuresMs: res.featuresMs,
            inferMs: res.inferMs,
            processingMs: res.processingMs,
            rtf: res.rtf,
            chunks: res.chunks
        )
        return SpeechTranscriptionOutput(text: res.text, metrics: metrics)
    }
}

#if canImport(AVFoundation)
/// Local mono Float32 microphone recorder using AVAudioEngine (zero network egress).
public final class AvAudioPcmRecorder {
    private let audioEngine = AVAudioEngine()
    private let lock = NSLock()
    private var capturedSamples: [Float] = []
    private var sampleRateHz: UInt32 = 16_000
    private var isRecording = false

    public init() {}

    public func start(onRms: @escaping @Sendable (Float) -> Void) throws {
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.record, mode: .measurement, options: [.duckOthers])
        try session.setActive(true)

        let inputNode = audioEngine.inputNode
        let hwFormat = inputNode.inputFormat(forBus: 0)
        let tapFormat = AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: hwFormat.sampleRate > 0 ? hwFormat.sampleRate : 16_000,
            channels: 1,
            interleaved: false
        ) ?? hwFormat

        lock.lock()
        capturedSamples.removeAll(keepingCapacity: true)
        sampleRateHz = UInt32(max(8_000, Int(tapFormat.sampleRate.rounded())))
        isRecording = true
        lock.unlock()

        inputNode.removeTap(onBus: 0)
        inputNode.installTap(onBus: 0, bufferSize: 1024, format: tapFormat) { [weak self] buffer, _ in
            guard let self, let channel = buffer.floatChannelData?[0] else { return }
            let count = Int(buffer.frameLength)
            guard count > 0 else { return }
            let slice = Array(UnsafeBufferPointer(start: channel, count: count))
            let rms = computeF32Rms(samples: slice)

            self.lock.lock()
            let active = self.isRecording
            if active && self.capturedSamples.count < Int(self.sampleRateHz) * 120 {
                self.capturedSamples.append(contentsOf: slice)
            }
            self.lock.unlock()

            if active {
                onRms(rms)
            }
        }

        audioEngine.prepare()
        try audioEngine.start()
    }

    public func stopAndDrain() -> (samples: [Float], sampleRate: UInt32) {
        lock.lock()
        isRecording = false
        let out = capturedSamples
        let rate = sampleRateHz
        capturedSamples.removeAll(keepingCapacity: false)
        lock.unlock()

        audioEngine.inputNode.removeTap(onBus: 0)
        audioEngine.stop()
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        return (out, rate)
    }
}
#endif
