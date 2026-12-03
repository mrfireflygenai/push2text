package org.push2text.ime.core

import org.push2text.ime.model.AudioCapture
import org.push2text.ime.model.DictationState
import org.push2text.ime.model.MobileReplacementRule
import org.push2text.ime.model.SpeechEngine
import org.push2text.ime.model.TranscriptionOutput
import org.push2text.ime.model.TriggerMode
import java.util.concurrent.Executor

/**
 * Coordinates Push-to-Talk and Toggle dictation lifecycle without logging dictated text.
 */
class KeyboardController(
    private val audioCapture: AudioCapture,
    private val engineProvider: () -> SpeechEngine?,
    private val rulesProvider: () -> List<MobileReplacementRule>,
    private val workerExecutor: Executor,
    private val onStateChanged: (DictationState) -> Unit,
    private val onCommitText: (String) -> Unit,
) {
    @Volatile
    var triggerMode: TriggerMode = TriggerMode.PUSH_TO_TALK

    @Volatile
    var allowMultiline: Boolean = false

    @Volatile
    private var state: DictationState = DictationState.Idle

    fun currentState(): DictationState = state

    fun onDictatePressDown() {
        if (triggerMode != TriggerMode.PUSH_TO_TALK) return
        if (state is DictationState.Idle || state is DictationState.Error) {
            beginRecording()
        }
    }

    fun onDictatePressUp() {
        if (triggerMode != TriggerMode.PUSH_TO_TALK) return
        if (state is DictationState.Recording) {
            finishAndTranscribe()
        }
    }

    fun onDictateTap() {
        if (triggerMode != TriggerMode.TOGGLE) return
        when (state) {
            is DictationState.Idle, is DictationState.Error -> beginRecording()
            is DictationState.Recording -> finishAndTranscribe()
            is DictationState.Transcribing -> Unit
        }
    }

    fun cancelActive() {
        if (state is DictationState.Recording) {
            audioCapture.cancel()
            updateState(DictationState.Idle)
        }
    }

    private fun beginRecording() {
        val started = audioCapture.start { rms ->
            if (state is DictationState.Recording) {
                updateState(DictationState.Recording(rms))
            }
        }
        if (!started) {
            updateState(DictationState.Error("Microphone unavailable or permission missing"))
            return
        }
        updateState(DictationState.Recording(0f))
    }

    private fun finishAndTranscribe() {
        updateState(DictationState.Transcribing)
        val pcm16 = audioCapture.stopAndDrainPcm16Le()
        if (pcm16.size < 640) {
            // <20ms audio -> treat as accidental tap
            updateState(DictationState.Idle)
            return
        }

        val engine = engineProvider()
        if (engine == null) {
            updateState(DictationState.Error("Offline ASR model is not loaded"))
            return
        }

        val rules = rulesProvider()
        val multiline = allowMultiline

        workerExecutor.execute {
            val result: Result<TranscriptionOutput> = runCatching {
                engine.transcribePcm16Le(pcm16, rules, multiline)
            }
            result.fold(
                onSuccess = { output ->
                    if (output.text.isNotBlank()) {
                        onCommitText(output.text)
                    }
                    updateState(DictationState.Idle)
                },
                onFailure = { err ->
                    updateState(DictationState.Error(err.message ?: "Recognition failed"))
                },
            )
        }
    }

    private fun updateState(next: DictationState) {
        state = next
        onStateChanged(next)
    }
}
