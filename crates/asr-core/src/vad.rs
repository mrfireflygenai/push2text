//! Silero VAD ONNX wrapper and pause-aware speech segmentation for long dictations.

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

const START_THRESHOLD: f32 = 0.35;
const END_THRESHOLD: f32 = 0.20;
const MIN_SILENCE_MS: usize = 220;
const EDGE_PAD_MS: usize = 200;
const MIN_FORCED_SPLIT_MS: usize = 10_000;
const MAX_CHUNK_MS: usize = 20_000;
const FORCED_OVERLAP_MS: usize = 250;
const CHUNK_SILENCE_PAD_MS: usize = 120;
const QUIET_WINDOW_FRAMES: usize = 8; // ~256 ms moving average
const NON_SILENT_PEAK_THRESHOLD: f32 = 0.004;

/// A speech chunk ready for ASR inference.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechChunk {
    pub samples: Vec<f32>,
    /// True when this chunk starts with an overlapped seam from a forced mid-speech split.
    pub overlapped_prev: bool,
}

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

    /// Segment speech using Silero probabilities, cutting cleanly at pauses and adding edge padding.
    pub fn trim_and_chunk(&mut self, audio_16k: &[f32]) -> Result<Vec<SpeechChunk>, AsrError> {
        let probs = self.speech_probabilities(audio_16k)?;
        Ok(trim_and_chunk_from_probs(audio_16k, &probs))
    }
}

