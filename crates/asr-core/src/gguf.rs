//! Desktop GGUF ASR engine backed by `transcribe.cpp` / `ggml` (CPU-only).
//!
//! This backend loads the community fine-tuned `GigaAM-Dev-Q8_0.gguf` model and
//! runs end-to-end RNN-T inference directly on the CPU. It is feature-gated
//! behind the `gguf` Cargo feature so mobile UniFFI builds keep the ONNX ASR
//! path in [`crate::engine`]. Silero VAD segmentation (ONNX) is shared with the
//! existing pipeline.

use std::path::{Path, PathBuf};
use std::time::Instant;

use transcribe_cpp::{Backend, Model, ModelOptions, RunOptions, Session, SessionOptions};

use crate::engine::get_or_init_env;
use crate::error::AsrError;
use crate::features::SAMPLE_RATE;
use crate::onnx_guard::verify_sha256;
use crate::vad::{split_audio_chunks_rms, SileroVad};
use crate::{
    apply_replacements, merge_chunk_texts, sanitize_for_paste, ReplacementRule, TranscriptionResult,
};

/// Expected file name inside the desktop model directory.
pub const GGUF_MODEL_FILENAME: &str = "GigaAM-Dev-Q8_0.gguf";

/// SHA-256 digest of the pinned `GigaAM-Dev-Q8_0.gguf` model
/// (`alesha-pro/GigaAM-Dev-GGUF`).
pub const GGUF_MODEL_SHA256: &str =
    "058bf20a7e3ad2184b25178aa4ec00fcaf6f7622d4563641521d0e98f6b7448b";

/// Resolve the GGUF model path inside a model directory.
pub fn resolve_gguf_model_path(model_dir: &Path) -> PathBuf {
    model_dir.join(GGUF_MODEL_FILENAME)
}

/// Configuration for the GGUF desktop ASR + VAD pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GgufAsrConfig {
    /// Directory containing `GigaAM-Dev-Q8_0.gguf`.
    pub model_dir: PathBuf,
    /// Optional path to `silero_vad.onnx`. When `None`, falls back to RMS chunking.
    pub vad_model_path: Option<PathBuf>,
    /// Optional explicit path to `libonnxruntime.so` / `onnxruntime.dll` / `libonnxruntime.dylib`
    /// (needed only when Silero VAD is enabled).
    pub ort_dylib_path: Option<PathBuf>,
    /// Number of CPU threads (`0` = library default).
    pub intra_op_threads: usize,
    /// Optional expected SHA-256 hex digest for `GigaAM-Dev-Q8_0.gguf`.
    pub expected_model_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for `silero_vad.onnx`.
    pub expected_vad_sha256: Option<String>,
}

/// Stateful offline CPU GGUF ASR + VAD engine.
pub struct GgufAsrEngine {
    // Kept alongside the session so the model handle remains explicit; `Session`
    // also holds an internal Arc to the native model.
    _model: Model,
    session: Session,
    vad: Option<SileroVad>,
}

impl GgufAsrEngine {
    /// Validate the GGUF model, optionally check SHA-256 digests, and initialize
    /// the transcribe.cpp CPU session (and optional Silero VAD session).
    pub fn load(config: &GgufAsrConfig) -> Result<Self, AsrError> {
        let model_path = resolve_gguf_model_path(&config.model_dir);
        if !model_path.is_file() {
            return Err(AsrError::InvalidModel(format!(
                "GGUF model not found: {}",
                model_path.display()
            )));
        }
        if let Some(expected) = config.expected_model_sha256.as_deref() {
            verify_sha256(&model_path, expected)?;
        }

        // Keep the native library quiet (including stderr diagnostics) so
        // desktop builds never risk logging dictation-adjacent data.
        transcribe_cpp::disable_logging();

        let model_opts = ModelOptions {
            backend: Backend::Cpu,
            ..ModelOptions::default()
        };
        let model = Model::load_with(&model_path, &model_opts).map_err(|e| {
            AsrError::Transcribe(format!(
                "failed to load GGUF model {}: {e}",
                model_path.display()
            ))
        })?;

        let caps = model.capabilities().map_err(|e| {
            AsrError::Transcribe(format!("failed to query model capabilities: {e}"))
        })?;
        if caps.native_sample_rate != SAMPLE_RATE as i32 {
            return Err(AsrError::InvalidModel(format!(
                "unsupported model sample rate {} Hz (expected {SAMPLE_RATE} Hz)",
                caps.native_sample_rate
            )));
        }

        let n_threads = i32::try_from(config.intra_op_threads).unwrap_or(i32::MAX);
        let session_opts = SessionOptions {
            n_threads,
            ..SessionOptions::default()
        };
        let session = model.session_with(&session_opts).map_err(|e| {
            AsrError::Transcribe(format!("failed to create transcription session: {e}"))
        })?;

        let vad = match config.vad_model_path.as_deref() {
            Some(vad_path) => {
                if let Some(expected_vad) = config.expected_vad_sha256.as_deref() {
                    verify_sha256(vad_path, expected_vad)?;
                }
                let env = get_or_init_env(config.ort_dylib_path.as_deref())?;
                Some(SileroVad::load(&env, vad_path)?)
            }
            None => None,
        };

        Ok(Self {
            _model: model,
            session,
            vad,
        })
    }

