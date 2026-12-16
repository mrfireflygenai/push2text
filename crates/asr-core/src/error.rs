//! Error types for `asr-core`.

use std::fmt;

/// Errors returned by model loading, validation, audio preprocessing, and inference.
#[derive(Debug)]
pub enum AsrError {
    Io(std::io::Error),
    Ort(String),
    OrtLibraryNotFound(String),
    Transcribe(String),
    InvalidModel(String),
    UnsafeExternalData(String),
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    InvalidVocab(String),
    InvalidAudio(String),
}

impl fmt::Display for AsrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Ort(msg) => write!(f, "ONNX Runtime error: {msg}"),
            Self::OrtLibraryNotFound(msg) => write!(f, "ONNX Runtime library not found: {msg}"),
            Self::Transcribe(msg) => write!(f, "transcribe.cpp error: {msg}"),
            Self::InvalidModel(msg) => write!(f, "Invalid ONNX model: {msg}"),
            Self::UnsafeExternalData(msg) => write!(f, "Unsafe ONNX external_data reference: {msg}"),
            Self::ChecksumMismatch {
                path,
                expected,
                actual,
            } => write!(
                f,
                "SHA-256 checksum mismatch for {path}: expected {expected}, got {actual}"
            ),
            Self::InvalidVocab(msg) => write!(f, "Invalid vocabulary: {msg}"),
            Self::InvalidAudio(msg) => write!(f, "Invalid audio input: {msg}"),
        }
    }
}

impl std::error::Error for AsrError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for AsrError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl<T> From<ort::Error<T>> for AsrError {
    fn from(err: ort::Error<T>) -> Self {
        Self::Ort(err.to_string())
    }
}
