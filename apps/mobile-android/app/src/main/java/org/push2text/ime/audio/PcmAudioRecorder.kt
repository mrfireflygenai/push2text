package org.push2text.ime.audio

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import org.push2text.ime.core.AudioChunkBuffer
import org.push2text.ime.ffi.computePcm16Rms
import org.push2text.ime.model.AudioCapture
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Captures 16 kHz mono 16-bit PCM microphone audio locally with zero network egress.
 */
class PcmAudioRecorder : AudioCapture {
    private val sampleRateHz = 16_000
    private val channelConfig = AudioFormat.CHANNEL_IN_MONO
    private val audioFormat = AudioFormat.ENCODING_PCM_16BIT

    private val buffer = AudioChunkBuffer(sampleRateHz = sampleRateHz, maxDurationSeconds = 120)
    private val isRecording = AtomicBoolean(false)

    @Volatile
    private var audioRecord: AudioRecord? = null

    @Volatile
    private var captureThread: Thread? = null

    @SuppressLint("MissingPermission")
    override fun start(onRms: (Float) -> Unit): Boolean {
        if (isRecording.get()) return false

        val minBuf = AudioRecord.getMinBufferSize(sampleRateHz, channelConfig, audioFormat)
            .coerceAtLeast(3200)
        val record = runCatching {
            AudioRecord(
                MediaRecorder.AudioSource.VOICE_RECOGNITION,
                sampleRateHz,
                channelConfig,
                audioFormat,
                minBuf * 2,
            )
        }.getOrNull() ?: return false

        if (record.state != AudioRecord.STATE_INITIALIZED) {
            record.release()
            return false
        }

        buffer.clear()
        audioRecord = record
        isRecording.set(true)

        return try {
            record.startRecording()
            val t = Thread({
                val chunk = ByteArray(1600) // ~50 ms at 16 kHz mono 16-bit
                while (isRecording.get()) {
                    val read = record.read(chunk, 0, chunk.size)
                    if (read > 0) {
                        val copy = if (read == chunk.size) chunk else chunk.copyOf(read)
                        buffer.append(copy, read)
                        val rms = runCatching { computePcm16Rms(copy) }
                            .getOrElse { AudioChunkBuffer.computePcm16RmsFallback(copy) }
                        onRms(rms)
                    }
                }
            }, "push2text-audio-capture")
            captureThread = t
            t.start()
            true
        } catch (_: Throwable) {
            isRecording.set(false)
            runCatching { record.release() }
            audioRecord = null
            false
        }
    }

    override fun stopAndDrainPcm16Le(): ByteArray {
        stopInternal()
        return buffer.snapshotAndClear()
    }

    override fun cancel() {
        stopInternal()
        buffer.clear()
    }

    private fun stopInternal() {
        isRecording.set(false)
        val record = audioRecord
        audioRecord = null
        runCatching { record?.stop() }
        runCatching { captureThread?.join(400) }
        captureThread = null
        runCatching { record?.release() }
    }
}
