package org.push2text.ime.engine

import android.content.Context
import org.push2text.ime.ffi.FfiAsrConfig
import org.push2text.ime.ffi.FfiAsrException
import org.push2text.ime.ffi.FfiModelValidation
import org.push2text.ime.ffi.FfiReplacementRule
import org.push2text.ime.ffi.Push2TextEngine
import org.push2text.ime.ffi.coreVersion
import org.push2text.ime.ffi.validateModelDir
import org.push2text.ime.model.MobileReplacementRule
import org.push2text.ime.model.SpeechEngine
import org.push2text.ime.model.TranscriptionOutput
import java.io.File

class Push2TextFfiEngine(private val nativeEngine: Push2TextEngine) : SpeechEngine {

    override fun transcribePcm16Le(
        pcm16Le: ByteArray,
        rules: List<MobileReplacementRule>,
        allowMultiline: Boolean,
    ): TranscriptionOutput {
        val ffiRules = rules.map {
            FfiReplacementRule(
                pattern = it.pattern,
                replacement = it.replacement,
                caseSensitive = it.caseSensitive,
                stripTrailingPeriod = it.stripTrailingPeriod,
            )
        }
        val res = nativeEngine.transcribePcm16Le(pcm16Le, ffiRules, allowMultiline)
        return TranscriptionOutput(
            text = res.text,
            audioDurationMs = res.audioDurationMs.toLong(),
            processingMs = res.processingMs.toLong(),
            rtf = res.rtf,
            chunks = res.chunks.toInt(),
        )
    }

    override fun close() {
        nativeEngine.close()
    }
}

class ModelManager(private val context: Context) {

    fun asrModelDir(): File = File(context.filesDir, "models/asr")

    fun vadModelFile(): File = File(context.filesDir, "models/vad/silero_vad.onnx")

    fun ortLibraryFile(): File = File(context.applicationInfo.nativeLibraryDir, "libonnxruntime.so")

    fun validateLocalModels(): Result<FfiModelValidation> = runCatching {
        validateModelDir(asrModelDir().absolutePath)
    }

    fun ffiCoreVersion(): String = runCatching { coreVersion() }.getOrElse { "unavailable" }

    fun loadEngine(intraOpThreads: UInt = 4u): Result<SpeechEngine> = runCatching {
        val asrDir = asrModelDir()
        val vadFile = vadModelFile()
        val ortLib = ortLibraryFile()

        val config = FfiAsrConfig(
            modelDir = asrDir.absolutePath,
            vadModelPath = if (vadFile.isFile) vadFile.absolutePath else null,
            ortDylibPath = if (ortLib.isFile) ortLib.absolutePath else null,
            intraOpThreads = intraOpThreads,
            expectedModelSha256 = null,
            expectedWeightsSha256 = null,
            expectedVadSha256 = null,
        )
        try {
            Push2TextFfiEngine(Push2TextEngine(config))
        } catch (e: FfiAsrException) {
            throw IllegalStateException(e.message ?: "Failed to initialize offline ASR engine", e)
        }
    }
}
