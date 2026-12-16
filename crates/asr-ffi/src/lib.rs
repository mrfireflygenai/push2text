//! UniFFI bindings over `asr-core` for Push2Text mobile keyboards (Android / iOS).
//!
//! Privacy invariant: this crate never prints or logs recognized text.

mod audio_utils;

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use asr_core::{
    apply_replacements, sanitize_for_paste, sha256_file, validate_onnx_model, AsrConfig,
    AsrEngine, AsrError, ReplacementRule, TranscriptionResult,
};

uniffi::setup_scaffolding!();

/// Configuration passed from Kotlin / Swift to initialize `Push2TextEngine`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAsrConfig {
    pub model_dir: String,
    pub vad_model_path: Option<String>,
    pub ort_dylib_path: Option<String>,
    pub intra_op_threads: u32,
    pub expected_model_sha256: Option<String>,
    pub expected_weights_sha256: Option<String>,
    pub expected_vad_sha256: Option<String>,
}

/// User-defined text replacement rule applied after CTC decoding.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiReplacementRule {
    pub pattern: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub strip_trailing_period: bool,
}

/// Result and timing metrics for a single mobile dictation pass.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiTranscriptionResult {
    pub text: String,
    pub audio_duration_ms: u64,
    pub vad_ms: u64,
    pub features_ms: u64,
    pub infer_ms: u64,
    pub processing_ms: u64,
    pub rtf: f32,
    pub chunks: u32,
}

/// Result of pre-validating a local model directory before loading ONNX Runtime.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiModelValidation {
    pub valid: bool,
    pub external_data_files: Vec<String>,
    pub model_sha256: String,
}

/// Structured error surfaced cleanly to Kotlin exceptions and Swift `Error`.
#[derive(Debug, PartialEq, Eq, uniffi::Error)]
pub enum FfiAsrError {
    Io {
        message: String,
    },
    Ort {
        message: String,
    },
    OrtLibraryNotFound {
        message: String,
    },
    InvalidModel {
        message: String,
    },
    UnsafeExternalData {
        message: String,
    },
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    InvalidVocab {
        message: String,
    },
    InvalidAudio {
        message: String,
    },
    EnginePoisoned {
        message: String,
    },
}

impl fmt::Display for FfiAsrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { message } => write!(f, "I/O error: {message}"),
            Self::Ort { message } => write!(f, "ONNX Runtime error: {message}"),
            Self::OrtLibraryNotFound { message } => {
                write!(f, "ONNX Runtime library not found: {message}")
            }
            Self::InvalidModel { message } => write!(f, "Invalid ONNX model: {message}"),
            Self::UnsafeExternalData { message } => {
                write!(f, "Unsafe ONNX external_data reference: {message}")
            }
            Self::ChecksumMismatch {
                path,
                expected,
                actual,
            } => write!(
                f,
                "SHA-256 checksum mismatch for {path}: expected {expected}, got {actual}"
            ),
            Self::InvalidVocab { message } => write!(f, "Invalid vocabulary: {message}"),
            Self::InvalidAudio { message } => write!(f, "Invalid audio input: {message}"),
            Self::EnginePoisoned { message } => write!(f, "Engine lock poisoned: {message}"),
        }
    }
}

impl std::error::Error for FfiAsrError {}

impl From<AsrError> for FfiAsrError {
    fn from(err: AsrError) -> Self {
        match err {
            AsrError::Io(e) => Self::Io {
                message: e.to_string(),
            },
            AsrError::Ort(message) => Self::Ort { message },
            AsrError::OrtLibraryNotFound(message) => Self::OrtLibraryNotFound { message },
            AsrError::Transcribe(message) => Self::InvalidModel { message },
            AsrError::InvalidModel(message) => Self::InvalidModel { message },
            AsrError::UnsafeExternalData(message) => Self::UnsafeExternalData { message },
            AsrError::ChecksumMismatch {
                path,
                expected,
                actual,
            } => Self::ChecksumMismatch {
                path,
                expected,
                actual,
            },
            AsrError::InvalidVocab(message) => Self::InvalidVocab { message },
            AsrError::InvalidAudio(message) => Self::InvalidAudio { message },
        }
    }
}

