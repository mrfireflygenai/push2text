package org.push2text.ime.core

import java.io.ByteArrayOutputStream
import kotlin.math.sqrt

/**
 * Bounded in-memory buffer for 16 kHz mono 16-bit signed PCM audio.
 */
class AudioChunkBuffer(
    private val sampleRateHz: Int = 16_000,
    maxDurationSeconds: Int = 120,
) {
    private val maxBytes: Int = sampleRateHz * 2 * maxDurationSeconds
    private val buffer = ByteArrayOutputStream(32_768)
    private val lock = Any()

    fun append(chunk: ByteArray, length: Int): Boolean {
        if (length <= 0) return true
        val clampedLen = length.coerceAtMost(chunk.size)
        synchronized(lock) {
            val remaining = maxBytes - buffer.size()
            if (remaining <= 0) return false
            val toWrite = clampedLen.coerceAtMost(remaining)
            // Keep 2-byte sample alignment
            val aligned = toWrite - (toWrite % 2)
            if (aligned <= 0) return false
            buffer.write(chunk, 0, aligned)
            return aligned == clampedLen
        }
    }

    fun snapshotAndClear(): ByteArray = synchronized(lock) {
        val data = buffer.toByteArray()
        buffer.reset()
        data
    }

    fun clear() = synchronized(lock) {
        buffer.reset()
    }

    fun sizeBytes(): Int = synchronized(lock) { buffer.size() }

    fun durationMs(): Long = synchronized(lock) {
        val samples = buffer.size() / 2L
        (samples * 1000L) / sampleRateHz.toLong()
    }

    companion object {
        fun computePcm16RmsFallback(pcm16Le: ByteArray): Float {
            val sampleCount = pcm16Le.size / 2
            if (sampleCount == 0) return 0f
            var sumSq = 0.0
            var i = 0
            while (i + 1 < pcm16Le.size) {
                val lo = pcm16Le[i].toInt() and 0xFF
                val hi = pcm16Le[i + 1].toInt() shl 8
                val sample = (hi or lo).toShort().toDouble() / 32768.0
                sumSq += sample * sample
                i += 2
            }
            return sqrt(sumSq / sampleCount.toDouble()).toFloat().coerceIn(0f, 1f)
        }
    }
}
