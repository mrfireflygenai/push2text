//! Offline CPU-only speech recognition core for Push2Text.

pub mod engine;
pub mod error;
pub mod features;
pub mod onnx_guard;
pub mod vad;
pub mod vocab;

pub use engine::{AsrConfig, AsrEngine};
pub use error::AsrError;
pub use features::{build_htk_mel_filterbank, MelExtractor, SAMPLE_RATE};
pub use onnx_guard::{
    is_safe_external_data_location, sha256_file, validate_onnx_model, verify_sha256,
};
pub use vad::{split_audio_chunks_rms, trim_and_chunk_from_probs, SileroVad};
pub use vocab::Vocab;

/// Result of a single transcription pass.
#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptionResult {
    /// Final post-processed text.
    pub text: String,
    /// Input audio duration in milliseconds.
    pub audio_duration_ms: u64,
    /// VAD processing time in milliseconds.
    pub vad_ms: u64,
    /// Log-mel feature extraction time in milliseconds.
    pub features_ms: u64,
    /// ASR ONNX Runtime inference time in milliseconds.
    pub infer_ms: u64,
    /// End-to-end processing time (`vad_ms + features_ms + infer_ms`) in milliseconds.
    pub processing_ms: u64,
    /// Real-time factor (`processing_ms / audio_duration_ms`).
    pub rtf: f32,
    /// Number of speech chunks evaluated.
    pub chunks: usize,
}

/// User-defined text replacement rule applied after CTC decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacementRule {
    pub pattern: String,
    pub replacement: String,
    pub case_sensitive: bool,
}

/// Apply ordered replacement rules to transcribed text.
pub fn apply_replacements(text: &str, rules: &[ReplacementRule]) -> String {
    let mut out = text.to_string();
    for rule in rules {
        if rule.pattern.is_empty() {
            continue;
        }
        if rule.case_sensitive {
            out = out.replace(&rule.pattern, &rule.replacement);
        } else {
            out = replace_case_insensitive(&out, &rule.pattern, &rule.replacement);
        }
    }
    out
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    let lower_haystack = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    if lower_needle.is_empty() {
        return haystack.to_string();
    }

    // Only use byte-offset fast path when UTF-8 byte lengths match across case folding.
    if lower_haystack.len() == haystack.len() {
        let mut result = String::with_capacity(haystack.len());
        let mut last = 0;
        for (idx, _) in lower_haystack.match_indices(&lower_needle) {
            result.push_str(&haystack[last..idx]);
            result.push_str(replacement);
            last = idx + lower_needle.len();
        }
        result.push_str(&haystack[last..]);
        return result;
    }

    haystack.replace(needle, replacement)
}

/// Sanitize recognized text before clipboard injection.
///
/// Unless `allow_multiline` is true, `\r` and `\n` are collapsed to single spaces
/// to prevent accidental command execution when dictating into a terminal.
pub fn sanitize_for_paste(text: &str, allow_multiline: bool) -> String {
    if allow_multiline {
        return text.trim().to_string();
    }

    let mut collapsed = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        if ch == '\r' || ch == '\n' {
            if !prev_space {
                collapsed.push(' ');
                prev_space = true;
            }
        } else {
            collapsed.push(ch);
            prev_space = ch.is_whitespace();
        }
    }
    collapsed.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_newlines_by_default() {
        let raw = "Привет,\nrm -rf /\r\nмир";
        assert_eq!(sanitize_for_paste(raw, false), "Привет, rm -rf / мир");
    }

    #[test]
    fn sanitize_preserves_newlines_when_opted_in() {
        let raw = "Строка 1\nСтрока 2";
        assert_eq!(sanitize_for_paste(raw, true), "Строка 1\nСтрока 2");
    }

    #[test]
    fn replacements_support_case_insensitive_cyrillic() {
        let rules = vec![ReplacementRule {
            pattern: "гигаам".to_string(),
            replacement: "GigaAM".to_string(),
            case_sensitive: false,
        }];
        assert_eq!(
            apply_replacements("Модель ГигаАм работает", &rules),
            "Модель GigaAM работает"
        );
    }

    #[test]
    fn external_data_location_rejects_traversal() {
        assert!(is_safe_external_data_location("model.weights"));
        assert!(!is_safe_external_data_location(""));
        assert!(!is_safe_external_data_location("../secret"));
        assert!(!is_safe_external_data_location("sub/model.weights"));
        assert!(!is_safe_external_data_location("..\\secret"));
        assert!(!is_safe_external_data_location(".hidden"));
    }
}