impl From<FfiReplacementRule> for ReplacementRule {
    fn from(rule: FfiReplacementRule) -> Self {
        Self {
            pattern: rule.pattern,
            replacement: rule.replacement,
            case_sensitive: rule.case_sensitive,
            strip_trailing_period: rule.strip_trailing_period,
        }
    }
}

impl From<TranscriptionResult> for FfiTranscriptionResult {
    fn from(res: TranscriptionResult) -> Self {
        Self {
            text: res.text,
            audio_duration_ms: res.audio_duration_ms,
            vad_ms: res.vad_ms,
            features_ms: res.features_ms,
            infer_ms: res.infer_ms,
            processing_ms: res.processing_ms,
            rtf: res.rtf,
            chunks: res.chunks.min(u32::MAX as usize) as u32,
        }
    }
}

/// Thread-safe stateful offline ASR + VAD engine exposed to mobile keyboards via UniFFI.
#[derive(uniffi::Object)]
pub struct Push2TextEngine {
    inner: Mutex<AsrEngine>,
}

#[uniffi::export]
impl Push2TextEngine {
    /// Validate local ONNX models, verify optional SHA-256 digests, and initialize ORT sessions.
    #[uniffi::constructor]
    pub fn new(config: FfiAsrConfig) -> Result<Arc<Self>, FfiAsrError> {
        let core_cfg = AsrConfig {
            model_dir: PathBuf::from(config.model_dir),
            vad_model_path: config.vad_model_path.map(PathBuf::from),
            ort_dylib_path: config.ort_dylib_path.map(PathBuf::from),
            intra_op_threads: config.intra_op_threads as usize,
            expected_model_sha256: config.expected_model_sha256,
            expected_weights_sha256: config.expected_weights_sha256,
            expected_vad_sha256: config.expected_vad_sha256,
        };
        let engine = AsrEngine::load(&core_cfg)?;
        Ok(Arc::new(Self {
            inner: Mutex::new(engine),
        }))
    }

    /// Transcribe normalized 16 kHz mono f32 PCM samples (`[-1.0, 1.0]`).
    pub fn transcribe_f32(
        &self,
        samples: Vec<f32>,
        rules: Vec<FfiReplacementRule>,
        allow_multiline: bool,
    ) -> Result<FfiTranscriptionResult, FfiAsrError> {
        let core_rules: Vec<ReplacementRule> = rules.into_iter().map(Into::into).collect();
        let mut guard = self.inner.lock().map_err(|_| FfiAsrError::EnginePoisoned {
            message: "ASR engine mutex poisoned".to_string(),
        })?;
        let res = guard.transcribe(&samples, &core_rules, allow_multiline)?;
        Ok(res.into())
    }

    /// Transcribe 16 kHz mono little-endian signed 16-bit PCM bytes (standard Android AudioRecord format).
    pub fn transcribe_pcm16_le(
        &self,
        pcm16_le: Vec<u8>,
        rules: Vec<FfiReplacementRule>,
        allow_multiline: bool,
    ) -> Result<FfiTranscriptionResult, FfiAsrError> {
        let samples = audio_utils::pcm16_le_to_f32(&pcm16_le)
            .map_err(|message| FfiAsrError::InvalidAudio { message })?;
        self.transcribe_f32(samples, rules, allow_multiline)
    }

    /// Resample mono f32 PCM audio from `sample_rate` Hz (8000..=192000) to 16 kHz and transcribe.
    pub fn transcribe_f32_with_sample_rate(
        &self,
        samples: Vec<f32>,
        sample_rate: u32,
        rules: Vec<FfiReplacementRule>,
        allow_multiline: bool,
    ) -> Result<FfiTranscriptionResult, FfiAsrError> {
        let resampled = audio_utils::resample_to_16k(&samples, sample_rate)
            .map_err(|message| FfiAsrError::InvalidAudio { message })?;
        self.transcribe_f32(resampled, rules, allow_multiline)
    }
}

/// Validate a local ASR model directory (`model.onnx` external_data safety, `vocab.txt`, and SHA-256).
#[uniffi::export]
pub fn validate_model_dir(model_dir: String) -> Result<FfiModelValidation, FfiAsrError> {
    let dir = PathBuf::from(model_dir);
    let model_path = dir.join("model.onnx");
    let vocab_path = dir.join("vocab.txt");

    let external_data_files = validate_onnx_model(&model_path, &dir)?;
    if !vocab_path.is_file() {
        return Err(FfiAsrError::InvalidVocab {
            message: format!("vocab.txt not found in {}", dir.display()),
        });
    }
    let model_sha256 = sha256_file(&model_path)?;
    Ok(FfiModelValidation {
        valid: true,
        external_data_files,
        model_sha256,
    })
}

