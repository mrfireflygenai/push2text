//! CLI benchmark example for the desktop GigaAM-Dev ONNX RNN-T engine on
//! 16 kHz mono PCM16 WAV files.
//!
//! Build/run with: `cargo run -p asr-core --example transcribe_gigaam_wav -- ...`

use std::path::PathBuf;
use std::time::Instant;

use asr_core::{GigaamDevConfig, GigaamDevEngine, SAMPLE_RATE};

fn read_wav_16k_mono(path: &PathBuf) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.sample_rate != SAMPLE_RATE as u32 || spec.bits_per_sample != 16 {
        return Err(format!(
            "expected 16 kHz mono 16-bit PCM WAV, got {} Hz, {} ch, {} bits",
            spec.sample_rate, spec.channels, spec.bits_per_sample
        ));
    }
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.map(|v| f32::from(v) / 32768.0))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(samples)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut model_dir: Option<PathBuf> = None;
    let mut vad_path: Option<PathBuf> = None;
    let mut ort_lib: Option<PathBuf> = None;
    let mut threads: usize = 0;
    let mut verify_sha = false;
    let mut wav_files: Vec<PathBuf> = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--model-dir" => model_dir = args.next().map(PathBuf::from),
            "--vad" => vad_path = args.next().map(PathBuf::from),
            "--ort-lib" => ort_lib = args.next().map(PathBuf::from),
            "--verify-sha" => verify_sha = true,
            "--threads" => {
                let val = args.next().ok_or("--threads requires a number")?;
                threads = val.parse()?;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: transcribe_gigaam_wav --model-dir DIR [--vad silero_vad.onnx] [--ort-lib PATH] [--verify-sha] [--threads N] <file1.wav>..."
                );
                return Ok(());
            }
            _ => wav_files.push(PathBuf::from(arg)),
        }
    }

    let model_dir = model_dir.ok_or("missing --model-dir DIR")?;
    if wav_files.is_empty() {
        return Err("provide at least one 16 kHz mono 16-bit WAV file".into());
    }

    let t_load = Instant::now();
    let mut engine = GigaamDevEngine::load(&GigaamDevConfig {
        model_dir,
        vad_model_path: vad_path,
        ort_dylib_path: ort_lib,
        intra_op_threads: threads,
        expected_encoder_sha256: verify_sha
            .then(|| asr_core::GIGAAM_DEV_ENCODER_SHA256.to_string()),
        expected_decoder_sha256: verify_sha
            .then(|| asr_core::GIGAAM_DEV_DECODER_SHA256.to_string()),
        expected_joint_sha256: verify_sha.then(|| asr_core::GIGAAM_DEV_JOINT_SHA256.to_string()),
        expected_vocab_sha256: verify_sha.then(|| asr_core::GIGAAM_DEV_VOCAB_SHA256.to_string()),
        expected_config_sha256: verify_sha.then(|| asr_core::GIGAAM_DEV_CONFIG_SHA256.to_string()),
        expected_vad_sha256: None,
    })?;
    println!("Loaded in {:.2} s", t_load.elapsed().as_secs_f64());

    for wav in &wav_files {
        let samples = read_wav_16k_mono(wav).map_err(|e| format!("{}: {e}", wav.display()))?;
        let res = engine.transcribe(&samples, &[], false)?;
        let speedup = if res.rtf > 0.0 { 1.0 / res.rtf } else { 0.0 };
        println!("=== {} ===", wav.display());
        println!(
            "Text: {}",
            if res.text.is_empty() {
                "<empty / silence>"
            } else {
                &res.text
            }
        );
        println!(
            "Stats: audio {:.2} s | chunks {} | vad {} ms | features {} ms | infer {} ms | total {} ms | RTF {:.4} ({:.1}x)",
            (res.audio_duration_ms as f64) / 1000.0,
            res.chunks,
            res.vad_ms,
            res.features_ms,
            res.infer_ms,
            res.processing_ms,
            res.rtf,
            speedup
        );
    }

    Ok(())
}
