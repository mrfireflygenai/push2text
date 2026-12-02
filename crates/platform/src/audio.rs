//! Audio input capture via `cpal`, 16 kHz resampling, and synthesized feedback chimes.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};

use crate::{AudioDeviceInfo, AudioInput, PlatformError};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Resample mono `f32` audio from `src_rate` Hz to `16_000 Hz` using windowed/linear averaging.
pub fn resample_to_16k(samples: &[f32], src_rate: u32) -> Vec<f32> {
    if samples.is_empty() || src_rate == 0 {
        return Vec::new();
    }
    if src_rate == TARGET_SAMPLE_RATE {
        return samples.to_vec();
    }

    let ratio = (src_rate as f64) / (TARGET_SAMPLE_RATE as f64);
    let out_len = ((samples.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);

    if src_rate > TARGET_SAMPLE_RATE {
        // Box-average within each source step window to suppress aliasing before linear interpolation.
        let half_win = (ratio * 0.5).max(1.0);
        for i in 0..out_len {
            let center = (i as f64) * ratio;
            let left = (center - half_win).floor().max(0.0) as usize;
            let right = (center + half_win).ceil().min((samples.len() - 1) as f64) as usize;
            let mut sum = 0.0_f32;
            let mut count = 0_usize;
            for &s in &samples[left..=right] {
                sum += s;
                count += 1;
            }
            out.push(if count > 0 { sum / (count as f32) } else { 0.0 });
        }
    } else {
        for i in 0..out_len {
            let pos = (i as f64) * ratio;
            let idx = (pos.floor() as usize).min(samples.len() - 1);
            let next = (idx + 1).min(samples.len() - 1);
            let frac = (pos - (idx as f64)) as f32;
            out.push(samples[idx] * (1.0 - frac) + samples[next] * frac);
        }
    }

    out
}

/// Cross-platform microphone input backed by `cpal`.
pub struct CpalAudioInput {
    capture_thread: Option<JoinHandle<()>>,
    stop_flag: Arc<AtomicBool>,
    buffer: Arc<Mutex<Vec<f32>>>,
    rms_bits: Arc<AtomicU32>,
    source_sample_rate: Arc<AtomicU32>,
}

impl Default for CpalAudioInput {
    fn default() -> Self {
        Self::new()
    }
}

impl CpalAudioInput {
    pub fn new() -> Self {
        Self {
            capture_thread: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            buffer: Arc::new(Mutex::new(Vec::new())),
            rms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            source_sample_rate: Arc::new(AtomicU32::new(TARGET_SAMPLE_RATE)),
        }
    }

    fn find_device(device_id: Option<&str>) -> Result<cpal::Device, PlatformError> {
        let host = cpal::default_host();
        if let Some(target_id) = device_id.filter(|s| !s.is_empty() && *s != "default") {
            let devices = host
                .input_devices()
                .map_err(|e| PlatformError::new(format!("cannot enumerate input devices: {e}")))?;
            for dev in devices {
                if let Ok(name) = dev.name() {
                    if name == target_id {
                        return Ok(dev);
                    }
                }
            }
        }
        host.default_input_device()
            .ok_or_else(|| PlatformError::new("no default audio input device found"))
    }
}

impl Drop for CpalAudioInput {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.capture_thread.take() {
            let _ = handle.join();
        }
    }
}

impl AudioInput for CpalAudioInput {
    fn list_devices(&self) -> Result<Vec<AudioDeviceInfo>, PlatformError> {
        let host = cpal::default_host();
        let default_name = host
            .default_input_device()
            .and_then(|d| d.name().ok());

        let devices = host
            .input_devices()
            .map_err(|e| PlatformError::new(format!("cannot list audio devices: {e}")))?;

        let mut list = Vec::new();
        for dev in devices {
            if let Ok(name) = dev.name() {
                let is_default = default_name.as_deref() == Some(name.as_str());
                list.push(AudioDeviceInfo {
                    id: name.clone(),
                    name,
                    is_default,
                });
            }
        }
        Ok(list)
    }