/// Apply Push2Text replacement rules directly without instantiating an engine.
#[uniffi::export]
pub fn apply_text_replacements(text: String, rules: Vec<FfiReplacementRule>) -> String {
    let core_rules: Vec<ReplacementRule> = rules.into_iter().map(Into::into).collect();
    apply_replacements(&text, &core_rules)
}

/// Sanitize text for insertion (collapses newlines to spaces unless `allow_multiline` is true).
#[uniffi::export]
pub fn sanitize_text(text: String, allow_multiline: bool) -> String {
    sanitize_for_paste(&text, allow_multiline)
}

/// Compute live RMS meter level `[0.0, 1.0]` from little-endian 16-bit PCM bytes.
#[uniffi::export]
pub fn compute_pcm16_rms(pcm16_le: Vec<u8>) -> f32 {
    audio_utils::compute_pcm16_le_rms(&pcm16_le)
}

/// Compute live RMS meter level `[0.0, 1.0]` from normalized f32 samples.
#[uniffi::export]
pub fn compute_f32_rms(samples: Vec<f32>) -> f32 {
    audio_utils::compute_f32_rms(&samples)
}

/// Return the Push2Text FFI crate version string.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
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
        let dir = std::env::temp_dir().join(format!("push2text-ffi-test-{label}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn encode_len_prefixed_field(field_number: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let tag = (field_number << 3) | 2;
        encode_varint(tag as u64, &mut out);
        encode_varint(payload.len() as u64, &mut out);
        out.extend_from_slice(payload);
        out
    }

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                break;
            } else {
                out.push(byte | 0x80);
            }
        }
    }

    #[test]
    fn exported_text_helpers_and_version_work() {
        assert!(!core_version().is_empty());

        let rules = vec![FfiReplacementRule {
            pattern: "гигаам".to_string(),
            replacement: "GigaAM".to_string(),
            case_sensitive: false,
            strip_trailing_period: false,
        }];
        assert_eq!(apply_text_replacements("Гигаам.".to_string(), rules), "GigaAM");
        assert_eq!(
            sanitize_text("Первая\nВторая".to_string(), false),
            "Первая Вторая"
        );
        assert_eq!(
            sanitize_text("Первая\nВторая".to_string(), true),
            "Первая\nВторая"
        );
    }

    #[test]
    fn exported_rms_helpers_match_expected_values() {
        assert_eq!(compute_f32_rms(vec![]), 0.0);
        assert!((compute_f32_rms(vec![0.5, -0.5]) - 0.5).abs() < 1e-6);

        let mut pcm = Vec::new();
        pcm.extend_from_slice(&16384i16.to_le_bytes());
        pcm.extend_from_slice(&(-16384i16).to_le_bytes());
        assert!((compute_pcm16_rms(pcm) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn validate_model_dir_rejects_missing_and_path_traversal_onnx() {
        let missing = validate_model_dir("/nonexistent/push2text/model/dir".to_string());
        assert!(matches!(missing, Err(FfiAsrError::Io { .. })));

        // Craft a minimal ModelProto -> GraphProto -> TensorProto -> StringStringEntryProto
        // with external_data location = "../../etc/passwd".
        let dir = unique_temp_dir("traversal");
        let entry = [
            encode_len_prefixed_field(1, b"location"),
            encode_len_prefixed_field(2, b"../../etc/passwd"),
        ]
        .concat();
        let tensor = encode_len_prefixed_field(13, &entry);
        let graph = encode_len_prefixed_field(5, &tensor);
        let model = encode_len_prefixed_field(7, &graph);

        fs::write(dir.join("model.onnx"), &model).unwrap();
        fs::write(dir.join("vocab.txt"), "<s>\n").unwrap();

        let res = validate_model_dir(dir.to_string_lossy().to_string());
        let _ = fs::remove_dir_all(&dir);
        assert!(
            matches!(res, Err(FfiAsrError::UnsafeExternalData { .. })),
            "expected UnsafeExternalData, got {res:?}"
        );
    }
}
