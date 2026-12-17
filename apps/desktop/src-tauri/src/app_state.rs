//! Shared application state and dictation orchestrator for Push2Text Desktop.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asr_core::{
    GigaamDevConfig, GigaamDevEngine, ReplacementRule, TranscriptionResult,
    GIGAAM_DEV_CONFIG_SHA256, GIGAAM_DEV_DECODER_SHA256, GIGAAM_DEV_ENCODER_SHA256,
    GIGAAM_DEV_JOINT_SHA256, GIGAAM_DEV_VOCAB_SHA256,
};
use platform::{
    play_feedback_tone, AudioInput, CpalAudioInput, HotkeyBackend, HotkeyEvent, SystemTextInjector,
    TextInjector, X11HotkeyWatcher,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

use crate::i18n::{err_asr_not_loaded, err_empty_audio, err_model_dir_missing, resolve_lang};
use crate::ipc::{
    default_socket_path, start_ipc_server, IpcCommand, IpcServerGuard, SingleInstanceGuard,
};
use crate::storage::{load_history, load_settings, save_history, AppSettings, HistoryEntry, StoragePaths};

/// Unified events consumed by the background dictation orchestrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrchestratorEvent {
    Hotkey(HotkeyEvent),
    ShowMainWindow,
}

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
    pub engine: Mutex<Option<GigaamDevEngine>>,
    pub audio: Mutex<CpalAudioInput>,
    pub injector: SystemTextInjector,
    pub hotkey: Mutex<X11HotkeyWatcher>,
    pub ipc_guard: Mutex<Option<IpcServerGuard>>,
    pub single_instance: Mutex<Option<SingleInstanceGuard>>,
    pub is_recording: Arc<AtomicBool>,
    pub is_paused: Arc<AtomicBool>,
    pub overlay_gen: Arc<AtomicU64>,
    pub last_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn initialize(
        event_tx: mpsc::Sender<OrchestratorEvent>,
        single_instance: Option<SingleInstanceGuard>,
    ) -> Result<Self, String> {
        let paths = StoragePaths::resolve()?;
        let settings = load_settings(&paths);
        let history = load_history(&paths);

        let ipc_tx = event_tx.clone();
        let ipc_guard = match start_ipc_server(default_socket_path(), move |cmd| {
            let ev = match cmd {
                IpcCommand::Toggle => OrchestratorEvent::Hotkey(HotkeyEvent::ToggleRecording),
                IpcCommand::ShowMainWindow => OrchestratorEvent::ShowMainWindow,
            };
            let _ = ipc_tx.send(ev);
        }) {
            Ok(guard) => Some(guard),
            Err(err) => {
                eprintln!("[push2text] IPC listener disabled: {err}");
                None
            }
        };

        let watcher = X11HotkeyWatcher::new(move |ev| {
            let _ = event_tx.send(OrchestratorEvent::Hotkey(ev));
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
            single_instance: Mutex::new(single_instance),
            is_recording: Arc::new(AtomicBool::new(false)),
            is_paused: Arc::new(AtomicBool::new(false)),
            overlay_gen: Arc::new(AtomicU64::new(0)),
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

    pub fn cancel_active_recording(&self, app: &AppHandle) {
        if self.is_recording.swap(false, Ordering::SeqCst) {
            if let Ok(mut audio) = self.audio.lock() {
                let _ = audio.stop_capture();
            }
        }
        hide_overlay(app, &self.overlay_gen);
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
            return Err(err_model_dir_missing(resolve_lang(&settings.language)));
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

        let cfg = GigaamDevConfig {
            model_dir: PathBuf::from(model_dir),
            vad_model_path,
            ort_dylib_path,
            intra_op_threads: settings.intra_op_threads,
            expected_encoder_sha256: Some(GIGAAM_DEV_ENCODER_SHA256.to_string()),
            expected_decoder_sha256: Some(GIGAAM_DEV_DECODER_SHA256.to_string()),
            expected_joint_sha256: Some(GIGAAM_DEV_JOINT_SHA256.to_string()),
            expected_vocab_sha256: Some(GIGAAM_DEV_VOCAB_SHA256.to_string()),
            expected_config_sha256: Some(GIGAAM_DEV_CONFIG_SHA256.to_string()),
            expected_vad_sha256: None,
        };

        let new_engine = GigaamDevEngine::load(&cfg).map_err(|e| e.to_string())?;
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

/// Spawn background threads that handle global hotkeys, IPC window focus, and live RMS streaming.
pub fn start_dictation_orchestrator(app: AppHandle, event_rx: mpsc::Receiver<OrchestratorEvent>) {
    // 1. Hotkey & IPC event processor
    let app_for_keys = app.clone();
    std::thread::Builder::new()
        .name("push2text-orchestrator".to_string())
        .spawn(move || {
            for event in event_rx {
                match event {
                    OrchestratorEvent::ShowMainWindow => {
                        show_main_window(&app_for_keys);
                    }
                    OrchestratorEvent::Hotkey(hk) => {
                        let state = app_for_keys.state::<AppState>();
                        if state.is_paused.load(Ordering::Relaxed) {
                            continue;
                        }
                        match hk {
                            HotkeyEvent::StartRecording => handle_start(&app_for_keys, &state),
                            HotkeyEvent::StopRecording => {
                                handle_stop_and_paste(&app_for_keys, &state)
                            }
                            HotkeyEvent::ToggleRecording => {
                                if state.is_recording.load(Ordering::Acquire) {
                                    handle_stop_and_paste(&app_for_keys, &state);
                                } else {
                                    handle_start(&app_for_keys, &state);
                                }
                            }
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
            if !state.is_recording.load(Ordering::Acquire) {
                continue;
            }
            let rms = state
                .audio
                .try_lock()
                .map(|a| a.current_rms())
                .unwrap_or(0.0);
            if state.is_recording.load(Ordering::Acquire) {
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

struct OverlayHideGuard<'a> {
    app: &'a AppHandle,
    overlay_gen: &'a Arc<AtomicU64>,
    dismissed: bool,
}

impl<'a> OverlayHideGuard<'a> {
    fn new(app: &'a AppHandle, overlay_gen: &'a Arc<AtomicU64>) -> Self {
        Self {
            app,
            overlay_gen,
            dismissed: false,
        }
    }

    fn dismiss(&mut self) {
        if !self.dismissed {
            self.dismissed = true;
            hide_overlay(self.app, self.overlay_gen);
        }
    }
}

impl Drop for OverlayHideGuard<'_> {
    fn drop(&mut self) {
        if !self.dismissed {
            hide_overlay(self.app, self.overlay_gen);
        }
    }
}

fn handle_start(app: &AppHandle, state: &AppState) {
    if state.is_recording.load(Ordering::Acquire) {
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

    state.is_recording.store(true, Ordering::Release);
    if settings.play_sounds {
        play_feedback_tone(true);
    }

    show_overlay(app, &state.overlay_gen);
}

fn handle_stop_and_paste(app: &AppHandle, state: &AppState) {
    if !state.is_recording.swap(false, Ordering::SeqCst) {
        return;
    }

    let mut overlay_guard = OverlayHideGuard::new(app, &state.overlay_gen);

    let settings = match state.settings.lock() {
        Ok(g) => g.clone(),
        Err(_) => return,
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
                return;
            }
        },
        Err(_) => return,
    };

    if samples.is_empty() {
        let msg = err_empty_audio(resolve_lang(&settings.language));
        state.set_last_error(Some(msg.clone()));
        let _ = app.emit("dictation-error", msg);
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
            Err(_) => return,
        };
        let Some(engine) = engine_guard.as_mut() else {
            let msg = err_asr_not_loaded(resolve_lang(&settings.language));
            state.set_last_error(Some(msg.clone()));
            let _ = app.emit("dictation-error", msg);
            return;
        };
        engine.transcribe(&samples, &rules, settings.allow_multiline)
    };

    overlay_guard.dismiss();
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
                if let Err(err) = state.injector.inject_text(&res.text, &settings.paste_options()) {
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

/// Show, unminimize, and focus the main Push2Text window on the UI main thread.
pub fn show_main_window(app: &AppHandle) {
    #[cfg(not(target_os = "linux"))]
    {
        let hide_from_taskbar = app
            .state::<AppState>()
            .settings
            .lock()
            .map(|g| g.hide_from_taskbar)
            .unwrap_or(true);
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_handle.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                #[cfg(target_os = "windows")]
                let _ = win.set_skip_taskbar(hide_from_taskbar);
                let _ = win.set_focus();
            }
        });
    }

    #[cfg(target_os = "linux")]
    {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_handle.get_webview_window("main") {
                if win.is_minimized().unwrap_or(false) {
                    // Cinnamon/Muffin often ignores bare `deiconify()` and `tao::set_focus()` skips
                    // while `Iconic` is still set; withdrawing first clears `WM_STATE: Iconic`.
                    let _ = win.hide();
                    let app_reopen = app_handle.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(50));
                        let app_show = app_reopen.clone();
                        let _ = app_reopen.run_on_main_thread(move || {
                            if let Some(w) = app_show.get_webview_window("main") {
                                let _ = w.unminimize();
                                let _ = w.show();
                            }
                        });
                        std::thread::sleep(Duration::from_millis(60));
                        let app_focus = app_reopen.clone();
                        let _ = app_reopen.run_on_main_thread(move || {
                            if let Some(w) = app_focus.get_webview_window("main") {
                                if w.is_visible().unwrap_or(false) {
                                    let _ = w.set_focus();
                                }
                            }
                        });
                    });
                } else {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                    let app_delayed = app_handle.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(60));
                        let app_main = app_delayed.clone();
                        let _ = app_delayed.run_on_main_thread(move || {
                            if let Some(w) = app_main.get_webview_window("main") {
                                if w.is_visible().unwrap_or(false) {
                                    let _ = w.set_focus();
                                }
                            }
                        });
                    });
                }
            }
        });
    }
}

