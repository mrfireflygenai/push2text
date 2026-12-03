import Foundation
import Push2TextCore
#if canImport(SwiftUI)
import SwiftUI

@main
struct Push2TextHostApp: App {
    @State private var showHandoffSheet = false
    @State private var sandboxText = ""
    @State private var modelStatus = "Checking local models…"

    var body: some Scene {
        WindowGroup {
            NavigationView {
                List {
                    Section("100% Offline Guarantee") {
                        Text("Push2Text Keyboard runs with RequestsOpenAccess = false. Audio and speech recognition never leave your device.")
                            .font(.footnote)
                            .foregroundColor(.secondary)
                        Text("FFI Core: v\(Push2TextFfiSpeechEngine.ffiCoreVersion())")
                            .font(.caption)
                        Text(modelStatus)
                            .font(.caption)
                    }

                    Section("Dictation Sandbox") {
                        TextEditor(text: $sandboxText)
                            .frame(minHeight: 110)
                    }
                }
                .navigationTitle("Push2Text")
                .onAppear { refreshModelStatus() }
                .onOpenURL { url in
                    if url.scheme == "push2text" && url.host == "dictate" {
                        showHandoffSheet = true
                    }
                }
                .sheet(isPresented: $showHandoffSheet) {
                    HostDictationSheet(onFinished: {
                        showHandoffSheet = false
                    })
                }
            }
        }
    }

    private func refreshModelStatus() {
        guard let container = FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: AppGroupHandoff.appGroupIdentifier
        ) else {
            modelStatus = "App Group unavailable"
            return
        }
        let asrDir = container.appendingPathComponent("models/asr", isDirectory: true)
        do {
            let validation = try Push2TextFfiSpeechEngine.validateModels(at: asrDir)
            modelStatus = "ASR Model OK (SHA-256: \(validation.modelSha256.prefix(12))…)"
        } catch {
            modelStatus = "Place GigaAM-v4 ONNX files in App Group models/asr"
        }
    }
}

private struct HostDictationSheet: View {
    let onFinished: () -> Void
    @State private var status = "Tap Start to dictate offline, then switch back to your app."
    @State private var isRecording = false
    @State private var recorder = AvAudioPcmRecorder()

    var body: some View {
        VStack(spacing: 18) {
            Text("Push2Text Offline Dictation")
                .font(.headline)
            Text(status)
                .font(.subheadline)
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)
            Button(isRecording ? "Stop & Transcribe" : "Start Recording") {
                toggleRecording()
            }
            .buttonStyle(.borderedProminent)
            Button("Close", action: onFinished)
                .foregroundColor(.secondary)
        }
        .padding()
    }

    private func toggleRecording() {
        if !isRecording {
            do {
                try recorder.start { _ in }
                isRecording = true
                status = "Listening…"
            } catch {
                status = "Microphone access is required."
            }
            return
        }

        isRecording = false
        status = "Recognizing locally…"
        let (samples, rate) = recorder.stopAndDrain()
        DispatchQueue.global(qos: .userInitiated).async {
            guard let container = FileManager.default.containerURL(
                forSecurityApplicationGroupIdentifier: AppGroupHandoff.appGroupIdentifier
            ) else {
                DispatchQueue.main.async { status = "App Group container unavailable." }
                return
            }
            let asrDir = container.appendingPathComponent("models/asr", isDirectory: true)
            let vadFile = container.appendingPathComponent("models/vad/silero_vad.onnx")
            let rules = ReplacementRuleStore(
                fileURL: container.appendingPathComponent("replacements.json")
            ).load()

            do {
                let engine = try Push2TextFfiSpeechEngine(
                    modelDir: asrDir,
                    vadModelPath: FileManager.default.fileExists(atPath: vadFile.path) ? vadFile : nil,
                    intraOpThreads: 4
                )
                let output = try engine.transcribeFloat32(
                    samples: samples,
                    sampleRate: rate,
                    rules: rules,
                    allowMultiline: false
                )
                if !output.text.isEmpty {
                    let handoff = AppGroupHandoff(
                        fileURL: container.appendingPathComponent("pending_dictation.json")
                    )
                    try handoff.writePendingResult(text: output.text)
                }
                DispatchQueue.main.async {
                    status = "Ready! Return to your previous app to insert."
                }
            } catch {
                DispatchQueue.main.async {
                    status = "Recognition failed — verify offline models."
                }
            }
        }
    }
}
#endif
