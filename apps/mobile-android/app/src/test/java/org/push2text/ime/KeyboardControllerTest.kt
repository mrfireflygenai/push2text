package org.push2text.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.push2text.ime.core.KeyboardController
import org.push2text.ime.model.AudioCapture
import org.push2text.ime.model.DictationState
import org.push2text.ime.model.MobileReplacementRule
import org.push2text.ime.model.SpeechEngine
import org.push2text.ime.model.TranscriptionOutput
import org.push2text.ime.model.TriggerMode
import java.util.concurrent.Executor

class KeyboardControllerTest {

    private class FakeCapture(private val payload: ByteArray) : AudioCapture {
        var active = false
        override fun start(onRms: (Float) -> Unit): Boolean {
            active = true
            onRms(0.25f)
            return true
        }
        override fun stopAndDrainPcm16Le(): ByteArray {
            active = false
            return payload
        }
        override fun cancel() {
            active = false
        }
    }

    private class FakeEngine(private val text: String) : SpeechEngine {
        override fun transcribePcm16Le(
            pcm16Le: ByteArray,
            rules: List<MobileReplacementRule>,
            allowMultiline: Boolean,
        ): TranscriptionOutput = TranscriptionOutput(
            text = text,
            audioDurationMs = 1000L,
            processingMs = 20L,
            rtf = 0.02f,
            chunks = 1,
        )
        override fun close() = Unit
    }

    @Test
    fun pushToTalkAndToggleFlowsCommitRecognizedText() {
        val committed = mutableListOf<String>()
        val states = mutableListOf<DictationState>()
        val directExecutor = Executor { it.run() }

        val controller = KeyboardController(
            audioCapture = FakeCapture(ByteArray(3200)),
            engineProvider = { FakeEngine("Тест пройден.") },
            rulesProvider = { emptyList() },
            workerExecutor = directExecutor,
            onStateChanged = { states += it },
            onCommitText = { committed += it },
        )

        controller.triggerMode = TriggerMode.PUSH_TO_TALK
        controller.onDictatePressDown()
        assertTrue(controller.currentState() is DictationState.Recording)
        controller.onDictatePressUp()
        assertEquals(listOf("Тест пройден."), committed)
        assertTrue(controller.currentState() is DictationState.Idle)

        controller.triggerMode = TriggerMode.TOGGLE
        controller.onDictateTap()
        assertTrue(controller.currentState() is DictationState.Recording)
        controller.onDictateTap()
        assertEquals(listOf("Тест пройден.", "Тест пройден."), committed)
        assertTrue(states.any { it is DictationState.Transcribing })
    }
}
