#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Some(code) = push2text_desktop_lib::handle_cli_args() {
        std::process::exit(code);
    }
    push2text_desktop_lib::run()
}
