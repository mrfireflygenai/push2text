//! HTK Log-Mel feature extractor matching GigaAM-v4 (`config.yaml`).

use std::f64::consts::PI;
use std::sync::Arc;

use rustfft::{num_complex::Complex, Fft, FftPlanner};

pub const SAMPLE_RATE: usize = 16_000;
pub const N_FFT: usize = 320;
pub const WIN_LENGTH: usize = 320;
pub const HOP_LENGTH: usize = 160;
pub const N_FREQS: usize = N_FFT / 2 + 1;
pub const N_MELS: usize = 64;
pub const F_MIN: f64 = 0.0;
pub const F_MAX: f64 = 8_000.0;
pub const LOG_FLOOR: f32 = 1e-9;
pub const LOG_CEIL: f32 = 1e9;

/// Precomputed HTK Mel filterbank, periodic Hann window, and FFT plan.
pub struct MelExtractor {
    window: [f32; WIN_LENGTH],
    /// Filterbank stored as `(N_FREQS * N_MELS)` row-major (`freq * N_MELS + mel`)
    /// or `(N_MELS * N_FREQS)` row-major (`mel * N_FREQS + freq`) for fast dot products.
    mel_fb_t: Vec<f32>,
    fft: Arc<dyn Fft<f32>>,
}

impl Default for MelExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl MelExtractor {
    /// Initialize window, unnormalized HTK mel filterbank, and forward FFT plan.
    pub fn new() -> Self {
        let mut window = [0.0_f32; WIN_LENGTH];
        for (i, w) in window.iter_mut().enumerate() {
            // Periodic Hann window matching `torch.hann_window(320, periodic=True)`
            // and `scipy.signal.windows.hann(320, sym=False)`.
            let angle = (2.0 * PI * (i as f64)) / (WIN_LENGTH as f64);
            *w = (0.5 * (1.0 - angle.cos())) as f32;
        }

        let mel_fb = build_htk_mel_filterbank();
        // Store transposed [N_MELS, N_FREQS] for contiguous inner loops per mel bin.
        let mut mel_fb_t = vec![0.0_f32; N_MELS * N_FREQS];
        for freq in 0..N_FREQS {
            for mel in 0..N_MELS {
                mel_fb_t[mel * N_FREQS + freq] = mel_fb[freq * N_MELS + mel];
            }
        }

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N_FFT);

        Self {
            window,
            mel_fb_t,
            fft,
        }
    }

    /// Extract `[1, 64, n_frames]` log-mel features in channel-first row-major layout.
    pub fn extract(&self, audio: &[f32]) -> (usize, Vec<f32>) {
        let mut padded;
        let samples = if audio.len() < WIN_LENGTH {
            padded = vec![0.0_f32; WIN_LENGTH];
            padded[..audio.len()].copy_from_slice(audio);
            &padded[..]
        } else {
            audio
        };

        let n_frames = (samples.len() - WIN_LENGTH) / HOP_LENGTH + 1;
        let mut out = vec![0.0_f32; N_MELS * n_frames];
        let mut fft_buf = vec![Complex::new(0.0_f32, 0.0_f32); N_FFT];
        let mut power = [0.0_f32; N_FREQS];

        for frame_idx in 0..n_frames {
            let start = frame_idx * HOP_LENGTH;
            let frame = &samples[start..start + WIN_LENGTH];
            for (slot, (&s, &w)) in fft_buf.iter_mut().zip(frame.iter().zip(self.window.iter())) {
                slot.re = s * w;
                slot.im = 0.0;
            }

            self.fft.process(&mut fft_buf);

            for (p, c) in power.iter_mut().zip(fft_buf[..N_FREQS].iter()) {
                *p = c.re * c.re + c.im * c.im;
            }

            for mel in 0..N_MELS {
                let weights = &self.mel_fb_t[mel * N_FREQS..(mel + 1) * N_FREQS];
                let mut energy = 0.0_f32;
                for (&p, &w) in power.iter().zip(weights.iter()) {
                    energy += p * w;
                }
                let clamped = energy.clamp(LOG_FLOOR, LOG_CEIL);
                out[mel * n_frames + frame_idx] = clamped.ln();
            }
        }

        (n_frames, out)
    }
}

