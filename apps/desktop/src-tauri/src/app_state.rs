//! Shared application state and dictation orchestrator for Push2Text Desktop.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asr_core::{AsrConfig, AsrEngine, ReplacementRule, TranscriptionResult};
use platform::{
    play_feedback_tone, AudioInput, CpalAudioInput, HotkeyBackend, HotkeyEvent, SystemTextInjector,
    TextInjector, X11HotkeyWatcher,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

use crate::ipc::{default_socket_path, start_ipc_server, IpcServerGuard};
use crate::storage::{load_history, load_settings, save_history, AppSettings, HistoryEntry, StoragePaths};

#[derive(Debug, Clone, Serialize)]
pub struct OverlayStatePayload {
    pub status: String, // "idle" | "recording" | "processing"
    pub rms: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranscriptionResultDto {
    pub text: String,
    pub audio_duration_ms: u64,
    pub vad_ms: u64,
    pub features_ms: u64,
    pub infer_ms: u64,
    pub processing_ms: u64,
    pub rtf: f32,
    pub chunks: usize,
}

impl From<TranscriptionResult> for TranscriptionResultDto {
    fn from(r: TranscriptionResult) -> Self {
        Self {
            text: r.text,
            audio_duration_ms: r.audio_duration_ms,
            vad_ms: r.vad_ms,
            features_ms: r.features_ms,
            infer_ms: r.infer_ms,
            processing_ms: r.processing_ms,
            rtf: r.rtf,
            chunks: r.chunks,
        }
    }
}

pub struct AppState {
    pub paths: StoragePaths,
    pub settings: Mutex<AppSettings>,
    pub history: Mutex<Vec<HistoryEntry>>,
    pub engine: Mutex<Option<AsrEngine>>,
    pub audio: Mutex<CpalAudioInput>,
    pub injector: SystemTextInjector,
    pub hotkey: Mutex<X11HotkeyWatcher>,
    pub ipc_guard: Mutex<Option<IpcServerGuard>>,
    pub is_recording: Arc<AtomicBool>,
    pub is_paused: Arc<AtomicBool>,
    pub last_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn initialize(hotkey_tx: mpsc::Sender<HotkeyEvent>) -> Result<Self, String> {
        let paths = StoragePaths::resolve()?;
        let settings = load_settings(&paths);
        let history = load_history(&paths);

        let ipc_guard = match start_ipc_server(default_socket_path(), hotkey_tx.clone()) {
            Ok(guard) => Some(guard),
            Err(err) => {
                eprintln!("[push2text] IPC listener disabled: {err}");
                None
            }
        };

        let watcher = X11HotkeyWatcher::new(move |ev| {
            let _ = hotkey_tx.send(ev);
        });

        let state = Self {
            paths,
            settings: Mutex::new(settings.clone()),
            history: Mutex::new(history),
            engine: Mutex::new(None),
            audio: Mutex::new(CpalAudioInput::new()),
            injector: SystemTextInjector::new(),
            hotkey: Mutex::new(watcher),
            ipc_guard: Mutex::new(ipc_guard),
            is_recording: Arc::new(AtomicBool::new(false)),
            is_paused: Arc::new(AtomicBool::new(false)),
            last_error: Mutex::new(None),
        };

        if let Err(err) = state.reload_engine(&settings) {
            state.set_last_error(Some(err));
        }
        if let Err(err) = state.apply_hotkey(&settings) {
            state.set_last_error(Some(err));
        }

        Ok(state)
    }

    pub fn set_last_error(&self, err: Option<String>) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = err;
        }
    }

    pub fn reload_engine(&self, settings: &AppSettings) -> Result<(), String> {
        let model_dir = settings.model_dir.trim();
        if model_dir.is_empty() {
            if let Ok(mut guard) = self.engine.lock() {
                *guard = None;
            }
            return Err("Не указана папка с моделью GigaAM-v4 (model.onnx)".to_string());
        }

        let vad_model_path = if settings.vad_model_path.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(settings.vad_model_path.trim()))
        };
        let ort_dylib_path = if settings.ort_dylib_path.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(settings.ort_dylib_path.trim()))
        };

        let cfg = AsrConfig {
            model_dir: PathBuf::from(model_dir),
            vad_model_path,
            ort_dylib_path,
            intra_op_threads: settings.intra_op_threads,
            expected_model_sha256: None,
            expected_weights_sha256: None,
            expected_vad_sha256: None,
        };

        let new_engine = AsrEngine::load(&cfg).map_err(|e| e.to_string())?;
        let mut guard = self
            .engine
            .lock()
            .map_err(|_| "engine mutex poisoned".to_string())?;
        *guard = Some(new_engine);
        self.set_last_error(None);
        Ok(())
    }

    pub fn apply_hotkey(&self, settings: &AppSettings) -> Result<(), String> {
        let mut watcher = self
            .hotkey
            .lock()
            .map_err(|_| "hotkey mutex poisoned".to_string())?;
        watcher
            .register(&settings.shortcut, settings.hotkey_mode())
            .map_err(|e| e.to_string())
    }

    pub fn record_history_entry(&self, settings: &AppSettings, res: &TranscriptionResult) {
        if !settings.save_history || res.text.is_empty() {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let entry = HistoryEntry {
            id: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(now),
            timestamp_unix: now,
            text: res.text.clone(),
            audio_duration_ms: res.audio_duration_ms,
            processing_ms: res.processing_ms,
            rtf: res.rtf,
        };

        if let Ok(mut hist) = self.history.lock() {
            hist.insert(0, entry);
            hist.truncate(100);
            let _ = save_history(&self.paths, &hist);
        }
    }
}

