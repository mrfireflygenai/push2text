//! Tauri application entry point, system tray, and IPC wiring for Push2Text Desktop.

mod app_state;
mod commands;
mod ipc;
mod storage;

use std::sync::atomic::Ordering;
use std::sync::mpsc;

use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WindowEvent};

use app_state::{start_dictation_orchestrator, AppState};
use platform::HotkeyEvent;

/// Handle lightweight CLI flags (`--toggle`, `--version`, `--help`) without starting GTK/WebView.
pub fn handle_cli_args() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--toggle" => {
                let sock = ipc::default_socket_path();
                match ipc::send_toggle_to(&sock) {
                    Ok(()) => return Some(0),
                    Err(err) => {
                        eprintln!("push2text-desktop --toggle: {err}");
                        return Some(1);
                    }
                }
            }
            "--version" | "-V" => {
                println!("Push2Text {}", env!("CARGO_PKG_VERSION"));
                return Some(0);
            }
            "--help" | "-h" => {
                println!("Push2Text Desktop v{}", env!("CARGO_PKG_VERSION"));
                println!("Usage: push2text-desktop [OPTIONS]");
                println!("  --toggle       Toggle dictation on the running instance via local Unix socket");
                println!("  --version, -V  Print version and exit");
                println!("  --help, -h     Print this help and exit");
                return Some(0);
            }
            _ => {}
        }
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (hotkey_tx, hotkey_rx) = mpsc::channel::<HotkeyEvent>();
    let state = AppState::initialize(hotkey_tx).expect("failed to initialize Push2Text state");

    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let show_item = MenuItemBuilder::with_id("show", "Открыть Push2Text").build(app)?;
            let pause_item =
                MenuItemBuilder::with_id("pause", "Пауза / Возобновить").build(app)?;
            let help_item =
                MenuItemBuilder::with_id("help", "Помощь и диагностика").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Выход").build(app)?;

            let menu = MenuBuilder::new(app)
                .items(&[&show_item, &pause_item, &help_item, &quit_item])
                .build()?;

            let icon = app.default_window_icon().cloned();
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Push2Text — офлайн-диктовка")
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "help" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                            let _ = app.emit("open-tab", "help");
                        }
                    }
                    "pause" => {
                        let st = app.state::<AppState>();
                        let prev = st.is_paused.load(Ordering::Relaxed);
                        st.is_paused.store(!prev, Ordering::Relaxed);
                    }
                    "quit" => {
                        let st = app.state::<AppState>();
                        if let Ok(mut guard) = st.ipc_guard.lock() {
                            *guard = None;
                        }
                        app.exit(0);
                    }
                    _ => {}
                });

            if let Some(ic) = icon {
                tray_builder = tray_builder.icon(ic);
            }
            tray_builder.build(app)?;

            start_dictation_orchestrator(app.handle().clone(), hotkey_rx);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings_cmd,
            commands::list_audio_devices,
            commands::get_history,
            commands::clear_history,
            commands::copy_text,
            commands::start_sandbox_recording,
            commands::stop_sandbox_recording,
            commands::run_diagnostics,
            commands::get_third_party_licenses,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Push2Text application");
}
