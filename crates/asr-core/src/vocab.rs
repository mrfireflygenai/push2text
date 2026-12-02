//! CTC vocabulary loading and greedy decoding.

use std::fs;
use std::path::Path;

use crate::error::AsrError;

/// CTC subword vocabulary with `<blk>` blank index.
#[derive(Debug, Clone)]
pub struct Vocab {
    tokens: Vec<String>,
    blank_id: usize,
}

impl Vocab {
    /// Load vocabulary from `vocab.txt`, preserving intentional leading ASCII spaces.
    pub fn from_file(path: &Path) -> Result<Self, AsrError> {
        let content = fs::read_to_string(path)?;
        Self::parse(&content)
    }

    /// Parse vocabulary text lines.
    pub fn parse(content: &str) -> Result<Self, AsrError> {
        // Preserve leading spaces on tokens; only strip trailing CR/LF.
        let tokens: Vec<String> = content
            .lines()
            .map(|line| line.trim_end_matches(&['\r', '\n'][..]).to_string())
            .collect();

        let blank_id = tokens
            .iter()
            .position(|t| t == "<blk>")
            .ok_or_else(|| AsrError::InvalidVocab("missing '<blk>' token".to_string()))?;

        Ok(Self { tokens, blank_id })
    }

    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    pub fn blank_id(&self) -> usize {
        self.blank_id
    }

    /// Greedy CTC decoding over logits of shape `(steps, vocab_size)` row-major.
    pub fn decode_ctc(&self, logits: &[f32], steps: usize, vocab_size: usize) -> String {
        if steps == 0 || vocab_size == 0 || logits.len() < steps * vocab_size {
            return String::new();
        }

        let mut out = String::new();
        let mut prev_id: Option<usize> = None;

        for step in 0..steps {
            let row = &logits[step * vocab_size..(step + 1) * vocab_size];
            let mut best_id = 0_usize;
            let mut best_val = f32::NEG_INFINITY;
            for (idx, &val) in row.iter().enumerate() {
                if val > best_val {
                    best_val = val;
                    best_id = idx;
                }
            }

            if prev_id != Some(best_id) {
                if best_id != self.blank_id {
                    if let Some(tok) = self.tokens.get(best_id) {
                        out.push_str(tok);
                    }
                }
                prev_id = Some(best_id);
            }
        }

        out.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_leading_spaces_and_collapses_ctc_repeats() {
        let vocab = Vocab::parse(" П\nри\nвет\n!\n<blk>\n").unwrap();
        assert_eq!(vocab.blank_id(), 4);

        // Sequence of argmax IDs: [0(" П"), 0(" П"), 1("ри"), 4("<blk>"), 2("вет"), 3("!")]
        let seq = [0, 0, 1, 4, 2, 3];
        let mut logits = vec![-10.0_f32; seq.len() * 5];
        for (step, &id) in seq.iter().enumerate() {
            logits[step * 5 + id] = 5.0;
        }
        assert_eq!(vocab.decode_ctc(&logits, seq.len(), 5), "Привет!");
    }

    #[test]
    fn blank_allows_repeated_identical_tokens() {
        let vocab = Vocab::parse("о\n<blk>\n").unwrap();
        let seq = [0, 1, 0];
        let mut logits = vec![-10.0_f32; seq.len() * 2];
        for (step, &id) in seq.iter().enumerate() {
            logits[step * 2 + id] = 2.0;
        }
        assert_eq!(vocab.decode_ctc(&logits, seq.len(), 2), "оо");
    }
}
