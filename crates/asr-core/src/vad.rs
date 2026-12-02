//! Silero VAD ONNX wrapper and silence-aware speech chunking.

use std::path::Path;

use ort::environment::Environment;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::{Tensor, TensorRef};

use crate::error::AsrError;
use crate::features::SAMPLE_RATE;
use crate::onnx_guard::validate_onnx_model;

pub const VAD_WINDOW_SAMPLES: usize = 512;
pub const VAD_CONTEXT_SAMPLES: usize = 64;
const VAD_STATE_LEN: usize = 2 * 1 * 128;
const SPEECH_THRESHOLD: f32 = 0.20;
const EDGE_PAD_MS: usize = 250;
const NON_SILENT_PEAK_THRESHOLD: f32 = 0.004;
const MIN_CHUNK_MS: usize = 15_000;
const MAX_CHUNK_MS: usize = 20_000;

/// Silero VAD v5/v6 ONNX inference session.
pub struct SileroVad {
    session: Session,
}

impl SileroVad {
    /// Load and validate `silero_vad.onnx`.
    pub fn load(env: &Environment, model_path: &Path) -> Result<Self, AsrError> {
        let parent = model_path.parent().unwrap_or_else(|| Path::new("."));
        validate_onnx_model(model_path, parent)?;

        let session = Session::builder(env)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .with_inter_threads(1)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .with_intra_threads(1)
            .map_err(|e| AsrError::Ort(e.to_string()))?
            .commit_from_file(model_path)
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        Ok(Self { session })
    }

    /// Compute per-512-sample-frame speech probabilities in `[0.0, 1.0]` for 16 kHz mono audio.
    pub fn speech_probabilities(&mut self, audio_16k: &[f32]) -> Result<Vec<f32>, AsrError> {
        if audio_16k.is_empty() {
            return Ok(Vec::new());
        }

        let n_frames = (audio_16k.len() + VAD_WINDOW_SAMPLES - 1) / VAD_WINDOW_SAMPLES;
        let mut probs = Vec::with_capacity(n_frames);
        let mut state = vec![0.0_f32; VAD_STATE_LEN];
        let mut context = [0.0_f32; VAD_CONTEXT_SAMPLES];
        let mut input_buf = vec![0.0_f32; VAD_CONTEXT_SAMPLES + VAD_WINDOW_SAMPLES];
        let sr = Tensor::from_array(((), vec![SAMPLE_RATE as i64]))
            .map_err(|e| AsrError::Ort(e.to_string()))?;

        for frame_idx in 0..n_frames {
            let start = frame_idx * VAD_WINDOW_SAMPLES;
            let end = (start + VAD_WINDOW_SAMPLES).min(audio_16k.len());

            input_buf[..VAD_CONTEXT_SAMPLES].copy_from_slice(&context);
            let frame_slice = &mut input_buf[VAD_CONTEXT_SAMPLES..];
            frame_slice.fill(0.0);
            frame_slice[..end - start].copy_from_slice(&audio_16k[start..end]);

            context.copy_from_slice(&input_buf[VAD_WINDOW_SAMPLES..]);

            let input_tensor =
                TensorRef::from_array_view(([1usize, input_buf.len()], input_buf.as_slice()))
                    .map_err(|e| AsrError::Ort(e.to_string()))?;
            let state_tensor = TensorRef::from_array_view(([2usize, 1, 128], state.as_slice()))
                .map_err(|e| AsrError::Ort(e.to_string()))?;

            let outputs = self
                .session
                .run(ort::inputs![
                    "input" => input_tensor,
                    "state" => state_tensor,
                    "sr" => &sr
                ])
                .map_err(|e| AsrError::Ort(e.to_string()))?;

            let (_, out_data) = outputs["output"]
                .try_extract_tensor::<f32>()
                .map_err(|e| AsrError::Ort(e.to_string()))?;
            probs.push(*out_data.first().unwrap_or(&0.0));

            let (_, next_state) = outputs["stateN"]
                .try_extract_tensor::<f32>()
                .map_err(|e| AsrError::Ort(e.to_string()))?;
            if next_state.len() == VAD_STATE_LEN {
                state.copy_from_slice(next_state);
            }
        }

        Ok(probs)
    }

    /// Trim leading/trailing silence and split long recordings into 15-20s chunks at speech pauses.
    pub fn trim_and_chunk(&mut self, audio_16k: &[f32]) -> Result<Vec<Vec<f32>>, AsrError> {
        let probs = self.speech_probabilities(audio_16k)?;
        Ok(trim_and_chunk_from_probs(audio_16k, &probs))
    }
}

