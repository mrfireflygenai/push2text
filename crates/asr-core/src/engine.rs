//! High-level ASR + VAD engine managing ONNX Runtime sessions and transcription.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use ort::environment::Environment;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::TensorRef;

use crate::error::AsrError;
use crate::features::{MelExtractor, N_MELS, SAMPLE_RATE};
use crate::onnx_guard::{validate_onnx_model, verify_sha256};
use crate::vad::{split_audio_chunks_rms, SileroVad};
use crate::vocab::Vocab;
use crate::{
    apply_replacements, merge_chunk_texts, sanitize_for_paste, ReplacementRule,
    TranscriptionResult,
};

static ORT_ENV: Mutex<Option<Environment>> = Mutex::new(None);

fn default_ort_lib_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "onnxruntime.dll"
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        "libonnxruntime.dylib"
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(target_os = "ios")))]
    {
        "libonnxruntime.so"
    }
}

fn resolve_ort_dylib_path(explicit: Option<&Path>) -> Result<PathBuf, AsrError> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(AsrError::OrtLibraryNotFound(format!(
            "configured ORT library does not exist: {}",
            p.display()
        )));
    }

    if let Ok(env_path) = std::env::var("ORT_DYLIB_PATH") {
        let p = PathBuf::from(&env_path);
        if p.is_file() {
            return Ok(p);
        }
        return Err(AsrError::OrtLibraryNotFound(format!(
            "ORT_DYLIB_PATH does not exist: {env_path}"
        )));
    }

    let lib_name = default_ort_lib_name();
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            for candidate in [
                exe_dir.join(lib_name),
                exe_dir.join("lib").join(lib_name),
                exe_dir.join("resources").join(lib_name),
            ] {
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }

    // Fallback to dynamic linker search path (LD_LIBRARY_PATH / system lib dirs).
    Ok(PathBuf::from(lib_name))
}

pub(crate) fn get_or_init_env(explicit_ort_lib: Option<&Path>) -> Result<Environment, AsrError> {
    let mut guard = ORT_ENV
        .lock()
        .map_err(|_| AsrError::Ort("ORT environment mutex poisoned".to_string()))?;
    if let Some(env) = guard.as_ref() {
        return Ok(env.clone());
    }

    let dylib_path = resolve_ort_dylib_path(explicit_ort_lib)?;
    let builder = ort::init_from(&dylib_path).map_err(|e| {
        AsrError::OrtLibraryNotFound(format!(
            "failed to load ONNX Runtime from '{}': {e}",
            dylib_path.display()
        ))
    })?;
    let env = builder
        .with_name("push2text")
        .with_telemetry(false)
        .build()
        .map_err(|e| AsrError::Ort(e.to_string()))?;

    *guard = Some(env.clone());
    Ok(env)
}

/// Configuration for the local ASR + VAD pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsrConfig {
    /// Directory containing `model.onnx`, `model.weights`, and `vocab.txt`.
    pub model_dir: PathBuf,
    /// Optional path to `silero_vad.onnx`. When `None`, falls back to RMS chunking.
    pub vad_model_path: Option<PathBuf>,
    /// Optional explicit path to `libonnxruntime.so` / `onnxruntime.dll` / `libonnxruntime.dylib`.
    pub ort_dylib_path: Option<PathBuf>,
    /// Number of intra-op CPU threads (`0` = automatic).
    pub intra_op_threads: usize,
    /// Optional expected SHA-256 hex digest for `model.onnx`.
    pub expected_model_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for external weights (e.g. `model.weights`).
    pub expected_weights_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for `silero_vad.onnx`.
    pub expected_vad_sha256: Option<String>,
}

/// Stateful offline CPU ASR + VAD engine.
pub struct AsrEngine {
    asr_session: Session,
    vad: Option<SileroVad>,
    mel: MelExtractor,
    vocab: Vocab,
}

impl AsrEngine {
    /// Validate models, optionally check SHA-256 digests, and initialize ONNX Runtime sessions.
    pub fn load(config: &AsrConfig) -> Result<Self, AsrError> {
        let model_path = config.model_dir.join("model.onnx");
        let vocab_path = config.model_dir.join("vocab.txt");

        let external_locs = validate_onnx_model(&model_path, &config.model_dir)?;
        if let Some(expected) = config.expected_model_sha256.as_deref() {
            verify_sha256(&model_path, expected)?;
        }
        if let Some(expected_weights) = config.expected_weights_sha256.as_deref() {
            if let Some(first_loc) = external_locs.first() {
                verify_sha256(&config.model_dir.join(first_loc), expected_weights)?;
            } else {
                let fallback_weights = config.model_dir.join("model.weights");
                if fallback_weights.is_file() {
                    verify_sha256(&fallback_weights, expected_weights)?;
                }
            }
        }

        let vocab = Vocab::from_file(&vocab_path)?;
        let env = get_or_init_env(config.ort_dylib_path.as_deref())?;

        let asr_session = Session::builder(&env)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .with_inter_threads(1)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .with_intra_threads(config.intra_op_threads)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .commit_from_file(&model_path)
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        let vad = match config.vad_model_path.as_deref() {
            Some(vad_path) => {
                if let Some(expected_vad) = config.expected_vad_sha256.as_deref() {
                    verify_sha256(vad_path, expected_vad)?;
                }
                Some(SileroVad::load(&env, vad_path)?)
            }
            None => None,
        };

        Ok(Self {
            asr_session,
            vad,
            mel: MelExtractor::new(),
            vocab,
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

        let mut features_ms = 0.0_f64;
        let mut infer_ms = 0.0_f64;
        let mut chunk_texts: Vec<(String, bool)> = Vec::with_capacity(chunks.len());

        for chunk in &chunks {
            if chunk.samples.is_empty() {
                continue;
            }
            let t0 = Instant::now();
            let (n_frames, feats) = self.mel.extract(&chunk.samples);
            let t1 = Instant::now();

            let signal_ref = TensorRef::from_array_view(([1usize, N_MELS, n_frames], feats.as_slice()))
                .map_err(|e| AsrError::Ort(e.to_string()))?;
            let length_arr = [n_frames as i64];
            let length_ref = TensorRef::from_array_view(([1usize], length_arr.as_slice()))
                .map_err(|e| AsrError::Ort(e.to_string()))?;

            let outputs = self
                .asr_session
                .run(ort::inputs![
                    "audio_signal" => signal_ref,
                    "length" => length_ref
                ])
                .map_err(|e| AsrError::Ort(e.to_string()))?;

            let (shape, logits) = outputs["logits"]
                .try_extract_tensor::<f32>()
                .map_err(|e| AsrError::Ort(e.to_string()))?;
            let t2 = Instant::now();

            features_ms += (t1 - t0).as_secs_f64() * 1000.0;
            infer_ms += (t2 - t1).as_secs_f64() * 1000.0;

            let (steps, vocab_size) = match shape.len() {
                2 => (shape[0] as usize, shape[1] as usize),
                3 => (shape[1] as usize, shape[2] as usize),
                other => {
                    return Err(AsrError::InvalidModel(format!(
                        "unexpected logits rank {other}"
                    )))
                }
            };

            let decoded = self.vocab.decode_ctc(logits, steps, vocab_size);
            if !decoded.is_empty() {
                chunk_texts.push((decoded, chunk.overlapped_prev));
            }
        }

        let joined = merge_chunk_texts(&chunk_texts);
        let replaced = apply_replacements(&joined, rules);
        let final_text = sanitize_for_paste(&replaced, allow_multiline);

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
