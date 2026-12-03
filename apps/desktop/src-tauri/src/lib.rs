//! Tauri application entry point, system tray, and IPC wiring for Push2Text Desktop.

mod app_state;
mod commands;
mod i18n;
mod ipc;
mod links;
mod storage;

use std::sync::atomic::Ordering;
use std::sync::{mpsc, Mutex};

use tauri::menu::{MenuBuilder, MenuItem, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use app_state::{
    configure_overlay_window, show_main_window, start_dictation_orchestrator, AppState,
    OrchestratorEvent,
};
use i18n::{resolve_lang, tray_pause_label, tray_strings, UiLang};
use platform::{Autostart as _, HotkeyBackend as _, OsAutostart};

pub struct TrayHandlesInner {
    pub show_item: MenuItem<tauri::Wry>,
    pub pause_item: MenuItem<tauri::Wry>,
    pub help_item: MenuItem<tauri::Wry>,
    pub about_item: MenuItem<tauri::Wry>,
    pub quit_item: MenuItem<tauri::Wry>,
}

pub struct TrayHandles(pub Mutex<Option<TrayHandlesInner>>);

/// Update tray menu labels and tooltip on the main UI thread when UI language changes.
pub fn apply_tray_language(app: &AppHandle, lang: UiLang) {
    let paused = app.state::<AppState>().is_paused.load(Ordering::Relaxed);
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let s = tray_strings(lang);
        if let Ok(guard) = app_handle.state::<TrayHandles>().0.lock() {
            if let Some(handles) = guard.as_ref() {
                let _ = handles.show_item.set_text(s.show);
                let _ = handles.pause_item.set_text(tray_pause_label(lang, paused));
                let _ = handles.help_item.set_text(s.help);
                let _ = handles.about_item.set_text(s.about);
                let _ = handles.quit_item.set_text(s.quit);
            }
        }
        if let Some(tray) = app_handle.tray_by_id("main-tray") {
            let _ = tray.set_tooltip(Some(s.tooltip));
        }
    });
}

