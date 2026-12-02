//! Tauri application entry point, system tray, and IPC wiring for Push2Text Desktop.

mod app_state;
mod commands;
mod storage;

use std::sync::atomic::Ordering;
use std::sync::mpsc;

use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WindowEvent};

use app_state::{start_dictation_orchestrator, AppState};
use platform::HotkeyEvent;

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
