//! Audio input capture (native PipeWire on Linux when available, `cpal` fallback),
//! 16 kHz resampling, and synthesized feedback chimes.

#[cfg(target_os = "linux")]
use std::io::{Read, Write};
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};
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

/// Filter out noisy virtual ALSA plugin names that are not useful microphone choices.
pub fn is_virtual_alsa_plugin(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "null"
            | "lavrate"
            | "samplerate"
            | "speexrate"
            | "speex"
            | "upmix"
            | "vdownmix"
            | "jack"
            | "oss"
    ) || lower.starts_with("usbstream:")
}

/// Parse `pactl list sources` output into physical microphone entries, filtering out `.monitor` sources.
pub fn parse_pactl_sources(
    sources_output: &str,
    default_source: Option<&str>,
) -> Vec<AudioDeviceInfo> {
    let default_name = default_source.map(str::trim).filter(|s| !s.is_empty());
    let mut devices = Vec::new();
    let mut cur_name: Option<String> = None;
    let mut cur_desc: Option<String> = None;

    let flush = |cur_name: &mut Option<String>,
                 cur_desc: &mut Option<String>,
                 out: &mut Vec<AudioDeviceInfo>| {
        let Some(id) = cur_name.take() else {
            *cur_desc = None;
            return;
        };
        let desc = cur_desc.take().unwrap_or_else(|| id.clone());
        if id.ends_with(".monitor") || desc.starts_with("Monitor of ") {
            return;
        }
        let is_default = default_name == Some(id.as_str());
        out.push(AudioDeviceInfo {
            id,
            name: desc,
            is_default,
        });
    };

    for line in sources_output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Source #") {
            flush(&mut cur_name, &mut cur_desc, &mut devices);
        } else if let Some(val) = trimmed.strip_prefix("Name:") {
            cur_name = Some(val.trim().to_string());
        } else if let Some(val) = trimmed.strip_prefix("Description:") {
            cur_desc = Some(val.trim().to_string());
        }
    }
    flush(&mut cur_name, &mut cur_desc, &mut devices);

    // Put the system default microphone first.
    devices.sort_by_key(|d| !d.is_default);
    devices
}

#[cfg(target_os = "linux")]
fn command_exists(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(bin).is_file())
}

#[cfg(target_os = "linux")]
fn list_pipewire_devices() -> Option<Vec<AudioDeviceInfo>> {
    if !command_exists("pactl") || !command_exists("pw-record") {
        return None;
    }

    let default_out = Command::new("pactl")
        .arg("get-default-source")
        .output()
        .ok()?;
    let default_source = if default_out.status.success() {
        Some(String::from_utf8_lossy(&default_out.stdout).into_owned())
    } else {
        None
    };

    let list_out = Command::new("pactl")
        .args(["list", "sources"])
        .output()
        .ok()?;
    if !list_out.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&list_out.stdout);
    let devices = parse_pactl_sources(&text, default_source.as_deref());
    if devices.is_empty() {
        None
    } else {
        Some(devices)
    }
}

#[cfg(not(target_os = "linux"))]
fn list_pipewire_devices() -> Option<Vec<AudioDeviceInfo>> {
    None
}