    /// Transcribe 16 kHz mono float32 PCM samples in `[-1.0, 1.0]`.
    pub fn transcribe(
        &mut self,
        audio_16k: &[f32],
        rules: &[ReplacementRule],
        allow_multiline: bool,
    ) -> Result<TranscriptionResult, AsrError> {
        let audio_duration_ms = ((audio_16k.len() as u64) * 1000) / (SAMPLE_RATE as u64);
        if audio_16k.is_empty() {
            return Ok(TranscriptionResult {
                text: String::new(),
                audio_duration_ms: 0,
                vad_ms: 0,
                features_ms: 0,
                infer_ms: 0,
                processing_ms: 0,
                rtf: 0.0,
                chunks: 0,
            });
        }

        let t_vad_start = Instant::now();
        let chunks = match self.vad.as_mut() {
            Some(vad) => vad.trim_and_chunk(audio_16k)?,
            None => split_audio_chunks_rms(audio_16k),
        };
        let vad_ms = t_vad_start.elapsed().as_secs_f64() * 1000.0;

        let mut infer_ms = 0.0_f64;
        let mut chunk_texts: Vec<(String, bool)> = Vec::with_capacity(chunks.len());

        let run_opts = RunOptions::default();

        for chunk in &chunks {
            if chunk.samples.is_empty() {
                continue;
            }
            let t0 = Instant::now();
            let transcript = self
                .session
                .run(&chunk.samples, &run_opts)
                .map_err(|e| AsrError::Transcribe(format!("transcription failed: {e}")))?;
            infer_ms += t0.elapsed().as_secs_f64() * 1000.0;

            let decoded = transcript.text.trim();
            if !decoded.is_empty() {
                chunk_texts.push((decoded.to_string(), chunk.overlapped_prev));
            }
        }

        let joined = merge_chunk_texts(&chunk_texts);
        let replaced = apply_replacements(&joined, rules);
        let final_text = sanitize_for_paste(&replaced, allow_multiline);

        // Feature extraction happens inside transcribe.cpp; report 0 for the
        // Rust-side feature stage to keep the result schema stable.
        let features_ms = 0.0_f64;
        let processing_ms = vad_ms + features_ms + infer_ms;
        let rtf = if audio_duration_ms > 0 {
            (processing_ms / (audio_duration_ms as f64)) as f32
        } else {
            0.0
        };

        Ok(TranscriptionResult {
            text: final_text,
            audio_duration_ms,
            vad_ms: vad_ms.round() as u64,
            features_ms: features_ms.round() as u64,
            infer_ms: infer_ms.round() as u64,
            processing_ms: processing_ms.round() as u64,
            rtf,
            chunks: chunks.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("push2text-gguf-test-{label}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn base_config(model_dir: PathBuf) -> GgufAsrConfig {
        GgufAsrConfig {
            model_dir,
            vad_model_path: None,
            ort_dylib_path: None,
            intra_op_threads: 0,
            expected_model_sha256: None,
            expected_vad_sha256: None,
        }
    }

    #[test]
    fn resolves_expected_model_filename() {
        let path = resolve_gguf_model_path(Path::new("/opt/models/asr"));
        assert_eq!(path, Path::new("/opt/models/asr/GigaAM-Dev-Q8_0.gguf"));
    }

    #[test]
    fn missing_gguf_model_is_reported() {
        let dir = unique_temp_dir("missing");
        let err = GgufAsrEngine::load(&base_config(dir.clone()))
            .err()
            .expect("missing model should fail");
        let _ = fs::remove_dir_all(&dir);
        assert!(matches!(err, AsrError::InvalidModel(_)));
        assert!(err.to_string().contains(GGUF_MODEL_FILENAME));
    }

    #[test]
    fn sha256_mismatch_is_rejected_before_model_load() {
        let dir = unique_temp_dir("sha");
        fs::write(dir.join(GGUF_MODEL_FILENAME), b"not-a-real-gguf").unwrap();
        let mut cfg = base_config(dir.clone());
        cfg.expected_model_sha256 = Some("0".repeat(64));
        let err = GgufAsrEngine::load(&cfg)
            .err()
            .expect("checksum mismatch should fail");
        let _ = fs::remove_dir_all(&dir);
        assert!(matches!(err, AsrError::ChecksumMismatch { .. }));
    }
}