    fn start_capture(&mut self, device_id: Option<&str>) -> Result<(), PlatformError> {
        // Stop any previous capture cleanly before starting a new one.
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.capture_thread.take() {
            let _ = handle.join();
        }

        if let Ok(mut buf) = self.buffer.lock() {
            buf.clear();
        }
        self.rms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let buf_ref = Arc::clone(&self.buffer);
        let rms_ref = Arc::clone(&self.rms_bits);
        let rate_ref = Arc::clone(&self.source_sample_rate);
        let device_name = device_id.map(str::to_string);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), PlatformError>>();

        let handle = thread::Builder::new()
            .name("push2text-cpal-capture".to_string())
            .spawn(move || {
                let build_res = (|| -> Result<cpal::Stream, PlatformError> {
                    let device = Self::find_device(device_name.as_deref())?;
                    let supported = device.default_input_config().map_err(|e| {
                        PlatformError::new(format!("cannot get default input config: {e}"))
                    })?;

                    let sample_format = supported.sample_format();
                    let channels = supported.channels() as usize;
                    let config: StreamConfig = supported.into();
                    rate_ref.store(config.sample_rate.0, Ordering::Relaxed);

                    let err_fn = |err| {
                        let _ = err;
                    };

                    let stream = match sample_format {
                        SampleFormat::F32 => device
                            .build_input_stream(
                                &config,
                                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                                    push_mono_chunk(
                                        data.iter().copied(),
                                        channels,
                                        &buf_ref,
                                        &rms_ref,
                                    );
                                },
                                err_fn,
                                None,
                            )
                            .map_err(|e| {
                                PlatformError::new(format!("build f32 input stream failed: {e}"))
                            })?,
                        SampleFormat::I16 => device
                            .build_input_stream(
                                &config,
                                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                                    push_mono_chunk(
                                        data.iter().map(|&s| f32::from(s) / 32768.0),
                                        channels,
                                        &buf_ref,
                                        &rms_ref,
                                    );
                                },
                                err_fn,
                                None,
                            )
                            .map_err(|e| {
                                PlatformError::new(format!("build i16 input stream failed: {e}"))
                            })?,
                        SampleFormat::U16 => device
                            .build_input_stream(
                                &config,
                                move |data: &[u16], _: &cpal::InputCallbackInfo| {
                                    push_mono_chunk(
                                        data.iter().map(|&s| (f32::from(s) - 32768.0) / 32768.0),
                                        channels,
                                        &buf_ref,
                                        &rms_ref,
                                    );
                                },
                                err_fn,
                                None,
                            )
                            .map_err(|e| {
                                PlatformError::new(format!("build u16 input stream failed: {e}"))
                            })?,
                        other => {
                            return Err(PlatformError::new(format!(
                                "unsupported input sample format: {other:?}"
                            )))
                        }
                    };

                    stream.play().map_err(|e| {
                        PlatformError::new(format!("failed to start audio capture: {e}"))
                    })?;
                    Ok(stream)
                })();

                match build_res {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        while !stop_clone.load(Ordering::Relaxed) {
                            thread::sleep(Duration::from_millis(10));
                        }
                        drop(stream);
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                    }
                }
            })
            .map_err(|e| PlatformError::new(format!("failed to spawn capture thread: {e}")))?;

        match ready_rx.recv() {
            Ok(Ok(())) => {
                self.stop_flag = stop_flag;
                self.capture_thread = Some(handle);
                Ok(())
            }
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err(PlatformError::new("audio capture thread exited unexpectedly"))
            }
        }
    }

    fn stop_capture(&mut self) -> Result<Vec<f32>, PlatformError> {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.capture_thread.take() {
            let _ = handle.join();
        }
        self.rms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);

        let raw = {
            let mut guard = self
                .buffer
                .lock()
                .map_err(|_| PlatformError::new("audio buffer mutex poisoned"))?;
            std::mem::take(&mut *guard)
        };

        let src_rate = self.source_sample_rate.load(Ordering::Relaxed);
        Ok(resample_to_16k(&raw, src_rate))
    }

    fn current_rms(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed))
    }
}