/// Extract `(start_sample, end_sample)` speech intervals using hysteresis and merging gaps `< MIN_SILENCE_MS`.
fn extract_raw_speech_segments(audio_16k: &[f32], probs: &[f32]) -> Vec<(usize, usize)> {
    let min_silence_samples = (MIN_SILENCE_MS * SAMPLE_RATE) / 1000;
    let min_silence_frames = (min_silence_samples / VAD_WINDOW_SAMPLES).max(1);

    let mut raw: Vec<(usize, usize)> = Vec::new();
    let mut in_speech = false;
    let mut seg_start = 0_usize;
    let mut below_count = 0_usize;

    for (frame_idx, &p) in probs.iter().enumerate() {
        if !in_speech {
            if p >= START_THRESHOLD {
                in_speech = true;
                seg_start = frame_idx * VAD_WINDOW_SAMPLES;
                below_count = 0;
            }
        } else if p < END_THRESHOLD {
            below_count += 1;
            if below_count >= min_silence_frames {
                let end_frame = frame_idx + 1 - below_count;
                let seg_end = (end_frame * VAD_WINDOW_SAMPLES).min(audio_16k.len());
                if seg_end > seg_start {
                    raw.push((seg_start, seg_end));
                }
                in_speech = false;
                below_count = 0;
            }
        } else {
            below_count = 0;
        }
    }

    if in_speech {
        let seg_end = audio_16k.len();
        if seg_end > seg_start {
            raw.push((seg_start, seg_end));
        }
    }

    if raw.is_empty() {
        let peak = audio_16k
            .iter()
            .copied()
            .map(f32::abs)
            .fold(0.0_f32, f32::max);
        if peak >= NON_SILENT_PEAK_THRESHOLD {
            return vec![(0, audio_16k.len())];
        }
        return Vec::new();
    }

    // Merge segments separated by gaps shorter than MIN_SILENCE_MS.
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(raw.len());
    for (s, e) in raw {
        if let Some(last) = merged.last_mut() {
            if s.saturating_sub(last.1) < min_silence_samples {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }
    merged
}

/// Pure function trimming silence, packing speech into <=20s chunks at real pauses,
/// falling back to smoothed quiet windows with overlap on continuous speech, and
/// padding chunk boundaries with silence for GigaAM-v4's convolutional frontend.
pub fn trim_and_chunk_from_probs(audio_16k: &[f32], probs: &[f32]) -> Vec<SpeechChunk> {
    if audio_16k.is_empty() || probs.is_empty() {
        return Vec::new();
    }

    let raw_segments = extract_raw_speech_segments(audio_16k, probs);
    if raw_segments.is_empty() {
        return Vec::new();
    }

    let edge_pad_samples = (EDGE_PAD_MS * SAMPLE_RATE) / 1000;
    let max_samples = (MAX_CHUNK_MS * SAMPLE_RATE) / 1000;
    let mut chunks = Vec::new();

    // Stage 2: Pack consecutive speech segments into <= MAX_CHUNK_MS groups,
    // splitting strictly at the midpoint of real silence pauses between segments.
    let mut idx = 0_usize;
    let mut group_start_sample = raw_segments[0].0.saturating_sub(edge_pad_samples);

    while idx < raw_segments.len() {
        let mut group_end_raw = raw_segments[idx].1;

        while idx + 1 < raw_segments.len() {
            let next_seg = raw_segments[idx + 1];
            let next_padded_end = (next_seg.1 + edge_pad_samples).min(audio_16k.len());
            if next_padded_end.saturating_sub(group_start_sample) <= max_samples {
                idx += 1;
                group_end_raw = next_seg.1;
            } else {
                break;
            }
        }

        let (group_end_sample, next_group_start) = if idx + 1 < raw_segments.len() {
            let next_start = raw_segments[idx + 1].0;
            let mid = (group_end_raw + next_start) / 2;
            (mid.min(audio_16k.len()), mid)
        } else {
            (
                (group_end_raw + edge_pad_samples).min(audio_16k.len()),
                audio_16k.len(),
            )
        };

        emit_interval_chunks(
            audio_16k,
            probs,
            group_start_sample,
            group_end_sample,
            false,
            &mut chunks,
        );

        group_start_sample = next_group_start;
        idx += 1;
    }

    chunks
}

fn emit_interval_chunks(
    audio_16k: &[f32],
    probs: &[f32],
    start_sample: usize,
    end_sample: usize,
    initial_overlap: bool,
    out: &mut Vec<SpeechChunk>,
) {
    let max_samples = (MAX_CHUNK_MS * SAMPLE_RATE) / 1000;
    let min_split_samples = (MIN_FORCED_SPLIT_MS * SAMPLE_RATE) / 1000;
    let overlap_samples = (FORCED_OVERLAP_MS * SAMPLE_RATE) / 1000;

    let mut cursor = start_sample;
    let mut overlapped_prev = initial_overlap;

    while cursor < end_sample {
        let remaining = end_sample - cursor;
        if remaining <= max_samples {
            out.push(pad_chunk(&audio_16k[cursor..end_sample], overlapped_prev));
            break;
        }

        // Stage 3: Continuous >20s speech without a 220ms pause — find the quietest ~256ms window.
        let search_start = cursor + min_split_samples;
        let search_end = (cursor + max_samples).min(end_sample);
        let split_center = find_quietest_window_center(audio_16k, probs, search_start, search_end);

        let chunk_end = (split_center + overlap_samples).min(end_sample);
        out.push(pad_chunk(&audio_16k[cursor..chunk_end], overlapped_prev));

        let next_cursor = split_center.saturating_sub(overlap_samples).max(cursor + 1);
        cursor = next_cursor;
        overlapped_prev = true;
    }
}

fn find_quietest_window_center(
    audio_16k: &[f32],
    probs: &[f32],
    search_start_sample: usize,
    search_end_sample: usize,
) -> usize {
    let f_start = search_start_sample / VAD_WINDOW_SAMPLES;
    let f_end = (search_end_sample / VAD_WINDOW_SAMPLES).min(probs.len());

    if f_start >= f_end {
        return (search_start_sample + search_end_sample) / 2;
    }

    // Compute per-frame RMS normalized against the search window's maximum RMS.
    let mut frame_rms = Vec::with_capacity(f_end - f_start);
    let mut max_rms = 1e-6_f32;
    for f in f_start..f_end {
        let s0 = f * VAD_WINDOW_SAMPLES;
        let s1 = (s0 + VAD_WINDOW_SAMPLES).min(audio_16k.len());
        let rms = if s1 > s0 {
            let sum_sq: f32 = audio_16k[s0..s1].iter().map(|v| v * v).sum();
            (sum_sq / ((s1 - s0) as f32)).sqrt()
        } else {
            0.0
        };
        if rms > max_rms {
            max_rms = rms;
        }
        frame_rms.push(rms);
    }

    let win = QUIET_WINDOW_FRAMES.min(f_end - f_start).max(1);
    let mut best_offset = 0_usize;
    let mut best_score = f32::INFINITY;

    for offset in 0..=(f_end - f_start - win) {
        let prob_avg: f32 =
            probs[f_start + offset..f_start + offset + win].iter().sum::<f32>() / (win as f32);
        let rms_avg: f32 =
            frame_rms[offset..offset + win].iter().sum::<f32>() / ((win as f32) * max_rms);
        let score = prob_avg + 0.35 * rms_avg;
        if score < best_score {
            best_score = score;
            best_offset = offset;
        }
    }

    let center_frame = f_start + best_offset + win / 2;
    (center_frame * VAD_WINDOW_SAMPLES + VAD_WINDOW_SAMPLES / 2)
        .clamp(search_start_sample, search_end_sample)
}

fn pad_chunk(slice: &[f32], overlapped_prev: bool) -> SpeechChunk {
    let pad = (CHUNK_SILENCE_PAD_MS * SAMPLE_RATE) / 1000;
    let mut samples = Vec::with_capacity(slice.len() + 2 * pad);
    samples.resize(pad, 0.0);
    samples.extend_from_slice(slice);
    samples.resize(samples.len() + pad, 0.0);
    SpeechChunk {
        samples,
        overlapped_prev,
    }
}

/// Pure-Rust RMS energy chunker used when VAD is disabled.
pub fn split_audio_chunks_rms(audio_16k: &[f32]) -> Vec<SpeechChunk> {
    if audio_16k.is_empty() {
        return Vec::new();
    }

    let max_samples = (MAX_CHUNK_MS * SAMPLE_RATE) / 1000;
    if audio_16k.len() <= max_samples {
        return vec![pad_chunk(audio_16k, false)];
    }

    let min_samples = (MIN_FORCED_SPLIT_MS * SAMPLE_RATE) / 1000;
    let overlap_samples = (FORCED_OVERLAP_MS * SAMPLE_RATE) / 1000;
    let win_samples = (250 * SAMPLE_RATE) / 1000;
    let mut chunks = Vec::new();
    let mut cursor = 0_usize;
    let mut overlapped_prev = false;

    while cursor < audio_16k.len() {
        let remaining = audio_16k.len() - cursor;
        if remaining <= max_samples {
            chunks.push(pad_chunk(&audio_16k[cursor..], overlapped_prev));
            break;
        }

        let search_start = cursor + min_samples;
        let search_end = (cursor + max_samples).min(audio_16k.len());
        let segment = &audio_16k[search_start..search_end];
        let split_center = if segment.len() <= win_samples {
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

        let chunk_end = (split_center + overlap_samples).min(audio_16k.len());
        chunks.push(pad_chunk(&audio_16k[cursor..chunk_end], overlapped_prev));
        cursor = split_center.saturating_sub(overlap_samples).max(cursor + 1);
        overlapped_prev = true;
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
    fn cuts_cleanly_at_natural_pause_before_15s() {
        let audio = vec![0.1_f32; SAMPLE_RATE * 30];
        let n_frames = (audio.len() + VAD_WINDOW_SAMPLES - 1) / VAD_WINDOW_SAMPLES;
        let mut probs = vec![0.9_f32; n_frames];

        // Put a real 500 ms pause between 12.0s and 12.5s and another around 24.0s.
        let p1_start = (12_000 * SAMPLE_RATE / 1000) / VAD_WINDOW_SAMPLES;
        let p1_end = (12_500 * SAMPLE_RATE / 1000) / VAD_WINDOW_SAMPLES;
        for p in &mut probs[p1_start..p1_end] {
            *p = 0.02;
        }
        let p2_start = (24_000 * SAMPLE_RATE / 1000) / VAD_WINDOW_SAMPLES;
        let p2_end = (24_500 * SAMPLE_RATE / 1000) / VAD_WINDOW_SAMPLES;
        for p in &mut probs[p2_start..p2_end] {
            *p = 0.02;
        }

        let chunks = trim_and_chunk_from_probs(&audio, &probs);
        assert_eq!(chunks.len(), 2);
        // Clean pause splits must NOT mark overlapped_prev.
        assert!(!chunks[0].overlapped_prev);
        assert!(!chunks[1].overlapped_prev);
        // First chunk should end near 12.25s (+ 2*120ms edge silence pad).
        let pad = 2 * (CHUNK_SILENCE_PAD_MS * SAMPLE_RATE / 1000);
        let approx_12_25s = 12_250 * SAMPLE_RATE / 1000 + pad;
        assert!(
            chunks[0].samples.len().abs_diff(approx_12_25s) < SAMPLE_RATE / 2,
            "unexpected chunk 0 len={}",
            chunks[0].samples.len()
        );
    }

    #[test]
    fn continuous_speech_uses_smoothed_quiet_window_and_overlap() {
        let mut audio = vec![0.2_f32; SAMPLE_RATE * 25];
        let n_frames = (audio.len() + VAD_WINDOW_SAMPLES - 1) / VAD_WINDOW_SAMPLES;
        let mut probs = vec![0.9_f32; n_frames];

        // Put a quiet 300ms dip around 14.0s (below 15s, inside 10-20s window).
        let dip_s = 14 * SAMPLE_RATE;
        let dip_e = dip_s + (300 * SAMPLE_RATE / 1000);
        audio[dip_s..dip_e].fill(0.01);
        let f_s = dip_s / VAD_WINDOW_SAMPLES;
        let f_e = dip_e / VAD_WINDOW_SAMPLES;
        for p in &mut probs[f_s..f_e] {
            *p = 0.25; // stays above END_THRESHOLD so it's treated as one continuous segment
        }

        let chunks = trim_and_chunk_from_probs(&audio, &probs);
        assert_eq!(chunks.len(), 2);
        assert!(!chunks[0].overlapped_prev);
        assert!(chunks[1].overlapped_prev);
    }

    #[test]
    fn rms_chunker_splits_long_audio_with_overlap() {
        let audio = vec![0.2_f32; SAMPLE_RATE * 24];
        let chunks = split_audio_chunks_rms(&audio);
        assert_eq!(chunks.len(), 2);
        assert!(!chunks[0].overlapped_prev);
        assert!(chunks[1].overlapped_prev);
    }

    #[test]
    fn trim_falls_back_on_quiet_non_silent_audio() {
        let audio = vec![0.02_f32; SAMPLE_RATE * 2];
        let probs = vec![0.05_f32; 63];
        let chunks = trim_and_chunk_from_probs(&audio, &probs);
        assert_eq!(chunks.len(), 1);
        let pad = 2 * (CHUNK_SILENCE_PAD_MS * SAMPLE_RATE / 1000);
        assert_eq!(chunks[0].samples.len(), SAMPLE_RATE * 2 + pad);
    }
}