/// Build an unnormalized HTK mel filterbank of shape `(N_FREQS, N_MELS)` row-major.
pub fn build_htk_mel_filterbank() -> Vec<f32> {
    fn hz_to_mel(hz: f64) -> f64 {
        2595.0 * (1.0 + hz / 700.0).log10()
    }
    fn mel_to_hz(mel: f64) -> f64 {
        700.0 * (10.0_f64.powf(mel / 2595.0) - 1.0)
    }

    let n_pts = N_MELS + 2;
    let m_min = hz_to_mel(F_MIN);
    let m_max = hz_to_mel(F_MAX);

    let mut f_pts = Vec::with_capacity(n_pts);
    for i in 0..n_pts {
        let m = m_min + (m_max - m_min) * (i as f64) / ((n_pts - 1) as f64);
        f_pts.push(mel_to_hz(m));
    }

    let mut fb = vec![0.0_f32; N_FREQS * N_MELS];
    for freq_idx in 0..N_FREQS {
        let freq = (F_MAX * (freq_idx as f64)) / ((N_FREQS - 1) as f64);
        for mel in 0..N_MELS {
            let f_left = f_pts[mel];
            let f_center = f_pts[mel + 1];
            let f_right = f_pts[mel + 2];
            let up = (freq - f_left) / (f_center - f_left);
            let down = (f_right - freq) / (f_right - f_center);
            let val = up.min(down).max(0.0);
            fb[freq_idx * N_MELS + mel] = val as f32;
        }
    }
    fb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filterbank_has_valid_shape_and_weights() {
        let fb = build_htk_mel_filterbank();
        assert_eq!(fb.len(), N_FREQS * N_MELS);
        assert!(fb.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        for mel in 0..N_MELS {
            let col_sum: f32 = (0..N_FREQS).map(|f| fb[f * N_MELS + mel]).sum();
            assert!(col_sum > 0.0, "mel bin {mel} has zero sum");
        }
    }

    #[test]
    fn extractor_outputs_expected_shape_and_finite_values() {
        let ext = MelExtractor::new();
        let audio: Vec<f32> = (0..16_000)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 16_000.0).sin() * 0.1)
            .collect();
        let (n_frames, feats) = ext.extract(&audio);
        assert_eq!(n_frames, (16_000 - WIN_LENGTH) / HOP_LENGTH + 1);
        assert_eq!(feats.len(), N_MELS * n_frames);
        assert!(feats.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn extractor_pads_short_audio() {
        let ext = MelExtractor::new();
        let (n_frames, feats) = ext.extract(&[0.0_f32; 10]);
        assert_eq!(n_frames, 1);
        assert_eq!(feats.len(), N_MELS);
    }

    #[test]
    fn extractor_matches_python_reference() {
        let ext = MelExtractor::new();
        let audio: Vec<f32> = (0..16_000)
            .map(|i| {
                let t = (i as f64) / 16_000.0;
                (0.3 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()
                    + 0.15 * (2.0 * std::f64::consts::PI * 1200.0 * t).sin()) as f32
            })
            .collect();
        let (n_frames, feats) = ext.extract(&audio);
        assert_eq!(n_frames, 99);

        let sum: f32 = feats.iter().sum();
        let mean = sum / (feats.len() as f32);
        let min = feats.iter().copied().fold(f32::INFINITY, f32::min);
        let max = feats.iter().copied().fold(f32::NEG_INFINITY, f32::max);

        assert!((mean - (-12.790423)).abs() < 1e-2, "mean={mean}");
        assert!((min - (-20.723267)).abs() < 1e-4, "min={min}");
        assert!((max - 6.099825).abs() < 1e-4, "max={max}");

        let py_first5 = [-10.845263_f32, -9.601395, -9.128874, -9.372136, -7.550834];
        for (m, &expected) in py_first5.iter().enumerate() {
            let actual = feats[m * n_frames];
            assert!(
                (actual - expected).abs() < 1e-4,
                "mel[{m}, 0]: rust={actual} vs py={expected}"
            );
        }
    }
}