fn push_mono_chunk<I>(
    iter: I,
    channels: usize,
    buf_ref: &Arc<Mutex<Vec<f32>>>,
    rms_ref: &Arc<AtomicU32>,
) where
    I: Iterator<Item = f32>,
{
    let ch = channels.max(1);
    let mut mono = Vec::new();
    let mut acc = 0.0_f32;
    let mut count = 0_usize;

    for sample in iter {
        acc += sample;
        count += 1;
        if count == ch {
            mono.push(acc / (ch as f32));
            acc = 0.0;
            count = 0;
        }
    }

    if mono.is_empty() {
        return;
    }

    let sum_sq: f32 = mono.iter().map(|s| s * s).sum();
    let rms = (sum_sq / (mono.len() as f32)).sqrt().clamp(0.0, 1.0);
    rms_ref.store(rms.to_bits(), Ordering::Relaxed);

    if let Ok(mut guard) = buf_ref.lock() {
        // Cap in-memory capture at ~5 minutes at 48 kHz to prevent unbounded growth.
        if guard.len() < 48_000 * 300 {
            guard.extend_from_slice(&mono);
        }
    }
}

/// Play a soft synthesized start or stop feedback chime on a detached background thread.
pub fn play_feedback_tone(is_start: bool) {
    std::thread::spawn(move || {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return;
        };
        let Ok(supported) = device.default_output_config() else {
            return;
        };
        let format = supported.sample_format();
        let channels = supported.channels() as usize;
        let config: StreamConfig = supported.into();
        let sample_rate = config.sample_rate.0 as f32;
        let total_frames = ((sample_rate * 0.065) as usize).max(1);

        let f0 = if is_start { 520.0_f32 } else { 660.0_f32 };
        let f1 = if is_start { 740.0_f32 } else { 440.0_f32 };
        let mut frame_pos = 0_usize;
        let mut phase = 0.0_f32;

        let next_sample = move || -> f32 {
            if frame_pos >= total_frames {
                return 0.0;
            }
            let progress = (frame_pos as f32) / (total_frames as f32);
            let freq = f0 + (f1 - f0) * progress;
            let env = (std::f32::consts::PI * progress).sin();
            phase += 2.0 * std::f32::consts::PI * freq / sample_rate;
            frame_pos += 1;
            phase.sin() * env * 0.12
        };

        let stream = match format {
            SampleFormat::F32 => {
                let mut gen = next_sample;
                device.build_output_stream(
                    &config,
                    move |out: &mut [f32], _| {
                        for frame in out.chunks_mut(channels.max(1)) {
                            let val = gen();
                            for s in frame {
                                *s = val;
                            }
                        }
                    },
                    |_| {},
                    None,
                )
            }
            SampleFormat::I16 => {
                let mut gen = next_sample;
                device.build_output_stream(
                    &config,
                    move |out: &mut [i16], _| {
                        for frame in out.chunks_mut(channels.max(1)) {
                            let val = (gen() * 32767.0) as i16;
                            for s in frame {
                                *s = val;
                            }
                        }
                    },
                    |_| {},
                    None,
                )
            }
            _ => return,
        };

        if let Ok(stream) = stream {
            if stream.play().is_ok() {
                std::thread::sleep(Duration::from_millis(85));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_passthrough_at_16k() {
        let input = vec![0.1_f32, -0.2, 0.3, -0.4];
        assert_eq!(resample_to_16k(&input, 16_000), input);
    }

    #[test]
    fn resample_48k_to_16k_preserves_duration_and_amplitude() {
        let input: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48_000.0).sin() * 0.5)
            .collect();
        let out = resample_to_16k(&input, 48_000);
        assert_eq!(out.len(), 16_000);
        let max_amp = out.iter().copied().map(f32::abs).fold(0.0_f32, f32::max);
        assert!(max_amp > 0.45 && max_amp <= 0.51, "max_amp={max_amp}");
    }
}
