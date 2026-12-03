//! Pure-Rust audio conversion, RMS metering, and resampling helpers for mobile FFI.

use std::f64::consts::PI;

use asr_core::SAMPLE_RATE;

/// Decode little-endian signed 16-bit PCM bytes into normalized `[-1.0, 1.0]` f32 samples.
pub fn pcm16_le_to_f32(pcm16_le: &[u8]) -> Result<Vec<f32>, String> {
    if pcm16_le.len() % 2 != 0 {
        return Err(format!(
            "PCM16 byte length must be even, got {} bytes",
            pcm16_le.len()
        ));
    }

    let mut out = Vec::with_capacity(pcm16_le.len() / 2);
    for pair in pcm16_le.chunks_exact(2) {
        let sample = i16::from_le_bytes([pair[0], pair[1]]);
        out.push((sample as f32) / 32768.0);
    }
    Ok(out)
}

/// Compute clamped `[0.0, 1.0]` RMS level for normalized f32 PCM samples.
pub fn compute_f32_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples
        .iter()
        .map(|&s| {
            let v = s as f64;
            v * v
        })
        .sum();
    let rms = (sum_sq / (samples.len() as f64)).sqrt() as f32;
    if rms.is_finite() {
        rms.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Compute clamped `[0.0, 1.0]` RMS level directly from little-endian 16-bit PCM bytes.
pub fn compute_pcm16_le_rms(pcm16_le: &[u8]) -> f32 {
    let count = pcm16_le.len() / 2;
    if count == 0 {
        return 0.0;
    }
    let sum_sq: f64 = pcm16_le
        .chunks_exact(2)
        .map(|pair| {
            let v = (i16::from_le_bytes([pair[0], pair[1]]) as f64) / 32768.0;
            v * v
        })
        .sum();
    ((sum_sq / (count as f64)).sqrt() as f32).clamp(0.0, 1.0)
}

/// Resample mono f32 PCM audio from `src_rate` Hz to 16 kHz using a Hann-windowed sinc filter.
pub fn resample_to_16k(samples: &[f32], src_rate: u32) -> Result<Vec<f32>, String> {
    if !(8_000..=192_000).contains(&src_rate) {
        return Err(format!(
            "unsupported sample rate {src_rate} Hz (expected 8000..=192000)"
        ));
    }

    let target_rate = SAMPLE_RATE as u32;
    if src_rate == target_rate || samples.is_empty() {
        return Ok(samples.to_vec());
    }

    let ratio = (target_rate as f64) / (src_rate as f64);
    let out_len = ((samples.len() as f64) * ratio).round() as usize;
    if out_len == 0 {
        return Ok(Vec::new());
    }

    let cutoff = ratio.min(1.0);
    let half_width_out = 8.0_f64;
    let radius = half_width_out / cutoff;
    let max_idx = (samples.len() - 1) as f64;

    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let center = (i as f64) / ratio;
        let j_start = (center - radius).ceil().max(0.0) as isize;
        let j_end = (center + radius).floor().min(max_idx) as isize;

        let mut acc = 0.0_f64;
        let mut w_sum = 0.0_f64;
        for j in j_start..=j_end {
            let dx = (j as f64) - center;
            let x_scaled = dx * cutoff;
            let sinc = if x_scaled.abs() < 1e-8 {
                1.0
            } else {
                let pix = PI * x_scaled;
                pix.sin() / pix
            };
            let win = 0.5 * (1.0 + (PI * dx / radius).cos());
            let w = cutoff * sinc * win;
            acc += (samples[j as usize] as f64) * w;
            w_sum += w;
        }

        let sample = if w_sum.abs() > 1e-12 {
            (acc / w_sum) as f32
        } else {
            0.0
        };
        out.push(sample.clamp(-1.0, 1.0));
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm16_le_conversion_handles_extremes_and_rejects_odd_bytes() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0i16.to_le_bytes());
        bytes.extend_from_slice(&16384i16.to_le_bytes());
        bytes.extend_from_slice(&(-32768i16).to_le_bytes());

        let samples = pcm16_le_to_f32(&bytes).expect("valid even-length PCM16");
        assert_eq!(samples.len(), 3);
        assert!((samples[0] - 0.0).abs() < 1e-6);
        assert!((samples[1] - 0.5).abs() < 1e-6);
        assert!((samples[2] - (-1.0)).abs() < 1e-6);

        assert!(pcm16_le_to_f32(&[0x01, 0x02, 0x03]).is_err());
    }

    #[test]
    fn rms_computes_expected_levels() {
        assert_eq!(compute_f32_rms(&[]), 0.0);
        assert_eq!(compute_pcm16_le_rms(&[]), 0.0);
        assert_eq!(compute_pcm16_le_rms(&[0x01]), 0.0);

        let full = vec![1.0_f32, -1.0, 1.0, -1.0];
        assert!((compute_f32_rms(&full) - 1.0).abs() < 1e-6);

        let mut half_pcm = Vec::new();
        for v in [16384i16, -16384i16, 16384i16, -16384i16] {
            half_pcm.extend_from_slice(&v.to_le_bytes());
        }
        assert!((compute_pcm16_le_rms(&half_pcm) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn resample_preserves_16k_and_downsamples_48k_and_44k1() {
        let input_16k = vec![0.1_f32, -0.2, 0.3];
        assert_eq!(resample_to_16k(&input_16k, 16_000).unwrap(), input_16k);

        // 1 second of 440 Hz sine at 48 kHz -> 16,000 samples at 16 kHz.
        let n_48k = 48_000;
        let sine_48k: Vec<f32> = (0..n_48k)
            .map(|i| (2.0 * PI * 440.0 * (i as f64) / 48_000.0).sin() as f32 * 0.5)
            .collect();
        let down_from_48k = resample_to_16k(&sine_48k, 48_000).unwrap();
        assert_eq!(down_from_48k.len(), 16_000);
        // Check interior RMS matches sine RMS (0.5 / sqrt(2) ~= 0.3535)
        let interior_rms = compute_f32_rms(&down_from_48k[500..15_500]);
        assert!(
            (interior_rms - 0.3535).abs() < 0.015,
            "unexpected 48k->16k RMS: {interior_rms}"
        );

        // 1 second at 44.1 kHz -> 16,000 samples.
        let n_44k = 44_100;
        let dc_44k = vec![0.25_f32; n_44k];
        let down_from_44k = resample_to_16k(&dc_44k, 44_100).unwrap();
        assert_eq!(down_from_44k.len(), 16_000);
        assert!((down_from_44k[8_000] - 0.25).abs() < 1e-4);

        assert!(resample_to_16k(&input_16k, 1000).is_err());
        assert!(resample_to_16k(&input_16k, 384_000).is_err());
    }
}
