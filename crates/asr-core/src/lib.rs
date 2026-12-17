//! Offline CPU-only speech recognition core for Push2Text.

pub mod engine;
pub mod error;
pub mod features;
#[cfg(feature = "gguf")]
pub mod gguf;
pub mod gigaam;
pub mod onnx_guard;
pub mod vad;
pub mod vocab;

pub use engine::{AsrConfig, AsrEngine};
pub use error::AsrError;
pub use features::{build_htk_mel_filterbank, MelExtractor, SAMPLE_RATE};
#[cfg(feature = "gguf")]
pub use gguf::{
    resolve_gguf_model_path, GgufAsrConfig, GgufAsrEngine, GGUF_MODEL_FILENAME, GGUF_MODEL_SHA256,
};
pub use gigaam::{
    GigaamDevConfig, GigaamDevEngine, GigaamDevVocab, GIGAAM_DEV_CONFIG_FILENAME,
    GIGAAM_DEV_CONFIG_SHA256, GIGAAM_DEV_DECODER_FILENAME, GIGAAM_DEV_DECODER_SHA256,
    GIGAAM_DEV_ENCODER_FILENAME, GIGAAM_DEV_ENCODER_SHA256, GIGAAM_DEV_JOINT_FILENAME,
    GIGAAM_DEV_JOINT_SHA256, GIGAAM_DEV_VOCAB_FILENAME, GIGAAM_DEV_VOCAB_SHA256,
};
pub use onnx_guard::{
    is_safe_external_data_location, sha256_file, validate_onnx_model, verify_sha256,
};
pub use vad::{split_audio_chunks_rms, trim_and_chunk_from_probs, SileroVad, SpeechChunk};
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
    pub strip_trailing_period: bool,
}

/// Apply ordered replacement rules to transcribed text.
pub fn apply_replacements(text: &str, rules: &[ReplacementRule]) -> String {
    let mut out = text.to_string();
    for rule in rules {
        out = apply_single_rule(&out, rule);
    }
    out
}

fn str_matches(a: &str, b: &str, case_sensitive: bool) -> bool {
    if case_sensitive {
        a == b
    } else {
        a.to_lowercase() == b.to_lowercase()
    }
}

fn apply_single_rule(text: &str, rule: &ReplacementRule) -> String {
    if rule.pattern.is_empty() {
        return text.to_string();
    }

    let trimmed = text.trim();
    if str_matches(trimmed, &rule.pattern, rule.case_sensitive) {
        return rule.replacement.clone();
    }
    if let Some(core) = trimmed.strip_suffix('.') {
        if !rule.pattern.ends_with('.') && str_matches(core, &rule.pattern, rule.case_sensitive) {
            return rule.replacement.clone();
        }
    }

    let matches = find_all_matches(text, &rule.pattern, rule.case_sensitive);
    if matches.is_empty() {
        return text.to_string();
    }

    let strip_final_dot = rule.strip_trailing_period
        && matches
            .last()
            .is_some_and(|&(_, last_end)| text[last_end..].trim_end() == ".");

    let mut result = String::with_capacity(text.len());
    let mut last = 0;
    for (start, end) in matches {
        result.push_str(&text[last..start]);
        result.push_str(&rule.replacement);
        last = end;
    }

    let tail = &text[last..];
    if strip_final_dot {
        result.push_str(tail.strip_prefix('.').unwrap_or(tail));
    } else {
        result.push_str(tail);
    }
    result
}

fn find_all_matches(haystack: &str, needle: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }

    if case_sensitive {
        return haystack
            .match_indices(needle)
            .map(|(idx, m)| (idx, idx + m.len()))
            .collect();
    }

    let lower_haystack = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    if lower_needle.is_empty() {
        return Vec::new();
    }

    // Fast path when UTF-8 byte offsets are identical after case folding.
    if lower_haystack.len() == haystack.len() {
        let mut out = Vec::new();
        for (idx, _) in lower_haystack.match_indices(&lower_needle) {
            let end = idx + lower_needle.len();
            if haystack.is_char_boundary(idx) && haystack.is_char_boundary(end) {
                out.push((idx, end));
            }
        }
        return out;
    }

    // Safe char-by-char fallback when case folding changes UTF-8 byte lengths.
    let needle_chars: Vec<char> = lower_needle.chars().collect();
    let mut out = Vec::new();
    let mut min_next_byte = 0;
    for (start_byte, _) in haystack.char_indices() {
        if start_byte < min_next_byte {
            continue;
        }
        let mut hay_iter = haystack[start_byte..].char_indices();
        let mut matched_end = None;
        let mut idx = 0;
        let mut ok = true;
        while idx < needle_chars.len() {
            let Some((rel_offset, ch)) = hay_iter.next() else {
                ok = false;
                break;
            };
            let mut match_failed = false;
            for lc in ch.to_lowercase() {
                if idx >= needle_chars.len() || lc != needle_chars[idx] {
                    match_failed = true;
                    break;
                }
                idx += 1;
            }
            if match_failed {
                ok = false;
                break;
            }
            matched_end = Some(start_byte + rel_offset + ch.len_utf8());
        }
        if ok && idx == needle_chars.len() {
            if let Some(end_byte) = matched_end {
                out.push((start_byte, end_byte));
                min_next_byte = end_byte;
            }
        }
    }
    out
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

