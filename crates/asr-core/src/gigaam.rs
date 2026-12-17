//! Desktop GigaAM-Dev ASR engine backed by ONNX Runtime (CPU-only).
//!
//! Runs the GigaAM-Dev RNN-T fine-tune (`Valeriy-P/gigaam-dev-onnx`, MIT)
//! through ONNX Runtime: an INT8-quantized acoustic encoder plus fp32 RNN-T
//! decoder/joint graphs and a greedy transducer loop. The encoder is the heavy
//! part and benefits from ONNX Runtime's optimized CPU kernels, keeping the
//! improved developer-terminology accuracy of GigaAM-Dev without the ggml CPU
//! slowdown. Silero VAD segmentation (ONNX) is shared with the other engines.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ort::environment::Environment;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::TensorRef;

use crate::engine::get_or_init_env;
use crate::error::AsrError;
use crate::features::{MelExtractor, N_MELS, SAMPLE_RATE};
use crate::onnx_guard::{validate_onnx_model, verify_sha256};
use crate::vad::{split_audio_chunks_rms, SileroVad};
use crate::{
    apply_replacements, merge_chunk_texts, sanitize_for_paste, ReplacementRule, TranscriptionResult,
};

/// Model file names inside the desktop ASR model directory.
pub const GIGAAM_DEV_ENCODER_FILENAME: &str = "encoder.int8.onnx";
pub const GIGAAM_DEV_DECODER_FILENAME: &str = "decoder.onnx";
pub const GIGAAM_DEV_JOINT_FILENAME: &str = "joint.onnx";
pub const GIGAAM_DEV_VOCAB_FILENAME: &str = "vocab.txt";
pub const GIGAAM_DEV_CONFIG_FILENAME: &str = "config.json";

/// Pinned SHA-256 digests (`Valeriy-P/gigaam-dev-onnx`, revision
/// `a7f0ae4fc7f2d062db156ab7d4e5ba96663f8dfe`).
pub const GIGAAM_DEV_ENCODER_SHA256: &str =
    "7d9a91d04c996e65f18faeaf3e8d9290b0a9e0fe1a75585b3741c3bdb687eed9";
pub const GIGAAM_DEV_DECODER_SHA256: &str =
    "5e3b500594b98b787a0dcb3c81863ab41567cc3ea6c27ccc619f7063cd02af36";
pub const GIGAAM_DEV_JOINT_SHA256: &str =
    "cfb85e0b0813825d0e6b29faa63fece0239e99c90fac5cb87f21cf0344c24445";
pub const GIGAAM_DEV_VOCAB_SHA256: &str =
    "4af4f59269ff664ea6a55838b12fa0cb5e07bd5e019202b4d38b3fbc9275e923";
pub const GIGAAM_DEV_CONFIG_SHA256: &str =
    "24fff75ee57b1c33364279eb1187fdc3efe04cdfb4dfdd491dcfcafefacf7068";

const PRED_HIDDEN: usize = 320;
const ENC_HIDDEN: usize = 768;

/// Configuration for the GigaAM-Dev ONNX RNN-T desktop ASR + VAD pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GigaamDevConfig {
    /// Directory containing `encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`,
    /// `vocab.txt`, and `config.json`.
    pub model_dir: PathBuf,
    /// Optional path to `silero_vad.onnx`. When `None`, falls back to RMS chunking.
    pub vad_model_path: Option<PathBuf>,
    /// Optional explicit path to `libonnxruntime.so` / `onnxruntime.dll` / `libonnxruntime.dylib`.
    pub ort_dylib_path: Option<PathBuf>,
    /// Number of intra-op CPU threads for the encoder (`0` = ONNX Runtime automatic).
    pub intra_op_threads: usize,
    /// Optional expected SHA-256 hex digest for `encoder.int8.onnx`.
    pub expected_encoder_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for `decoder.onnx`.
    pub expected_decoder_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for `joint.onnx`.
    pub expected_joint_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for `vocab.txt`.
    pub expected_vocab_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for `config.json`.
    pub expected_config_sha256: Option<String>,
    /// Optional expected SHA-256 hex digest for `silero_vad.onnx`.
    pub expected_vad_sha256: Option<String>,
}

/// Stateful offline CPU GigaAM-Dev ASR + VAD engine.
pub struct GigaamDevEngine {
    encoder: Session,
    decoder: Session,
    joint: Session,
    vad: Option<SileroVad>,
    mel: MelExtractor,
    vocab: GigaamDevVocab,
    max_tokens_per_step: usize,
}