/// Toggle taskbar visibility for the main window on Windows (Linux keeps native `_` minimize button).
pub fn apply_taskbar_visibility(app: &AppHandle, hide_from_taskbar: bool) {
    #[cfg(target_os = "windows")]
    {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_handle.get_webview_window("main") {
                let _ = win.set_skip_taskbar(hide_from_taskbar);
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, hide_from_taskbar);
    }
}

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
                println!("  --toggle       Toggle dictation on the running instance via local IPC");
                println!("  --minimized    Start silently in the system tray without showing the main window");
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
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let single_instance = match ipc::acquire_single_instance() {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            eprintln!("[push2text] Another instance is already running; focused existing window.");
            return;
        }
        Err(err) => {
            eprintln!("[push2text] Single-instance check warning: {err}");
            None
        }
    };

    let (event_tx, event_rx) = mpsc::channel::<OrchestratorEvent>();
    let state = AppState::initialize(event_tx, single_instance)
        .expect("failed to initialize Push2Text state");

    tauri::Builder::default()
        .manage(state)
        .manage(TrayHandles(Mutex::new(None)))
        .setup(move |app| {
            configure_overlay_window(app.handle());
            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = overlay.hide();
            }

            let initial_settings = app
                .state::<AppState>()
                .settings
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();

            // Refresh existing autostart entry so legacy installs automatically pick up `--minimized`.
            if initial_settings.autostart {
                let _ = OsAutostart::new().set_enabled(true);
            }

            let lang = resolve_lang(&initial_settings.language);
            let ts = tray_strings(lang);

            let show_item = MenuItemBuilder::with_id("show", ts.show).build(app)?;
            let pause_item = MenuItemBuilder::with_id("pause", ts.pause).build(app)?;
            let help_item = MenuItemBuilder::with_id("help", ts.help).build(app)?;
            let about_item = MenuItemBuilder::with_id("about", ts.about).build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", ts.quit).build(app)?;

            let menu = MenuBuilder::new(app)
                .items(&[&show_item, &pause_item, &help_item, &about_item, &quit_item])
                .build()?;

            if let Ok(mut guard) = app.state::<TrayHandles>().0.lock() {
                *guard = Some(TrayHandlesInner {
                    show_item,
                    pause_item,
                    help_item,
                    about_item,
                    quit_item,
                });
            }

            let icon = app.default_window_icon().cloned();
            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip(ts.tooltip);

            #[cfg(target_os = "windows")]
            {
                tray_builder = tray_builder.show_menu_on_left_click(false);
            }

            tray_builder = tray_builder
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } | TrayIconEvent::DoubleClick {
                            button: MouseButton::Left,
                            ..
                        }
                    ) {
                        show_main_window(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => {
                        show_main_window(app);
                    }
                    "help" => {
                        show_main_window(app);
                        let _ = app.emit("open-tab", "help");
                    }
                    "about" => {
                        show_main_window(app);
                        let _ = app.emit("open-tab", "about");
                    }
                    "pause" => {
                        let st = app.state::<AppState>();
                        let prev = st.is_paused.load(Ordering::Relaxed);
                        let next_paused = !prev;
                        st.is_paused.store(next_paused, Ordering::Relaxed);
                        if next_paused {
                            st.cancel_active_recording(app);
                        }
                        let lang = st
                            .settings
                            .lock()
                            .map(|g| resolve_lang(&g.language))
                            .unwrap_or(UiLang::En);
                        let app_handle = app.clone();
                        let _ = app.run_on_main_thread(move || {
                            if let Ok(guard) = app_handle.state::<TrayHandles>().0.lock() {
                                if let Some(handles) = guard.as_ref() {
                                    let _ = handles
                                        .pause_item
                                        .set_text(tray_pause_label(lang, next_paused));
                                }
                            }
                        });
                    }
                    "quit" => {
                        let st = app.state::<AppState>();
                        st.cancel_active_recording(app);
                        if let Ok(mut hk) = st.hotkey.lock() {
                            let _ = hk.unregister();
                        }
                        if let Ok(mut guard) = st.ipc_guard.lock() {
                            *guard = None;
                        }
                        if let Ok(mut guard) = st.single_instance.lock() {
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

            if start_minimized {
                apply_taskbar_visibility(app.handle(), initial_settings.hide_from_taskbar);
            } else {
                show_main_window(app.handle());
            }

            start_dictation_orchestrator(app.handle().clone(), event_rx);
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(window.label(), "main" | "overlay") {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }
            }
            if window.label() == "main" {
                match event {
                    WindowEvent::Resized(_) => {
                        if window.is_minimized().unwrap_or(false) {
                            let hide_from_taskbar = window
                                .app_handle()
                                .state::<AppState>()
                                .settings
                                .lock()
                                .map(|g| g.hide_from_taskbar)
                                .unwrap_or(true);
                            if hide_from_taskbar {
                                let _ = window.hide();
                            }
                        }
                    }
                    #[cfg(target_os = "linux")]
                    WindowEvent::Focused(false) => {
                        let app_handle = window.app_handle().clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                            let app_main = app_handle.clone();
                            let _ = app_handle.run_on_main_thread(move || {
                                let hide_from_taskbar = app_main
                                    .state::<AppState>()
                                    .settings
                                    .lock()
                                    .map(|g| g.hide_from_taskbar)
                                    .unwrap_or(true);
                                if hide_from_taskbar {
                                    if let Some(win) = app_main.get_webview_window("main") {
                                        if win.is_minimized().unwrap_or(false) {
                                            let _ = win.hide();
                                        }
                                    }
                                }
                            });
                        });
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings_cmd,
            commands::get_resolved_language,
            commands::get_project_links,
            commands::open_project_link,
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