/// Cross-platform microphone input (native PipeWire on Linux when available, `cpal` fallback).
pub struct CpalAudioInput {
    #[cfg(target_os = "linux")]
    pw_child: Option<Child>,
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
            #[cfg(target_os = "linux")]
            pw_child: None,
            capture_thread: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            buffer: Arc::new(Mutex::new(Vec::new())),
            rms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            source_sample_rate: Arc::new(AtomicU32::new(TARGET_SAMPLE_RATE)),
        }
    }

    fn cleanup_active(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(mut child) = self.pw_child.take() {
            let pid = child.id().to_string();
            let _ = Command::new("kill").args(["-INT", &pid]).status();
            let deadline = std::time::Instant::now() + Duration::from_millis(300);
            while std::time::Instant::now() < deadline {
                if let Ok(Some(_)) = child.try_wait() {
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.capture_thread.take() {
            let _ = handle.join();
        }
        self.rms_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
    }

    #[cfg(target_os = "linux")]
    fn start_pipewire_capture(&mut self, device_id: Option<&str>) -> Result<(), PlatformError> {
        let mut cmd = Command::new("pw-record");
        cmd.args([
            "--latency=20ms",
            "--format=s16",
            "--rate=16000",
            "--channels=1",
        ]);
        if let Some(target) = device_id.filter(|s| !s.is_empty() && *s != "default") {
            cmd.args(["--target", target]);
        }
        cmd.arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| PlatformError::new(format!("failed to start pw-record: {e}")))?;

        // Catch immediate failures (e.g. invalid target or missing PipeWire daemon).
        thread::sleep(Duration::from_millis(60));
        if let Ok(Some(status)) = child.try_wait() {
            let mut err_msg = String::new();
            if let Some(mut err_pipe) = child.stderr.take() {
                let _ = err_pipe.read_to_string(&mut err_msg);
            }
            return Err(PlatformError::new(format!(
                "pw-record exited immediately ({status}): {}",
                err_msg.trim()
            )));
        }

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| PlatformError::new("pw-record stdout unavailable"))?;

        self.source_sample_rate
            .store(TARGET_SAMPLE_RATE, Ordering::Relaxed);
        let buf_ref = Arc::clone(&self.buffer);
        let rms_ref = Arc::clone(&self.rms_bits);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);

        let handle = thread::Builder::new()
            .name("push2text-pw-capture".to_string())
            .spawn(move || {
                let mut raw = [0_u8; 640]; // 20 ms at 16 kHz mono s16le
                let mut carry: Option<u8> = None;
                let mut checked_header = false;

                while !stop_clone.load(Ordering::Relaxed) {
                    let n = match stdout.read(&mut raw) {
                        Ok(0) => break,
                        Ok(n) => n,
                        Err(_) => break,
                    };

                    let mut start_offset = 0_usize;
                    if !checked_header {
                        checked_header = true;
                        if n >= 44 && &raw[..4] == b"RIFF" {
                            start_offset = 44;
                        }
                    }

                    let slice = &raw[start_offset..n];
                    let mut mono = Vec::with_capacity(slice.len() / 2 + 1);
                    let mut idx = 0_usize;

                    if let Some(prev_b) = carry.take() {
                        if let Some(&next_b) = slice.first() {
                            let sample = i16::from_le_bytes([prev_b, next_b]);
                            mono.push(f32::from(sample) / 32768.0);
                            idx = 1;
                        } else {
                            carry = Some(prev_b);
                        }
                    }

                    while idx + 1 < slice.len() {
                        let sample = i16::from_le_bytes([slice[idx], slice[idx + 1]]);
                        mono.push(f32::from(sample) / 32768.0);
                        idx += 2;
                    }
                    if idx < slice.len() {
                        carry = Some(slice[idx]);
                    }

                    if !mono.is_empty() {
                        push_ready_mono(&mono, &buf_ref, &rms_ref);
                    }
                }
            })
            .map_err(|e| PlatformError::new(format!("failed to spawn pw reader thread: {e}")))?;

        self.stop_flag = stop_flag;
        self.pw_child = Some(child);
        self.capture_thread = Some(handle);
        Ok(())
    }

    fn find_cpal_input_device(device_id: Option<&str>) -> Result<cpal::Device, PlatformError> {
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

        #[cfg(target_os = "linux")]
        if let Ok(devices) = host.input_devices() {
            let all: Vec<_> = devices.collect();
            for preferred in ["pipewire", "pulse"] {
                if let Some(dev) = all.iter().find(|d| {
                    d.name()
                        .map(|n| n.eq_ignore_ascii_case(preferred))
                        .unwrap_or(false)
                }) {
                    return Ok(dev.clone());
                }
            }
        }

        host.default_input_device()
            .ok_or_else(|| PlatformError::new("no default audio input device found"))
    }
}

impl Drop for CpalAudioInput {
    fn drop(&mut self) {
        self.cleanup_active();
    }
}