fn normalize_seam_word(word: &str) -> String {
    let trimmed = word.trim_matches(|c: char| !c.is_alphanumeric());
    trimmed.to_lowercase()
}

/// Merge consecutive transcribed chunks, deduplicating overlapping words ONLY across forced mid-speech seams.
pub fn merge_chunk_texts(chunks: &[(String, bool)]) -> String {
    let mut words: Vec<String> = Vec::new();

    for (raw_text, overlapped_prev) in chunks {
        let next_words: Vec<String> = raw_text.split_whitespace().map(str::to_string).collect();
        if next_words.is_empty() {
            continue;
        }

        if !overlapped_prev || words.is_empty() {
            words.extend(next_words);
            continue;
        }

        let max_k = 5.min(words.len()).min(next_words.len());
        let mut matched_k = 0_usize;

        for k in (1..=max_k).rev() {
            let tail = &words[words.len() - k..];
            let head = &next_words[..k];
            let all_match = tail.iter().zip(head.iter()).all(|(a, b)| {
                let na = normalize_seam_word(a);
                let nb = normalize_seam_word(b);
                !na.is_empty() && na == nb
            });
            if all_match {
                matched_k = k;
                break;
            }
        }

        if matched_k > 0 {
            // If the overlapped seam word got a spurious trailing period/comma at the cut edge,
            // prefer the continuation word's casing/punctuation when more words follow.
            if next_words.len() > matched_k {
                if let Some(last_kept) = words.last_mut() {
                    if last_kept.ends_with('.') || last_kept.ends_with(',') {
                        let next_seam = &next_words[matched_k - 1];
                        if !next_seam.ends_with('.')
                            && !next_seam.ends_with('!')
                            && !next_seam.ends_with('?')
                        {
                            let stripped = last_kept.trim_end_matches(&['.', ','][..]).to_string();
                            *last_kept = stripped;
                        }
                    }
                }
            }
            words.extend_from_slice(&next_words[matched_k..]);
        } else {
            words.extend(next_words);
        }
    }

    words.join(" ")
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
            strip_trailing_period: false,
        }];
        assert_eq!(
            apply_replacements("Модель ГигаАм работает", &rules),
            "Модель GigaAM работает"
        );
    }

    #[test]
    fn replacements_strip_trailing_period_for_whole_utterance_automatically() {
        let rules = vec![ReplacementRule {
            pattern: "гигаам".to_string(),
            replacement: "GigaAM".to_string(),
            case_sensitive: false,
            strip_trailing_period: false,
        }];
        assert_eq!(apply_replacements("Гигаам.", &rules), "GigaAM");
        assert_eq!(
            apply_replacements("Я использую гигаам.", &rules),
            "Я использую GigaAM."
        );
    }

    #[test]
    fn replacements_strip_trailing_period_when_opted_in_only_at_end() {
        let rules = vec![ReplacementRule {
            pattern: "иван".to_string(),
            replacement: "ivan@example.com".to_string(),
            case_sensitive: false,
            strip_trailing_period: true,
        }];
        assert_eq!(
            apply_replacements("Моя почта иван.", &rules),
            "Моя почта ivan@example.com"
        );
        assert_eq!(
            apply_replacements("Моя почта иван и всё.", &rules),
            "Моя почта ivan@example.com и всё."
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

    #[test]
    fn merge_chunk_texts_deduplicates_overlapped_seams_only() {
        let chunks = vec![
            ("Очень быстрая работа.".to_string(), false),
            ("быстрая работа модели.".to_string(), true),
        ];
        assert_eq!(merge_chunk_texts(&chunks), "Очень быстрая работа модели.");

        // Non-overlapped natural pauses must never drop legitimate repeated words.
        let pause_chunks = vec![
            ("Привет мир!".to_string(), false),
            ("Мир прекрасен.".to_string(), false),
        ];
        assert_eq!(
            merge_chunk_texts(&pause_chunks),
            "Привет мир! Мир прекрасен."
        );
    }
}