/// Spawn background threads that handle global hotkeys and stream live RMS to the overlay.
pub fn start_dictation_orchestrator(app: AppHandle, hotkey_rx: mpsc::Receiver<HotkeyEvent>) {
    // 1. Hotkey event processor
    let app_for_keys = app.clone();
    std::thread::Builder::new()
        .name("push2text-orchestrator".to_string())
        .spawn(move || {
            for event in hotkey_rx {
                let state = app_for_keys.state::<AppState>();
                if state.is_paused.load(Ordering::Relaxed) {
                    continue;
                }
                match event {
                    HotkeyEvent::StartRecording => handle_start(&app_for_keys, &state),
                    HotkeyEvent::StopRecording => handle_stop_and_paste(&app_for_keys, &state),
                    HotkeyEvent::ToggleRecording => {
                        if state.is_recording.load(Ordering::Relaxed) {
                            handle_stop_and_paste(&app_for_keys, &state);
                        } else {
                            handle_start(&app_for_keys, &state);
                        }
                    }
                }
            }
        })
        .ok();

    // 2. Live RMS emitter while recording
    let app_for_rms = app;
    std::thread::Builder::new()
        .name("push2text-rms-meter".to_string())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(50));
            let state = app_for_rms.state::<AppState>();
            if state.is_recording.load(Ordering::Relaxed) {
                let rms = state
                    .audio
                    .lock()
                    .map(|a| a.current_rms())
                    .unwrap_or(0.0);
                let _ = app_for_rms.emit(
                    "overlay-state",
                    OverlayStatePayload {
                        status: "recording".to_string(),
                        rms,
                    },
                );
            }
        })
        .ok();
}

fn handle_start(app: &AppHandle, state: &AppState) {
    if state.is_recording.load(Ordering::Relaxed) {
        return;
    }

    let settings = match state.settings.lock() {
        Ok(g) => g.clone(),
        Err(_) => return,
    };

    let start_res = state
        .audio
        .lock()
        .map_err(|_| "audio mutex poisoned".to_string())
        .and_then(|mut a| {
            a.start_capture(Some(settings.device_id.as_str()))
                .map_err(|e| e.to_string())
        });

    if let Err(err) = start_res {
        state.set_last_error(Some(err.clone()));
        let _ = app.emit("dictation-error", err);
        return;
    }

    state.is_recording.store(true, Ordering::Relaxed);
    if settings.play_sounds {
        play_feedback_tone(true);
    }

    show_overlay(app);
    let _ = app.emit(
        "overlay-state",
        OverlayStatePayload {
            status: "recording".to_string(),
            rms: 0.0,
        },
    );
}

