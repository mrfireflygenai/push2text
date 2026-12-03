package org.push2text.ime.model

enum class TriggerMode {
    PUSH_TO_TALK,
    TOGGLE,
}

sealed class DictationState {
    data object Idle : DictationState()
    data class Recording(val rms: Float) : DictationState()
    data object Transcribing : DictationState()
    data class Error(val message: String) : DictationState()
}

data class MobileReplacementRule(
    val pattern: String,
    val replacement: String,
    val caseSensitive: Boolean = false,
    val stripTrailingPeriod: Boolean = false,
)

data class TranscriptionOutput(
    val text: String,
    val audioDurationMs: Long,
    val processingMs: Long,
    val rtf: Float,
    val chunks: Int,
)

interface SpeechEngine : AutoCloseable {
    fun transcribePcm16Le(
        pcm16Le: ByteArray,
        rules: List<MobileReplacementRule>,
        allowMultiline: Boolean,
    ): TranscriptionOutput
}

interface AudioCapture {
    fun start(onRms: (Float) -> Unit): Boolean
    fun stopAndDrainPcm16Le(): ByteArray
    fun cancel()
}

object TextCommitFormatter {
    private val noLeadingSpaceChars = setOf('.', ',', '!', '?', ':', ';', ')', ']', '}', '»', '…')
    private val noTrailingSpaceBeforeNewText = setOf('(', '[', '{', '«', '"', '\'', '\n', '\r', '\t')

    /**
     * Prepends a single space when inserting dictated words directly after existing word characters.
     */
    fun formatForInsertion(beforeCursor: CharSequence?, newText: String): String {
        val trimmed = newText.trim()
        if (trimmed.isEmpty()) return ""
        val firstChar = trimmed.first()
        if (firstChar in noLeadingSpaceChars) {
            return trimmed
        }

        val prev = beforeCursor?.lastOrNull() ?: return trimmed
        if (prev.isWhitespace() || prev in noTrailingSpaceBeforeNewText) {
            return trimmed
        }
        return " $trimmed"
    }
}
