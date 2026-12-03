package org.push2text.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.push2text.ime.core.AudioChunkBuffer

class AudioChunkBufferTest {

    @Test
    fun enforcesMaxDurationAndComputesDuration() {
        val buf = AudioChunkBuffer(sampleRateHz = 16_000, maxDurationSeconds = 1)
        val halfSec = ByteArray(16_000) { 1 }
        assertTrue(buf.append(halfSec, halfSec.size))
        assertEquals(500L, buf.durationMs())

        assertTrue(buf.append(halfSec, halfSec.size))
        assertEquals(1000L, buf.durationMs())

        assertFalse(buf.append(halfSec, halfSec.size))
        val out = buf.snapshotAndClear()
        assertEquals(32_000, out.size)
        assertEquals(0, buf.sizeBytes())
    }

    @Test
    fun computesPcm16FallbackRms() {
        assertEquals(0f, AudioChunkBuffer.computePcm16RmsFallback(ByteArray(0)), 1e-6f)
        // 16384 in LE is [0x00, 0x40] -> 0.5 amplitude
        val sample = byteArrayOf(0x00, 0x40, 0x00, 0x40)
        assertEquals(0.5f, AudioChunkBuffer.computePcm16RmsFallback(sample), 1e-4f)
    }
}