fn handle_stop_and_paste(app: &AppHandle, state: &AppState) {
    if !state.is_recording.swap(false, Ordering::Relaxed) {
        return;
    }

    let settings = match state.settings.lock() {
        Ok(g) => g.clone(),
        Err(_) => {
            hide_overlay(app);
            return;
        }
    };

    if settings.play_sounds {
        play_feedback_tone(false);
    }

    let _ = app.emit(
        "overlay-state",
        OverlayStatePayload {
            status: "processing".to_string(),
            rms: 0.0,
        },
    );

    let samples = match state.audio.lock() {
        Ok(mut a) => match a.stop_capture() {
            Ok(s) => s,
            Err(e) => {
                let msg = e.to_string();
                state.set_last_error(Some(msg.clone()));
                let _ = app.emit("dictation-error", msg);
                hide_overlay(app);
                return;
            }
        },
        Err(_) => {
            hide_overlay(app);
            return;
        }
    };

    if samples.is_empty() {
        let msg = "Аудиозапись пуста — проверьте выбранный микрофон в Настройках".to_string();
        state.set_last_error(Some(msg.clone()));
        let _ = app.emit("dictation-error", msg);
        hide_overlay(app);
        return;
    }

    let peak = samples
        .iter()
        .copied()
        .map(f32::abs)
        .fold(0.0_f32, f32::max);

    let rules: Vec<ReplacementRule> = settings.replacements.iter().map(Into::into).collect();
    let result = {
        let mut engine_guard = match state.engine.lock() {
            Ok(g) => g,
            Err(_) => {
                hide_overlay(app);
                return;
            }
        };
        let Some(engine) = engine_guard.as_mut() else {
            let msg = "Модель ASR не загружена — проверьте путь в Настройках".to_string();
            state.set_last_error(Some(msg.clone()));
            let _ = app.emit("dictation-error", msg);
            hide_overlay(app);
            return;
        };
        engine.transcribe(&samples, &rules, settings.allow_multiline)
    };

    let _ = app.emit(
        "overlay-state",
        OverlayStatePayload {
            status: "idle".to_string(),
            rms: 0.0,
        },
    );
    hide_overlay(app);
    std::thread::sleep(Duration::from_millis(20));

    match result {
        Ok(res) => {
            eprintln!(
                "[push2text] audio={}ms peak={:.3} chunks={} vad={}ms asr={}ms chars={}",
                res.audio_duration_ms,
                peak,
                res.chunks,
                res.vad_ms,
                res.infer_ms,
                res.text.chars().count()
            );
            if !res.text.is_empty() {
                if let Err(err) = state.injector.inject_text(&res.text, &settings.paste_options())
                {
                    let msg = err.to_string();
                    state.set_last_error(Some(msg.clone()));
                    let _ = app.emit("dictation-error", msg);
                } else {
                    state.set_last_error(None);
                }
                state.record_history_entry(&settings, &res);
                let _ = app.emit("dictation-completed", TranscriptionResultDto::from(res));
            }
        }
        Err(err) => {
            let msg = err.to_string();
            eprintln!("[push2text] transcription error: {msg}");
            state.set_last_error(Some(msg.clone()));
            let _ = app.emit("dictation-error", msg);
        }
    }
}

fn show_overlay(app: &AppHandle) {
    if let Some(overlay) = app.get_webview_window("overlay") {
        if let Ok(Some(monitor)) = overlay.primary_monitor() {
            let size = monitor.size();
            let pos = monitor.position();
            if let Ok(win_size) = overlay.outer_size() {
                let x = pos.x + ((size.width as i32 - win_size.width as i32) / 2);
                let y = pos.y + (size.height as i32 - win_size.height as i32 - 64);
                let _ = overlay.set_position(PhysicalPosition::new(x, y));
            }
        }
        let _ = overlay.show();
    }
}

fn hide_overlay(app: &AppHandle) {
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.hide();
    }
}
