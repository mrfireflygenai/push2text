//! Tauri IPC commands for settings, history, audio devices, sandbox, and offline diagnostics.

use std::path::Path;
use std::sync::atomic::Ordering;

use asr_core::{sha256_file, validate_onnx_model, ReplacementRule};
use platform::{
    detect_display_server, probe_wayland_paste_tools, AudioInput, Autostart, DisplayServer,
    OsAutostart,
};
use serde::Serialize;
use tauri::State;

use crate::app_state::{AppState, TranscriptionResultDto};
use crate::storage::{save_history, save_settings, AppSettings, HistoryEntry};

#[derive(Debug, Clone, Serialize)]
pub struct AudioDeviceDto {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticCheck {
    pub id: String,
    pub label: String,
    pub status: String, // "ok" | "warn" | "error"
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsReport {
    pub os: String,
    pub arch: String,
    pub display_server: String,
    pub network_isolated: bool,
    pub checks: Vec<DiagnosticCheck>,
    pub report_text: String,
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let mut settings = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?
        .clone();
    if let Ok(enabled) = OsAutostart::new().is_enabled() {
        settings.autostart = enabled;
    }
    Ok(settings)
}

#[tauri::command]
pub fn save_settings_cmd(
    app: tauri::AppHandle,
    new_settings: AppSettings,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let prev = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?
        .clone();

    let need_reload_engine = prev.model_dir != new_settings.model_dir
        || prev.vad_model_path != new_settings.vad_model_path
        || prev.ort_dylib_path != new_settings.ort_dylib_path
        || prev.intra_op_threads != new_settings.intra_op_threads;

    let need_reload_hotkey = prev.shortcut != new_settings.shortcut || prev.mode != new_settings.mode;

    if need_reload_hotkey || need_reload_engine || prev.device_id != new_settings.device_id {
        state.cancel_active_recording(&app);
    }

    if prev.autostart != new_settings.autostart {
        OsAutostart::new()
            .set_enabled(new_settings.autostart)
            .map_err(|e| e.to_string())?;
    }

    if need_reload_engine {
        state.reload_engine(&new_settings)?;
    }
    if need_reload_hotkey {
        state.apply_hotkey(&new_settings)?;
    }

    save_settings(&state.paths, &new_settings)?;
    let mut guard = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?;
    *guard = new_settings.clone();
    Ok(new_settings)
}

#[tauri::command]
pub fn list_audio_devices(state: State<'_, AppState>) -> Result<Vec<AudioDeviceDto>, String> {
    let audio = state
        .audio
        .lock()
        .map_err(|_| "audio mutex poisoned".to_string())?;
    let devices = audio.list_devices().map_err(|e| e.to_string())?;
    Ok(devices
        .into_iter()
        .map(|d| AudioDeviceDto {
            id: d.id,
            name: d.name,
            is_default: d.is_default,
        })
        .collect())
}

#[tauri::command]
pub fn get_history(state: State<'_, AppState>) -> Result<Vec<HistoryEntry>, String> {
    let hist = state
        .history
        .lock()
        .map_err(|_| "history mutex poisoned".to_string())?;
    Ok(hist.clone())
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    let mut hist = state
        .history
        .lock()
        .map_err(|_| "history mutex poisoned".to_string())?;
    hist.clear();
    save_history(&state.paths, &hist)
}

#[tauri::command]
pub fn copy_text(text: String, state: State<'_, AppState>) -> Result<(), String> {
    state
        .injector
        .copy_to_clipboard(&text)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_sandbox_recording(state: State<'_, AppState>) -> Result<(), String> {
    if state.is_recording.load(Ordering::Relaxed) {
        return Err("Запись уже идёт".to_string());
    }
    let device_id = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?
        .device_id
        .clone();

    let mut audio = state
        .audio
        .lock()
        .map_err(|_| "audio mutex poisoned".to_string())?;
    audio
        .start_capture(Some(device_id.as_str()))
        .map_err(|e| e.to_string())?;
    state.is_recording.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn stop_sandbox_recording(state: State<'_, AppState>) -> Result<TranscriptionResultDto, String> {
    if !state.is_recording.swap(false, Ordering::Relaxed) {
        return Err("Запись не активна".to_string());
    }

    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?
        .clone();

    let samples = {
        let mut audio = state
            .audio
            .lock()
            .map_err(|_| "audio mutex poisoned".to_string())?;
        audio.stop_capture().map_err(|e| e.to_string())?
    };

    if samples.is_empty() {
        return Ok(TranscriptionResultDto {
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

    let rules: Vec<ReplacementRule> = settings.replacements.iter().map(Into::into).collect();
    let mut engine_guard = state
        .engine
        .lock()
        .map_err(|_| "engine mutex poisoned".to_string())?;
    let engine = engine_guard
        .as_mut()
        .ok_or_else(|| "Модель ASR не загружена — проверьте путь в Настройках".to_string())?;

    let res = engine
        .transcribe(&samples, &rules, settings.allow_multiline)
        .map_err(|e| e.to_string())?;

    Ok(TranscriptionResultDto::from(res))
}

#[tauri::command]
pub fn run_diagnostics(state: State<'_, AppState>) -> Result<DiagnosticsReport, String> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings mutex poisoned".to_string())?
        .clone();

    let ds = match detect_display_server() {
        DisplayServer::X11 => "X11",
        DisplayServer::Wayland => "Wayland",
        DisplayServer::Windows => "Win32",
        DisplayServer::MacOS => "Quartz",
        DisplayServer::Unknown => "Unknown",
    };

    let mut checks = Vec::new();

    // 1. Microphone check
    let mic_check = match state.audio.lock() {
        Ok(audio) => match audio.list_devices() {
            Ok(devs) if !devs.is_empty() => DiagnosticCheck {
                id: "mic".to_string(),
                label: "Микрофон".to_string(),
                status: "ok".to_string(),
                detail: format!("Доступно устройств ввода: {}", devs.len()),
            },
            Ok(_) => DiagnosticCheck {
                id: "mic".to_string(),
                label: "Микрофон".to_string(),
                status: "error".to_string(),
                detail: "Устройства ввода не обнаружены".to_string(),
            },
            Err(e) => DiagnosticCheck {
                id: "mic".to_string(),
                label: "Микрофон".to_string(),
                status: "error".to_string(),
                detail: e.to_string(),
            },
        },
        Err(_) => DiagnosticCheck {
            id: "mic".to_string(),
            label: "Микрофон".to_string(),
            status: "error".to_string(),
            detail: "Аудиоподсистема занята".to_string(),
        },
    };
    checks.push(mic_check);

    // 2. GigaAM-v4 ONNX + external_data guard + SHA-256
    let asr_check = if settings.model_dir.trim().is_empty() {
        DiagnosticCheck {
            id: "asr".to_string(),
            label: "Модель GigaAM-v4 (ONNX)".to_string(),
            status: "error".to_string(),
            detail: "Папка модели не задана".to_string(),
        }
    } else {
        let model_dir = Path::new(settings.model_dir.trim());
        let model_onnx = model_dir.join("model.onnx");
        match validate_onnx_model(&model_onnx, model_dir) {
            Ok(locs) => {
                let sha_prefix = sha256_file(&model_onnx)
                    .map(|h| h.chars().take(12).collect::<String>())
                    .unwrap_or_else(|_| "unknown".to_string());
                let loaded = state.engine.lock().map(|g| g.is_some()).unwrap_or(false);
                DiagnosticCheck {
                    id: "asr".to_string(),
                    label: "Модель GigaAM-v4 (ONNX)".to_string(),
                    status: if loaded { "ok" } else { "warn" }.to_string(),
                    detail: format!(
                        "ONNX guard OK (ext={}), SHA-256 {}…, сессия {}",
                        locs.len(),
                        sha_prefix,
                        if loaded { "загружена" } else { "не активна" }
                    ),
                }
            }
            Err(e) => DiagnosticCheck {
                id: "asr".to_string(),
                label: "Модель GigaAM-v4 (ONNX)".to_string(),
                status: "error".to_string(),
                detail: e.to_string(),
            },
        }
    };
    checks.push(asr_check);

    // 3. Silero VAD ONNX
    let vad_check = if settings.vad_model_path.trim().is_empty() {
        DiagnosticCheck {
            id: "vad".to_string(),
            label: "Silero VAD (ONNX)".to_string(),
            status: "warn".to_string(),
            detail: "Не подключён (используется RMS-нарезка)".to_string(),
        }
    } else {
        let vad_path = Path::new(settings.vad_model_path.trim());
        let parent = vad_path.parent().unwrap_or_else(|| Path::new("."));
        match validate_onnx_model(vad_path, parent) {
            Ok(_) => {
                let sha_prefix = sha256_file(vad_path)
                    .map(|h| h.chars().take(12).collect::<String>())
                    .unwrap_or_else(|_| "unknown".to_string());
                DiagnosticCheck {
                    id: "vad".to_string(),
                    label: "Silero VAD (ONNX)".to_string(),
                    status: "ok".to_string(),
                    detail: format!("Готов, SHA-256 {sha_prefix}…"),
                }
            }
            Err(e) => DiagnosticCheck {
                id: "vad".to_string(),
                label: "Silero VAD (ONNX)".to_string(),
                status: "error".to_string(),
                detail: e.to_string(),
            },
        }
    };
    checks.push(vad_check);

    // 4. Hotkey backend
    let ipc_active = state.ipc_guard.lock().map(|g| g.is_some()).unwrap_or(false);
    let hotkey_check = match state.hotkey.lock() {
        Ok(hk) => match hk.active_shortcut() {
            Some(sc) => DiagnosticCheck {
                id: "hotkey".to_string(),
                label: "Глобальный хоткей".to_string(),
                status: "ok".to_string(),
                detail: if ds == "Wayland" && ipc_active {
                    format!(
                        "XWayland ({sc}, {}) + локальный IPC (push2text-desktop --toggle)",
                        settings.mode
                    )
                } else {
                    format!("Активен ({sc}, режим {})", settings.mode)
                },
            },
            None => {
                if ds == "Wayland" {
                    DiagnosticCheck {
                        id: "hotkey".to_string(),
                        label: "Глобальный хоткей".to_string(),
                        status: if ipc_active { "ok" } else { "warn" }.to_string(),
                        detail: if ipc_active {
                            "Локальный IPC активен: назначьте хоткей ОС на push2text-desktop --toggle"
                                .to_string()
                        } else {
                            "Локальный Unix-сокет IPC недоступен".to_string()
                        },
                    }
                } else {
                    DiagnosticCheck {
                        id: "hotkey".to_string(),
                        label: "Глобальный хоткей".to_string(),
                        status: "warn".to_string(),
                        detail: "Хоткей не зарегистрирован".to_string(),
                    }
                }
            }
        },
        Err(_) => DiagnosticCheck {
            id: "hotkey".to_string(),
            label: "Глобальный хоткей".to_string(),
            status: "error".to_string(),
            detail: "Бэкенд хоткеев занят".to_string(),
        },
    };
    checks.push(hotkey_check);

    if ds == "Wayland" {
        let wl = probe_wayland_paste_tools();
        let has_clip = wl.has_wl_copy && wl.has_wl_paste;
        let driver = wl.paste_driver.unwrap_or("нет ydotool/wtype");
        let status = if has_clip && wl.paste_driver.is_some() {
            "ok"
        } else {
            "warn"
        };
        checks.push(DiagnosticCheck {
            id: "wayland_paste".to_string(),
            label: "Автовставка Wayland".to_string(),
            status: status.to_string(),
            detail: format!(
                "wl-copy/wl-paste: {}, ввод: {driver}",
                if has_clip { "OK" } else { "не найдены (wl-clipboard)" }
            ),
        });
    }

    #[cfg(target_os = "macos")]
    {
        let trusted = platform::is_accessibility_trusted();
        checks.push(DiagnosticCheck {
            id: "accessibility".to_string(),
            label: "Универсальный доступ (macOS)".to_string(),
            status: if trusted { "ok" } else { "warn" }.to_string(),
            detail: if trusted {
                "Разрешение Accessibility выдано".to_string()
            } else {
                "Включите Push2Text в Системных настройках -> Конфиденциальность -> Универсальный доступ".to_string()
            },
        });
    }

    // 5. Network isolation
    checks.push(DiagnosticCheck {
        id: "privacy".to_string(),
        label: "Сетевая изоляция".to_string(),
        status: "ok".to_string(),
        detail: "0 сетевых крейтов, WebView CSP connect-src 'none'".to_string(),
    });

    let last_err = state
        .last_error
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| "none".to_string());

    // Build sanitized report strictly WITHOUT dictation text or personal filesystem paths.
    let mut lines = vec![
        format!("Push2Text v{}", env!("CARGO_PKG_VERSION")),
        format!("OS: {} ({})", std::env::consts::OS, std::env::consts::ARCH),
        format!("Display: {ds}"),
        format!("Hotkey mode: {}", settings.mode),
        format!("CPU threads: {}", settings.intra_op_threads),
        "Network isolation: connect-src 'none', 0 network crates".to_string(),
        format!("Last error: {last_err}"),
        "Checks:".to_string(),
    ];
    for c in &checks {
        lines.push(format!("  - [{}] {}: {}", c.status, c.label, c.detail));
    }

    Ok(DiagnosticsReport {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        display_server: ds.to_string(),
        network_isolated: true,
        checks,
        report_text: lines.join("\n"),
    })
}

#[tauri::command]
pub fn get_third_party_licenses() -> String {
    include_str!("../../../../THIRD_PARTY_LICENSES.txt").to_string()
}