/// Enforce non-activating, click-through, always-on-top properties on the overlay window.
pub fn configure_overlay_window(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(overlay) = app_handle.get_webview_window("overlay") {
            let _ = overlay.set_focusable(false);
            #[cfg(not(target_os = "linux"))]
            let _ = overlay.set_ignore_cursor_events(true);
            let _ = overlay.set_always_on_top(true);
        }
    });
}

fn show_overlay(app: &AppHandle, overlay_gen: &Arc<AtomicU64>) {
    let target_gen = overlay_gen.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let _ = app.emit(
        "overlay-state",
        OverlayStatePayload {
            status: "recording".to_string(),
            rms: 0.0,
        },
    );

    let app_handle = app.clone();
    let gen_arc = Arc::clone(overlay_gen);
    let _ = app.run_on_main_thread(move || {
        if gen_arc.load(Ordering::SeqCst) != target_gen {
            return;
        }
        if let Some(overlay) = app_handle.get_webview_window("overlay") {
            let _ = overlay.set_focusable(false);
            let _ = overlay.set_always_on_top(true);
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
            #[cfg(not(target_os = "linux"))]
            let _ = overlay.set_ignore_cursor_events(true);
        }
    });

    #[cfg(target_os = "linux")]
    {
        let app_delayed = app.clone();
        let gen_delayed = Arc::clone(overlay_gen);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            if gen_delayed.load(Ordering::SeqCst) != target_gen {
                return;
            }
            let app_main = app_delayed.clone();
            let _ = app_delayed.run_on_main_thread(move || {
                if gen_delayed.load(Ordering::SeqCst) != target_gen {
                    return;
                }
                if let Some(overlay) = app_main.get_webview_window("overlay") {
                    if overlay.is_visible().unwrap_or(false) {
                        // On Linux GTK/X11, `input_shape_combine_region` unwraps `window.window()`,
                        // which is only realized after the overlay has been shown.
                        let _ = overlay.set_ignore_cursor_events(true);
                    }
                }
            });
        });
    }
}

fn hide_overlay(app: &AppHandle, overlay_gen: &Arc<AtomicU64>) {
    let target_gen = overlay_gen.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let _ = app.emit(
        "overlay-state",
        OverlayStatePayload {
            status: "idle".to_string(),
            rms: 0.0,
        },
    );

    let app_handle = app.clone();
    let gen_arc = Arc::clone(overlay_gen);
    let _ = app.run_on_main_thread(move || {
        if gen_arc.load(Ordering::SeqCst) != target_gen {
            return;
        }
        if let Some(overlay) = app_handle.get_webview_window("overlay") {
            let _ = overlay.hide();
        }
    });
}