/// Pure function trimming silence and splitting speech at minimum-probability pauses.
pub fn trim_and_chunk_from_probs(audio_16k: &[f32], probs: &[f32]) -> Vec<Vec<f32>> {
    if audio_16k.is_empty() || probs.is_empty() {
        return Vec::new();
    }

    let first_speech = probs.iter().position(|&p| p >= SPEECH_THRESHOLD);
    let last_speech = probs.iter().rposition(|&p| p >= SPEECH_THRESHOLD);
    let (Some(first_idx), Some(last_idx)) = (first_speech, last_speech) else {
        let peak = audio_16k
            .iter()
            .copied()
            .map(f32::abs)
            .fold(0.0_f32, f32::max);
        if peak >= NON_SILENT_PEAK_THRESHOLD {
            return split_audio_chunks_rms(audio_16k);
        }
        return Vec::new();
    };

    let pad_samples = (EDGE_PAD_MS * SAMPLE_RATE) / 1000;
    let trim_start = (first_idx * VAD_WINDOW_SAMPLES).saturating_sub(pad_samples);
    let trim_end = ((last_idx + 1) * VAD_WINDOW_SAMPLES + pad_samples).min(audio_16k.len());

    let trimmed = &audio_16k[trim_start..trim_end];
    let max_samples = (MAX_CHUNK_MS * SAMPLE_RATE) / 1000;
    if trimmed.len() <= max_samples {
        return vec![trimmed.to_vec()];
    }

    let min_samples = (MIN_CHUNK_MS * SAMPLE_RATE) / 1000;
    let mut chunks = Vec::new();
    let mut cursor = 0_usize;

    while cursor < trimmed.len() {
        let remaining = trimmed.len() - cursor;
        if remaining <= max_samples {
            chunks.push(trimmed[cursor..].to_vec());
            break;
        }

        let search_start_sample = cursor + min_samples;
        let search_end_sample = (cursor + max_samples).min(trimmed.len());
        let f_start = (trim_start + search_start_sample) / VAD_WINDOW_SAMPLES;
        let f_end = ((trim_start + search_end_sample) / VAD_WINDOW_SAMPLES).min(probs.len());

        let split_at = if f_start < f_end {
            let rel_min = probs[f_start..f_end]
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| a.total_cmp(b))
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            let abs_sample = (f_start + rel_min) * VAD_WINDOW_SAMPLES + VAD_WINDOW_SAMPLES / 2;
            abs_sample
                .saturating_sub(trim_start)
                .clamp(search_start_sample, search_end_sample)
        } else {
            search_end_sample
        };

        chunks.push(trimmed[cursor..split_at].to_vec());
        cursor = split_at;
    }

    chunks
}

/// Pure-Rust RMS energy chunker used when VAD is disabled.
pub fn split_audio_chunks_rms(audio_16k: &[f32]) -> Vec<Vec<f32>> {
    if audio_16k.is_empty() {
        return Vec::new();
    }

    let max_samples = (MAX_CHUNK_MS * SAMPLE_RATE) / 1000;
    if audio_16k.len() <= max_samples {
        return vec![audio_16k.to_vec()];
    }

    let min_samples = (MIN_CHUNK_MS * SAMPLE_RATE) / 1000;
    let win_samples = (200 * SAMPLE_RATE) / 1000;
    let mut chunks = Vec::new();
    let mut cursor = 0_usize;

    while cursor < audio_16k.len() {
        let remaining = audio_16k.len() - cursor;
        if remaining <= max_samples {
            chunks.push(audio_16k[cursor..].to_vec());
            break;
        }

        let search_start = cursor + min_samples;
        let search_end = (cursor + max_samples).min(audio_16k.len());
        let segment = &audio_16k[search_start..search_end];
        let split_at = if segment.len() <= win_samples {
            search_end
        } else {
            let best_win = segment
                .chunks_exact(win_samples)
                .enumerate()
                .map(|(idx, win)| {
                    let energy: f32 = win.iter().map(|s| s * s).sum();
                    (idx, energy)
                })
                .min_by(|(_, a), (_, b)| a.total_cmp(b))
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            search_start + best_win * win_samples + win_samples / 2
        };

        chunks.push(audio_16k[cursor..split_at].to_vec());
        cursor = split_at;
    }

    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_returns_empty_on_pure_silence() {
        let audio = vec![0.0_f32; SAMPLE_RATE * 2];
        let probs = vec![0.05_f32; 63];
        assert!(trim_and_chunk_from_probs(&audio, &probs).is_empty());
    }

    #[test]
    fn trim_and_chunk_splits_at_lowest_probability_pause() {
        let audio = vec![0.1_f32; SAMPLE_RATE * 25];
        let n_frames = (audio.len() + VAD_WINDOW_SAMPLES - 1) / VAD_WINDOW_SAMPLES;
        let mut probs = vec![0.9_f32; n_frames];
        // Put a clear silence pause around 17.0s
        let pause_frame = (17 * SAMPLE_RATE) / VAD_WINDOW_SAMPLES;
        probs[pause_frame] = 0.01;

        let chunks = trim_and_chunk_from_probs(&audio, &probs);
        assert_eq!(chunks.len(), 2);
        let expected_split = pause_frame * VAD_WINDOW_SAMPLES + VAD_WINDOW_SAMPLES / 2;
        assert_eq!(chunks[0].len(), expected_split);
    }

    #[test]
    fn rms_chunker_splits_long_audio() {
        let audio = vec![0.2_f32; SAMPLE_RATE * 24];
        let chunks = split_audio_chunks_rms(&audio);
        assert_eq!(chunks.len(), 2);
    }

    #[test]
    fn trim_falls_back_on_quiet_non_silent_audio() {
        let audio = vec![0.02_f32; SAMPLE_RATE * 2];
        let probs = vec![0.05_f32; 63];
        let chunks = trim_and_chunk_from_probs(&audio, &probs);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].len(), SAMPLE_RATE * 2);
    }
}
