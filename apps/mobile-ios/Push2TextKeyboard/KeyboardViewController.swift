import Foundation
import Push2TextCore
#if canImport(UIKit)
import UIKit

/// Push2Text Keyboard Extension (offline-only, RequestsOpenAccess = false).
/// Routes oversized models (>42 MiB) safely via Host App dictation handoff to respect Jetsam limits.
public final class KeyboardViewController: UIInputViewController {
    private let stateMachine = KeyboardStateMachine(triggerMode: .pushToTalk)
    private let workerQueue = DispatchQueue(label: "org.push2text.ime.keyboard.worker", qos: .userInitiated)
    private let budgetGuard = MemoryBudgetGuard()

    private var engine: Push2TextFfiSpeechEngine?
    private let recorder = AvAudioPcmRecorder()

    private let statusLabel = UILabel()
    private let rmsBar = UIView()
    private let dictateButton = UIButton(type: .system)

    public override func viewDidLoad() {
        super.viewDidLoad()
        setupDarkBlueKeyboardUI()
        consumePendingHostDictationIfAvailable()
        prepareExtensionEngineIfWithinBudget()
    }

    public override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        consumePendingHostDictationIfAvailable()
    }

    private func sharedContainerURL() -> URL? {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: AppGroupHandoff.appGroupIdentifier)
    }

    private func handoffStore() -> AppGroupHandoff? {
        sharedContainerURL().map {
            AppGroupHandoff(fileURL: $0.appendingPathComponent("pending_dictation.json"))
        }
    }

    private func ruleStore() -> ReplacementRuleStore? {
        sharedContainerURL().map {
            ReplacementRuleStore(fileURL: $0.appendingPathComponent("replacements.json"))
        }
    }

    private func prepareExtensionEngineIfWithinBudget() {
        guard let root = sharedContainerURL() else { return }
        let asrDir = root.appendingPathComponent("models/asr", isDirectory: true)
        guard budgetGuard.route(forModelDirectory: asrDir) == .inExtension else {
            return
        }
        let vadFile = root.appendingPathComponent("models/vad/silero_vad.onnx")
        workerQueue.async { [weak self] in
            let loaded = try? Push2TextFfiSpeechEngine(
                modelDir: asrDir,
                vadModelPath: FileManager.default.fileExists(atPath: vadFile.path) ? vadFile : nil,
                intraOpThreads: 2
            )
            DispatchQueue.main.async {
                self?.engine = loaded
            }
        }
    }

    private func executionRoute() -> DictationExecutionRoute {
        if engine != nil {
            return .inExtension
        }
        guard let root = sharedContainerURL() else { return .hostAppHandoff }
        let asrDir = root.appendingPathComponent("models/asr", isDirectory: true)
        return budgetGuard.route(forModelDirectory: asrDir)
    }

    private func consumePendingHostDictationIfAvailable() {
        guard let text = handoffStore()?.consumePendingResult(), !text.isEmpty else {
            return
        }
        insertFormattedText(text)
        stateMachine.completeTranscription()
        renderState()
    }

    private func insertFormattedText(_ rawText: String) {
        let formatted = TextInsertionFormatter.formatForInsertion(
            beforeCursor: textDocumentProxy.documentContextBeforeInput,
            newText: rawText
        )
        if !formatted.isEmpty {
            textDocumentProxy.insertText(formatted)
        }
    }

    @objc private func onDictateTouchDown() {
        let action = stateMachine.pressDown(route: executionRoute())
        handleAction(action)
    }

    @objc private func onDictateTouchUp() {
        let action = stateMachine.pressUp()
        handleAction(action)
    }

    private func handleAction(_ action: KeyboardStateAction) {
        switch action {
        case .none:
            break
        case .startRecording:
            do {
                try recorder.start { [weak self] rms in
                    self?.stateMachine.updateRms(rms)
                    DispatchQueue.main.async {
                        self?.renderState()
                    }
                }
            } catch {
                stateMachine.fail(message: "Microphone unavailable in extension")
            }
        case .stopAndTranscribe:
            let (samples, rate) = recorder.stopAndDrain()
            let rules = ruleStore()?.load() ?? []
            guard let activeEngine = engine else {
                stateMachine.fail(message: "Model not loaded")
                renderState()
                return
            }
            workerQueue.async { [weak self] in
                guard let self else { return }
                do {
                    let out = try activeEngine.transcribeFloat32(
                        samples: samples,
                        sampleRate: rate,
                        rules: rules,
                        allowMultiline: false
                    )
                    DispatchQueue.main.async {
                        if !out.text.isEmpty {
                            self.insertFormattedText(out.text)
                        }
                        self.stateMachine.completeTranscription()
                        self.renderState()
                    }
                } catch {
                    DispatchQueue.main.async {
                        self.stateMachine.fail(message: "Recognition failed")
                        self.renderState()
                    }
                }
            }
        case .cancelRecording:
            _ = recorder.stopAndDrain()
        case .requestHostAppHandoff:
            openHostAppForDictation()
        }
        renderState()
    }

    private func openHostAppForDictation() {
        guard let url = URL(string: "push2text://dictate") else { return }
        var responder: UIResponder? = self
        while let current = responder {
            if let app = current as? UIApplication {
                app.open(url, options: [:], completionHandler: nil)
                break
            }
            responder = current.next
        }
    }

    @objc private func onNextKeyboard() {
        advanceToNextInputMode()
    }

    @objc private func onSpace() {
        textDocumentProxy.insertText(" ")
    }

    @objc private func onPeriod() {
        textDocumentProxy.insertText(".")
    }

    @objc private func onBackspace() {
        textDocumentProxy.deleteBackward()
    }

    @objc private func onReturn() {
        textDocumentProxy.insertText("\n")
    }

    private func setupDarkBlueKeyboardUI() {
        view.backgroundColor = UIColor(red: 8/255, green: 20/255, blue: 43/255, alpha: 1)

        statusLabel.font = .systemFont(ofSize: 13, weight: .medium)
        statusLabel.textColor = UIColor(red: 148/255, green: 163/255, blue: 184/255, alpha: 1)
        statusLabel.text = "Hold to dictate offline"

        rmsBar.backgroundColor = UIColor(red: 56/255, green: 189/255, blue: 248/255, alpha: 1)
        rmsBar.layer.cornerRadius = 3

        dictateButton.backgroundColor = UIColor(red: 22/255, green: 53/255, blue: 100/255, alpha: 1)
        dictateButton.setTitleColor(UIColor(red: 248/255, green: 250/255, blue: 252/255, alpha: 1), for: .normal)
        dictateButton.titleLabel?.font = .systemFont(ofSize: 17, weight: .semibold)
        dictateButton.setTitle("Hold to Dictate", for: .normal)
        dictateButton.layer.cornerRadius = 16
        dictateButton.addTarget(self, action: #selector(onDictateTouchDown), for: .touchDown)
        dictateButton.addTarget(self, action: #selector(onDictateTouchUp), for: [.touchUpInside, .touchUpOutside, .touchCancel])

        let globeBtn = makeKeyButton(title: "ABC", action: #selector(onNextKeyboard))
        let periodBtn = makeKeyButton(title: ".", action: #selector(onPeriod))
        let spaceBtn = makeKeyButton(title: "Space", action: #selector(onSpace))
        let backBtn = makeKeyButton(title: "⌫", action: #selector(onBackspace))
        let enterBtn = makeKeyButton(title: "↵", action: #selector(onReturn))

        let topRow = UIStackView(arrangedSubviews: [statusLabel, rmsBar])
        topRow.axis = .horizontal
        topRow.alignment = .center
        topRow.spacing = 8
        rmsBar.widthAnchor.constraint(equalToConstant: 64).isActive = true
        rmsBar.heightAnchor.constraint(equalToConstant: 6).isActive = true

        let utilRow = UIStackView(arrangedSubviews: [globeBtn, periodBtn, spaceBtn, backBtn, enterBtn])
        utilRow.axis = .horizontal
        utilRow.spacing = 6
        utilRow.distribution = .fillProportionally
        utilRow.heightAnchor.constraint(equalToConstant: 44).isActive = true

        dictateButton.heightAnchor.constraint(equalToConstant: 80).isActive = true

        let stack = UIStackView(arrangedSubviews: [topRow, dictateButton, utilRow])
        stack.axis = .vertical
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false

        view.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 12),
            stack.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -12),
            stack.topAnchor.constraint(equalTo: view.topAnchor, constant: 10),
            stack.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -10),
        ])
    }

    private func makeKeyButton(title: String, action: Selector) -> UIButton {
        let btn = UIButton(type: .system)
        btn.setTitle(title, for: .normal)
        btn.setTitleColor(UIColor(red: 248/255, green: 250/255, blue: 252/255, alpha: 1), for: .normal)
        btn.backgroundColor = UIColor(red: 14/255, green: 35/255, blue: 70/255, alpha: 1)
        btn.layer.cornerRadius = 10
        btn.addTarget(self, action: action, for: .touchUpInside)
        return btn
    }

    private func renderState() {
        switch stateMachine.state {
        case .idle:
            statusLabel.text = "Hold to dictate offline"
            dictateButton.setTitle("Hold to Dictate", for: .normal)
            rmsBar.transform = CGAffineTransform(scaleX: 0.1, y: 1)
        case .recording(let rms):
            statusLabel.text = "Listening… release to transcribe"
            dictateButton.setTitle("Listening…", for: .normal)
            let sx = max(0.15, min(1.0, CGFloat(rms) * 3.5 + 0.15))
            rmsBar.transform = CGAffineTransform(scaleX: sx, y: 1)
        case .transcribing:
            statusLabel.text = "Recognizing locally…"
            rmsBar.transform = CGAffineTransform(scaleX: 0.3, y: 1)
        case .waitingHostHandoff:
            statusLabel.text = "Opening Push2Text offline host…"
        case .error(let message):
            statusLabel.text = message
            dictateButton.setTitle("Hold to Dictate", for: .normal)
            rmsBar.transform = CGAffineTransform(scaleX: 0.1, y: 1)
        }
    }
}
#endif