impl GigaamDevEngine {
    /// Validate model files, optionally check SHA-256 digests, and initialize
    /// ONNX Runtime sessions (and optional Silero VAD session).
    pub fn load(config: &GigaamDevConfig) -> Result<Self, AsrError> {
        let encoder_path = config.model_dir.join(GIGAAM_DEV_ENCODER_FILENAME);
        let decoder_path = config.model_dir.join(GIGAAM_DEV_DECODER_FILENAME);
        let joint_path = config.model_dir.join(GIGAAM_DEV_JOINT_FILENAME);
        let vocab_path = config.model_dir.join(GIGAAM_DEV_VOCAB_FILENAME);
        let config_path = config.model_dir.join(GIGAAM_DEV_CONFIG_FILENAME);

        for path in [
            &encoder_path,
            &decoder_path,
            &joint_path,
            &vocab_path,
            &config_path,
        ] {
            if !path.is_file() {
                return Err(AsrError::InvalidModel(format!(
                    "model file not found: {}",
                    path.display()
                )));
            }
        }

        if let Some(expected) = config.expected_encoder_sha256.as_deref() {
            verify_sha256(&encoder_path, expected)?;
        }
        if let Some(expected) = config.expected_decoder_sha256.as_deref() {
            verify_sha256(&decoder_path, expected)?;
        }
        if let Some(expected) = config.expected_joint_sha256.as_deref() {
            verify_sha256(&joint_path, expected)?;
        }
        if let Some(expected) = config.expected_vocab_sha256.as_deref() {
            verify_sha256(&vocab_path, expected)?;
        }
        if let Some(expected) = config.expected_config_sha256.as_deref() {
            verify_sha256(&config_path, expected)?;
        }

        // Validate ONNX protobuf headers / external_data paths before ONNX Runtime.
        validate_onnx_model(&encoder_path, &config.model_dir)?;
        validate_onnx_model(&decoder_path, &config.model_dir)?;
        validate_onnx_model(&joint_path, &config.model_dir)?;

        let vocab = GigaamDevVocab::from_file(&vocab_path)?;
        let max_tokens_per_step = read_max_tokens_per_step(&config_path)?;

        let env = get_or_init_env(config.ort_dylib_path.as_deref())?;
        let encoder = build_session(&env, &encoder_path, config.intra_op_threads)?;
        // Decoder and joint graphs are tiny; single-threaded execution avoids
        // thread-pool wake-up overhead in the per-frame greedy loop.
        let decoder = build_session(&env, &decoder_path, 1)?;
        let joint = build_session(&env, &joint_path, 1)?;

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
            encoder,
            decoder,
            joint,
            vad,
            mel: MelExtractor::new(),
            vocab,
            max_tokens_per_step,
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

            let encoded = self.encode_chunk(n_frames, &feats)?;
            let t2 = Instant::now();
            features_ms += (t1 - t0).as_secs_f64() * 1000.0;
            infer_ms += (t2 - t1).as_secs_f64() * 1000.0;

            let tokens = self.decode_greedy(&encoded)?;
            infer_ms += t2.elapsed().as_secs_f64() * 1000.0;

            let decoded = self.vocab.decode_tokens(&tokens);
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

    /// Run the encoder on `[1, 64, n_frames]` features and return the encoded
    /// tensor of shape `[768, t_enc]` row-major (`t_enc` from `encoded_len`).
    fn encode_chunk(&mut self, n_frames: usize, feats: &[f32]) -> Result<Vec<f32>, AsrError> {
        let signal_ref = TensorRef::from_array_view(([1usize, N_MELS, n_frames], feats))
            .map_err(|e| AsrError::Ort(e.to_string()))?;
        let length_arr = [n_frames as i64];
        let length_ref = TensorRef::from_array_view(([1usize], length_arr.as_slice()))
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        let outputs = self
            .encoder
            .run(ort::inputs![
                "audio_signal" => signal_ref,
                "length" => length_ref
            ])
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        let (shape, data) = outputs["encoded"]
            .try_extract_tensor::<f32>()
            .map_err(|e| AsrError::Ort(e.to_string()))?;
        if shape.len() != 3 || shape[0] != 1 || shape[1] as usize != ENC_HIDDEN {
            return Err(AsrError::InvalidModel(format!(
                "unexpected encoder output shape {shape:?}"
            )));
        }
        let t_total = shape[2] as usize;
        let t_enc = match outputs["encoded_len"].try_extract_tensor::<i32>() {
            Ok((_, len)) => len.first().copied().unwrap_or(t_total as i32).max(0) as usize,
            Err(_) => match outputs["encoded_len"].try_extract_tensor::<i64>() {
                Ok((_, len)) => len.first().copied().unwrap_or(t_total as i64).max(0) as usize,
                Err(e) => return Err(AsrError::Ort(e.to_string())),
            },
        }
        .min(t_total);

        // Pack `[1, 768, T]` into `[T, 768]` frame-major so the greedy loop can
        // slice contiguous frames without strided copies.
        let mut packed = vec![0.0_f32; t_enc * ENC_HIDDEN];
        for t in 0..t_enc {
            let dst = &mut packed[t * ENC_HIDDEN..(t + 1) * ENC_HIDDEN];
            for (c, slot) in dst.iter_mut().enumerate() {
                *slot = data[c * t_total + t];
            }
        }
        Ok(packed)
    }

    /// Greedy RNN-T decoding over `[t_enc, 768]` encoded frames.
    fn decode_greedy(&mut self, encoded: &[f32]) -> Result<Vec<usize>, AsrError> {
        let t_enc = encoded.len() / ENC_HIDDEN;
        let blank = self.vocab.blank_id as i64;
        let vocab_size = self.vocab.len();

        let mut h = vec![0.0_f32; PRED_HIDDEN];
        let mut c = vec![0.0_f32; PRED_HIDDEN];
        let mut last_token = blank;
        let mut dec_cache: Option<Vec<f32>> = None;
        let mut tokens: Vec<usize> = Vec::new();

        let mut t = 0usize;
        let mut emitted = 0usize;
        while t < t_enc {
            if dec_cache.is_none() {
                let (dec, new_h, new_c) = self.run_decoder(last_token, &h, &c)?;
                h = new_h;
                c = new_c;
                dec_cache = Some(dec);
            }
            let dec = dec_cache.as_ref().expect("decoder cache populated above");
            let enc_frame = &encoded[t * ENC_HIDDEN..(t + 1) * ENC_HIDDEN];
            let token = self.run_joint(enc_frame, dec, vocab_size)?;

            if token != self.vocab.blank_id {
                tokens.push(token);
                last_token = token as i64;
                dec_cache = None;
                emitted += 1;
                if emitted >= self.max_tokens_per_step {
                    t += 1;
                    emitted = 0;
                }
            } else {
                t += 1;
                emitted = 0;
            }
        }
        Ok(tokens)
    }

    fn run_decoder(
        &mut self,
        token: i64,
        h: &[f32],
        c: &[f32],
    ) -> Result<(Vec<f32>, Vec<f32>, Vec<f32>), AsrError> {
        let x = [token];
        let x_ref = TensorRef::from_array_view(([1usize, 1usize], x.as_slice()))
            .map_err(|e| AsrError::Ort(e.to_string()))?;
        let h_ref = TensorRef::from_array_view(([1usize, 1usize, PRED_HIDDEN], h))
            .map_err(|e| AsrError::Ort(e.to_string()))?;
        let c_ref = TensorRef::from_array_view(([1usize, 1usize, PRED_HIDDEN], c))
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        let outputs = self
            .decoder
            .run(ort::inputs![
                "x" => x_ref,
                "h.1" => h_ref,
                "c.1" => c_ref
            ])
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        let dec = outputs["dec"]
            .try_extract_tensor::<f32>()
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .1
            .to_vec();
        let new_h = outputs["h"]
            .try_extract_tensor::<f32>()
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .1
            .to_vec();
        let new_c = outputs["c"]
            .try_extract_tensor::<f32>()
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .1
            .to_vec();
        Ok((dec, new_h, new_c))
    }

    fn run_joint(
        &mut self,
        enc_frame: &[f32],
        dec: &[f32],
        vocab_size: usize,
    ) -> Result<usize, AsrError> {
        let enc_ref = TensorRef::from_array_view(([1usize, ENC_HIDDEN, 1usize], enc_frame))
            .map_err(|e| AsrError::Ort(e.to_string()))?;
        let dec_ref = TensorRef::from_array_view(([1usize, PRED_HIDDEN, 1usize], dec))
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        let outputs = self
            .joint
            .run(ort::inputs![
                "enc" => enc_ref,
                "dec" => dec_ref
            ])
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        let (_, logits) = outputs["joint"]
            .try_extract_tensor::<f32>()
            .map_err(|e| AsrError::Ort(e.to_string()))?;
        if logits.len() < vocab_size {
            return Err(AsrError::InvalidModel(format!(
                "joint output has {} logits, expected at least {vocab_size}",
                logits.len()
            )));
        }
        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &v) in logits[..vocab_size].iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = i;
            }
        }
        Ok(best_idx)
    }
}