impl AudioInput for CpalAudioInput {
    fn list_devices(&self) -> Result<Vec<AudioDeviceInfo>, PlatformError> {
        if let Some(pw_devices) = list_pipewire_devices() {
            return Ok(pw_devices);
        }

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
                if is_virtual_alsa_plugin(&name) {
                    continue;
                }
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
        self.cleanup_active();
        if let Ok(mut buf) = self.buffer.lock() {
            buf.clear();
        }

        #[cfg(target_os = "linux")]
        if command_exists("pw-record") {
            return self.start_pipewire_capture(device_id);
        }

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
                    let device = Self::find_cpal_input_device(device_name.as_deref())?;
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
                        SampleFormat::I32 => device
                            .build_input_stream(
                                &config,
                                move |data: &[i32], _: &cpal::InputCallbackInfo| {
                                    push_mono_chunk(
                                        data.iter().map(|&s| (s as f32) / 2_147_483_648.0),
                                        channels,
                                        &buf_ref,
                                        &rms_ref,
                                    );
                                },
                                err_fn,
                                None,
                            )
                            .map_err(|e| {
                                PlatformError::new(format!("build i32 input stream failed: {e}"))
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
        #[cfg(target_os = "linux")]
        if self.pw_child.is_some() {
            // Allow the final spoken syllable and PipeWire audio block to flush into stdout.
            thread::sleep(Duration::from_millis(120));
        } else if self.capture_thread.is_some() {
            thread::sleep(Duration::from_millis(60));
        }
        #[cfg(not(target_os = "linux"))]
        if self.capture_thread.is_some() {
            thread::sleep(Duration::from_millis(60));
        }
        self.cleanup_active();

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

    if !mono.is_empty() {
        push_ready_mono(&mono, buf_ref, rms_ref);
    }
}

fn push_ready_mono(mono: &[f32], buf_ref: &Arc<Mutex<Vec<f32>>>, rms_ref: &Arc<AtomicU32>) {
    let sum_sq: f32 = mono.iter().map(|s| s * s).sum();
    let rms = (sum_sq / (mono.len() as f32)).sqrt().clamp(0.0, 1.0);
    rms_ref.store(rms.to_bits(), Ordering::Relaxed);

    if let Ok(mut guard) = buf_ref.lock() {
        if guard.len() < 48_000 * 300 {
            guard.extend_from_slice(mono);
        }
    }
}

fn find_preferred_output_device() -> Option<cpal::Device> {
    let host = cpal::default_host();
    #[cfg(target_os = "linux")]
    if let Ok(devices) = host.output_devices() {
        let all: Vec<_> = devices.collect();
        for preferred in ["pipewire", "pulse"] {
            if let Some(dev) = all.iter().find(|d| {
                d.name()
                    .map(|n| n.eq_ignore_ascii_case(preferred))
                    .unwrap_or(false)
            }) {
                return Some(dev.clone());
            }
        }
    }
    host.default_output_device()
}

#[cfg(target_os = "linux")]
fn play_feedback_tone_pipewire(is_start: bool) -> bool {
    if !command_exists("pw-play") {
        return false;
    }
    let sample_rate = 16_000_u32;
    let total_frames = (sample_rate as f32 * 0.065) as usize;
    let data_bytes = (total_frames * 2) as u32;
    let riff_size = 36_u32 + data_bytes;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2_u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16_u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    let f0 = if is_start { 520.0_f32 } else { 660.0_f32 };
    let f1 = if is_start { 740.0_f32 } else { 440.0_f32 };
    let mut phase = 0.0_f32;
    for i in 0..total_frames {
        let progress = (i as f32) / (total_frames as f32);
        let freq = f0 + (f1 - f0) * progress;
        let env = (std::f32::consts::PI * progress).sin();
        phase += 2.0 * std::f32::consts::PI * freq / (sample_rate as f32);
        let sample = (phase.sin() * env * 0.12 * 32767.0) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
    }

    if let Ok(mut child) = Command::new("pw-play")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&wav);
        }
        let _ = child.wait();
    }
    true
}

/// Play a soft synthesized start or stop feedback chime on a detached background thread.
pub fn play_feedback_tone(is_start: bool) {
    std::thread::spawn(move || {
        #[cfg(target_os = "linux")]
        if play_feedback_tone_pipewire(is_start) {
            return;
        }

        let Some(device) = find_preferred_output_device() else {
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

    #[test]
    fn parse_pactl_sources_filters_monitors_and_marks_default() {
        let sample = "\
Source #2301
\tName: alsa_output.pci.monitor
\tDescription: Monitor of Built-in Audio
Source #2302
\tName: alsa_input.pci.analog
\tDescription: Built-in Audio Analog Stereo
Source #2303
\tName: alsa_input.usb-046d_0821.analog-stereo
\tDescription: HD Webcam C910 Analog Stereo
";
        let devs = parse_pactl_sources(sample, Some("alsa_input.usb-046d_0821.analog-stereo"));
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].name, "HD Webcam C910 Analog Stereo");
        assert!(devs[0].is_default);
        assert_eq!(devs[1].name, "Built-in Audio Analog Stereo");
        assert!(!devs[1].is_default);
    }

    #[test]
    fn filters_virtual_alsa_plugins() {
        assert!(is_virtual_alsa_plugin("speexrate"));
        assert!(is_virtual_alsa_plugin("usbstream:CARD=NVidia"));
        assert!(!is_virtual_alsa_plugin("pipewire"));
        assert!(!is_virtual_alsa_plugin("default:CARD=S3"));
    }

    #[test]
    #[ignore]
    fn live_pipewire_capture_smoke() {
        let mut input = CpalAudioInput::new();
        let devs = input.list_devices().unwrap();
        assert!(!devs.is_empty(), "expected at least one PipeWire mic");
        input.start_capture(Some("default")).unwrap();
        thread::sleep(Duration::from_millis(500));
        let samples = input.stop_capture().unwrap();
        assert!(
            samples.len() >= 4000,
            "expected >= 4000 samples in 500ms, got {}",
            samples.len()
        );
    }
}