fn build_session(env: &Environment, path: &Path, threads: usize) -> Result<Session, AsrError> {
    Session::builder(env)
        .map_err(|e| AsrError::Ort(e.to_string()))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| AsrError::Ort(e.to_string()))?
        .with_inter_threads(1)
        .map_err(|e| AsrError::Ort(e.to_string()))?
        .with_intra_threads(threads)
        .map_err(|e| AsrError::Ort(e.to_string()))?
        .commit_from_file(path)
        .map_err(|e| AsrError::Ort(e.to_string()))
}

/// onnx-asr style RNN-T vocabulary: `<token> <id>` lines, `<blk>` blank.
#[derive(Debug, Clone)]
pub struct GigaamDevVocab {
    tokens: Vec<Option<String>>,
    blank_id: usize,
}

impl GigaamDevVocab {
    /// Load vocabulary from `vocab.txt`.
    pub fn from_file(path: &Path) -> Result<Self, AsrError> {
        let content = fs::read_to_string(path)?;
        Self::parse(&content)
    }

    /// Parse onnx-asr vocabulary text (`<token> <id>` per line).
    pub fn parse(content: &str) -> Result<Self, AsrError> {
        let mut entries: Vec<(usize, String)> = Vec::new();
        for raw in content.lines() {
            let line = raw.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                continue;
            }
            let (token, id_str) = line.rsplit_once(' ').ok_or_else(|| {
                AsrError::InvalidVocab(format!("malformed vocab line (missing id): '{line}'"))
            })?;
            let id: usize = id_str.parse().map_err(|_| {
                AsrError::InvalidVocab(format!(
                    "invalid token id '{id_str}' in vocab line '{line}'"
                ))
            })?;
            entries.push((id, token.to_string()));
        }
        if entries.is_empty() {
            return Err(AsrError::InvalidVocab("empty vocabulary".to_string()));
        }
        let max_id = entries.iter().map(|(id, _)| *id).max().unwrap_or(0);
        let mut tokens = vec![None; max_id + 1];
        for (id, token) in entries {
            tokens[id] = Some(token);
        }
        let blank_id = tokens
            .iter()
            .position(|t| t.as_deref() == Some("<blk>"))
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

    /// Join emitted token pieces, mapping SentencePiece `▁` to spaces and
    /// trimming leading spaces (matches onnx-asr's RNN-T text decoding).
    pub fn decode_tokens(&self, ids: &[usize]) -> String {
        let mut out = String::new();
        for &id in ids {
            if id == self.blank_id {
                continue;
            }
            if let Some(token) = self.tokens.get(id).and_then(|t| t.as_deref()) {
                for ch in token.chars() {
                    if ch == '▁' {
                        out.push(' ');
                    } else {
                        out.push(ch);
                    }
                }
            }
        }
        out.trim_start_matches(' ').to_string()
    }
}

fn read_max_tokens_per_step(path: &Path) -> Result<usize, AsrError> {
    let content = fs::read_to_string(path)?;
    if let Some(v) = parse_json_usize(&content, "features_size") {
        if v != N_MELS {
            return Err(AsrError::InvalidModel(format!(
                "unsupported features_size {v} in {} (expected {N_MELS})",
                path.display()
            )));
        }
    }
    if let Some(v) = parse_json_usize(&content, "subsampling_factor") {
        if v != 4 {
            return Err(AsrError::InvalidModel(format!(
                "unsupported subsampling_factor {v} in {} (expected 4)",
                path.display()
            )));
        }
    }
    let max_tokens = parse_json_usize(&content, "max_tokens_per_step").unwrap_or(10);
    if max_tokens == 0 {
        return Err(AsrError::InvalidModel(format!(
            "invalid max_tokens_per_step in {}",
            path.display()
        )));
    }
    Ok(max_tokens)
}

fn parse_json_usize(content: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let idx = content.find(&needle)?;
    let rest = &content[idx + needle.len()..];
    let colon = rest.find(':')?;
    let value = rest[colon + 1..].trim_start();
    let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_onnx_asr_vocab_and_decodes_tokens() {
        let vocab = GigaamDevVocab::parse("<unk> 0\n▁привет 1\nмир 2\n▁ 3\n<blk> 4\n").unwrap();
        assert_eq!(vocab.len(), 5);
        assert_eq!(vocab.blank_id(), 4);
        assert_eq!(vocab.decode_tokens(&[1, 3, 2]), "привет мир");
        assert_eq!(vocab.decode_tokens(&[3, 1]), "привет");
        assert_eq!(vocab.decode_tokens(&[4]), "");
    }

    #[test]
    fn rejects_vocab_without_blank() {
        let err = GigaamDevVocab::parse("▁a 0\n▁b 1\n").unwrap_err();
        assert!(matches!(err, AsrError::InvalidVocab(_)));
    }

    #[test]
    fn parses_config_values() {
        let cfg = r#"{"model_type":"gigaam-v4-rnnt","version":"v4","features_size":64,"subsampling_factor":4,"max_tokens_per_step":10}"#;
        assert_eq!(parse_json_usize(cfg, "features_size"), Some(64));
        assert_eq!(parse_json_usize(cfg, "max_tokens_per_step"), Some(10));
        assert_eq!(parse_json_usize(cfg, "missing"), None);
    }
}
