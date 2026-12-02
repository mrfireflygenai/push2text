//! Clipboard-based active-window text injection with Linux terminal detection and restoration.

use std::env;
use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use arboard::Clipboard;

use crate::hotkey::{detect_display_server, DisplayServer};
use crate::{PasteOptions, PlatformError, TextInjector};

/// Availability summary of external Wayland clipboard and paste helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaylandPasteTools {
    pub has_wl_copy: bool,
    pub has_wl_paste: bool,
    pub paste_driver: Option<&'static str>,
}

/// Check whether an executable `cmd` exists in `PATH` without spawning a shell helper.
pub fn command_exists(cmd: &str) -> bool {
    if cmd.is_empty() {
        return false;
    }
    let path_var = match env::var_os("PATH") {
        Some(v) => v,
        None => return false,
    };
    env::split_paths(&path_var).any(|dir| is_executable_file(&dir.join(cmd)))
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = path.metadata() {
            return (meta.permissions().mode() & 0o111) != 0;
        }
        false
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Probe availability of Wayland clipboard (`wl-copy`, `wl-paste`) and paste (`ydotool`, `wtype`) tools.
pub fn probe_wayland_paste_tools() -> WaylandPasteTools {
    let paste_driver = if command_exists("ydotool") {
        Some("ydotool")
    } else if command_exists("wtype") {
        Some("wtype")
    } else {
        None
    };

    WaylandPasteTools {
        has_wl_copy: command_exists("wl-copy"),
        has_wl_paste: command_exists("wl-paste"),
        paste_driver,
    }
}

/// Build `ydotool key` arguments for `Ctrl+V` or `Ctrl+Shift+V` (Linux input-event-codes).
pub fn wayland_ydotool_args(use_shift: bool) -> Vec<&'static str> {
    if use_shift {
        vec!["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
    } else {
        vec!["key", "29:1", "47:1", "47:0", "29:0"]
    }
}

/// Build `wtype` arguments for `Ctrl+V` or `Ctrl+Shift+V`.
pub fn wayland_wtype_args(use_shift: bool) -> Vec<&'static str> {
    if use_shift {
        vec!["-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl"]
    } else {
        vec!["-M", "ctrl", "v", "-m", "ctrl"]
    }
}

const TERMINAL_CLASSES: &[&str] = &[
    "gnome-terminal",
    "kitty",
    "alacritty",
    "wezterm",
    "konsole",
    "xfce4-terminal",
    "tilix",
    "terminator",
    "urxvt",
    "xterm",
    "foot",
    "ghostty",
    "st",
    "tabby",
    "warp",
    "mate-terminal",
    "lxterminal",
    "sakura",
    "guake",
    "yakuake",
];

/// Return true if an X11 `WM_CLASS` string identifies a terminal emulator requiring `Ctrl+Shift+V`.
pub fn is_terminal_wm_class(wm_class: &str) -> bool {
    let lower = wm_class.to_ascii_lowercase();
    lower
        .split('\0')
        .filter(|part| !part.is_empty())
        .any(|part| {
            TERMINAL_CLASSES
                .iter()
                .any(|term| part == *term || part.contains(term))
        })
}

/// Prepare text for clipboard injection, optionally appending a single trailing space
/// except in terminal windows or copy-only mode.
pub fn prepare_paste_text(
    text: &str,
    append_trailing_space: bool,
    is_terminal: bool,
    copy_only: bool,
) -> String {
    if append_trailing_space
        && !is_terminal
        && !copy_only
        && !text.is_empty()
        && !text.ends_with(char::is_whitespace)
    {
        let mut out = String::with_capacity(text.len() + 1);
        out.push_str(text);
        out.push(' ');
        out
    } else {
        text.to_string()
    }
}

/// Active-window text injector keeping a persistent `arboard::Clipboard` handle.
pub struct SystemTextInjector {
    clipboard: Mutex<Option<Clipboard>>,
}

impl Default for SystemTextInjector {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemTextInjector {
    pub fn new() -> Self {
        Self {
            clipboard: Mutex::new(None),
        }
    }

    /// Copy text directly to the system clipboard without simulating paste.
    pub fn copy_to_clipboard(&self, text: &str) -> Result<(), PlatformError> {
        #[cfg(target_os = "linux")]
        if detect_display_server() == DisplayServer::Wayland {
            return wayland_set_clipboard(text);
        }

        let mut guard = self
            .clipboard
            .lock()
            .map_err(|_| PlatformError::new("clipboard mutex poisoned"))?;
        if guard.is_none() {
            *guard = Some(
                Clipboard::new()
                    .map_err(|e| PlatformError::new(format!("clipboard init failed: {e}")))?,
            );
        }
        let cb = guard
            .as_mut()
            .ok_or_else(|| PlatformError::new("clipboard unavailable"))?;
        cb.set_text(text.to_string())
            .map_err(|e| PlatformError::new(format!("clipboard set_text failed: {e}")))
    }
}

impl TextInjector for SystemTextInjector {
    fn inject_text(&self, text: &str, options: &PasteOptions) -> Result<(), PlatformError> {
        #[cfg(target_os = "linux")]
        if detect_display_server() == DisplayServer::Wayland {
            return inject_text_wayland(text, options);
        }

        let mut guard = self
            .clipboard
            .lock()
            .map_err(|_| PlatformError::new("clipboard mutex poisoned"))?;
        if guard.is_none() {
            *guard = Some(
                Clipboard::new()
                    .map_err(|e| PlatformError::new(format!("clipboard init failed: {e}")))?,
            );
        }
        let cb = guard
            .as_mut()
            .ok_or_else(|| PlatformError::new("clipboard unavailable"))?;

        let is_terminal = !options.copy_only && detect_active_terminal();
        let payload = prepare_paste_text(
            text,
            options.append_trailing_space,
            is_terminal,
            options.copy_only,
        );

        let prev_text = if options.restore_clipboard && !options.copy_only {
            cb.get_text().ok()
        } else {
            None
        };

        cb.set_text(payload.clone())
            .map_err(|e| PlatformError::new(format!("clipboard set_text failed: {e}")))?;

        if options.copy_only {
            return Ok(());
        }

        // Give the clipboard owner loop a moment before triggering Ctrl+V.
        thread::sleep(Duration::from_millis(50));
        simulate_paste_shortcut(is_terminal)?;

        if let Some(previous) = prev_text {
            let restore_wait = options.restore_delay_ms.max(250);
            thread::sleep(Duration::from_millis(restore_wait));
            // Only restore if the user did not copy something else in the meantime.
            if let Ok(current) = cb.get_text() {
                if current == payload {
                    let _ = cb.set_text(previous);
                }
            }
        }

        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn inject_text_wayland(text: &str, options: &PasteOptions) -> Result<(), PlatformError> {
    let is_terminal = !options.copy_only && detect_active_terminal();
    let payload = prepare_paste_text(
        text,
        options.append_trailing_space,
        is_terminal,
        options.copy_only,
    );

    let prev_text = if options.restore_clipboard && !options.copy_only {
        wayland_get_clipboard()
    } else {
        None
    };

    wayland_set_clipboard(&payload)?;

    if options.copy_only {
        return Ok(());
    }

    thread::sleep(Duration::from_millis(50));
    simulate_wayland_paste(is_terminal)?;

    if let Some(previous) = prev_text {
        let restore_wait = options.restore_delay_ms.max(250);
        thread::sleep(Duration::from_millis(restore_wait));
        if wayland_get_clipboard().as_deref() == Some(payload.as_str()) {
            let _ = wayland_set_clipboard(&previous);
        }
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn wayland_get_clipboard() -> Option<String> {
    use std::process::{Command, Stdio};

    let output = Command::new("wl-paste")
        .arg("--no-newline")
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

#[cfg(target_os = "linux")]
fn wayland_set_clipboard(text: &str) -> Result<(), PlatformError> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    // stdout and stderr MUST be null because wl-copy forks a background selection holder
    // that inherits pipes and would otherwise stall wait().
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| PlatformError::new(format!("wl-copy unavailable (install wl-clipboard): {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| PlatformError::new(format!("wl-copy stdin write failed: {e}")))?;
    }

    let status = child
        .wait()
        .map_err(|e| PlatformError::new(format!("wl-copy wait failed: {e}")))?;
    if !status.success() {
        return Err(PlatformError::new(format!("wl-copy exited with {status}")));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn simulate_wayland_paste(use_shift: bool) -> Result<(), PlatformError> {
    use std::process::{Command, Stdio};

    if command_exists("ydotool") {
        let args = wayland_ydotool_args(use_shift);
        if let Ok(status) = Command::new("ydotool")
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if status.success() {
                return Ok(());
            }
        }
    }

    if command_exists("wtype") {
        let args = wayland_wtype_args(use_shift);
        if let Ok(status) = Command::new("wtype")
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if status.success() {
                return Ok(());
            }
        }
    }

    Err(PlatformError::new(
        "Wayland paste failed: install and enable ydotool (ydotoold) or wtype",
    ))
}

#[cfg(target_os = "linux")]
fn detect_active_terminal() -> bool {
    use x11rb::connection::Connection as _;

    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return false;
    };
    let root = conn.setup().roots[screen_num].root;
    active_window_is_terminal(&conn, root)
}

#[cfg(not(target_os = "linux"))]
fn detect_active_terminal() -> bool {
    false
}

#[cfg(target_os = "linux")]
fn simulate_paste_shortcut(use_shift: bool) -> Result<(), PlatformError> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::wrapper::ConnectionExt as _;

    let (conn, screen_num) = x11rb::connect(None)
        .map_err(|e| PlatformError::new(format!("X11 connect failed for paste: {e}")))?;

    let root = conn.setup().roots[screen_num].root;

    let ctrl_kc = find_keycode_for_keysym(&conn, 0xffe3)?; // Control_L
    let shift_kc = if use_shift {
        Some(find_keycode_for_keysym(&conn, 0xffe1)?) // Shift_L
    } else {
        None
    };
    let v_kc = find_keycode_for_keysym(&conn, b'v' as u32)?;

    const KEY_PRESS: u8 = 2;
    const KEY_RELEASE: u8 = 3;

    conn.xtest_fake_input(KEY_PRESS, ctrl_kc, 0, root, 0, 0, 0)
        .map_err(|e| PlatformError::new(format!("xtest press ctrl failed: {e}")))?;
    if let Some(skc) = shift_kc {
        conn.xtest_fake_input(KEY_PRESS, skc, 0, root, 0, 0, 0)
            .map_err(|e| PlatformError::new(format!("xtest press shift failed: {e}")))?;
    }
    conn.xtest_fake_input(KEY_PRESS, v_kc, 0, root, 0, 0, 0)
        .map_err(|e| PlatformError::new(format!("xtest press v failed: {e}")))?;
    conn.xtest_fake_input(KEY_RELEASE, v_kc, 0, root, 0, 0, 0)
        .map_err(|e| PlatformError::new(format!("xtest release v failed: {e}")))?;
    if let Some(skc) = shift_kc {
        conn.xtest_fake_input(KEY_RELEASE, skc, 0, root, 0, 0, 0)
            .map_err(|e| PlatformError::new(format!("xtest release shift failed: {e}")))?;
    }
    conn.xtest_fake_input(KEY_RELEASE, ctrl_kc, 0, root, 0, 0, 0)
        .map_err(|e| PlatformError::new(format!("xtest release ctrl failed: {e}")))?;

    let _ = conn.flush();
    let _ = conn.sync();
    Ok(())
}

#[cfg(target_os = "linux")]
fn active_window_is_terminal<C: x11rb::connection::Connection>(conn: &C, root: u32) -> bool {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

    let Ok(atom_cookie) = conn.intern_atom(false, b"_NET_ACTIVE_WINDOW") else {
        return false;
    };
    let Ok(atom_reply) = atom_cookie.reply() else {
        return false;
    };
    let Ok(prop_cookie) = conn.get_property(false, root, atom_reply.atom, AtomEnum::WINDOW, 0, 1)
    else {
        return false;
    };
    let Ok(prop) = prop_cookie.reply() else {
        return false;
    };
    let Some(win) = prop.value32().and_then(|mut it| it.next()) else {
        return false;
    };
    if win == 0 {
        return false;
    }

    let Ok(wm_class_cookie) = conn.get_property(
        false,
        win,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        0,
        256,
    ) else {
        return false;
    };
    let Ok(wm_class_reply) = wm_class_cookie.reply() else {
        return false;
    };
    let text = String::from_utf8_lossy(&wm_class_reply.value);
    is_terminal_wm_class(&text)
}

#[cfg(target_os = "linux")]
fn find_keycode_for_keysym<C: x11rb::connection::Connection>(
    conn: &C,
    keysym: u32,
) -> Result<u8, PlatformError> {
    use x11rb::protocol::xproto::ConnectionExt as _;

    let setup = conn.setup();
    let min_kc = setup.min_keycode;
    let count = setup.max_keycode.saturating_sub(min_kc).saturating_add(1);
    let mapping = conn
        .get_keyboard_mapping(min_kc, count)
        .map_err(|e| PlatformError::new(format!("get_keyboard_mapping failed: {e}")))?
        .reply()
        .map_err(|e| PlatformError::new(format!("keyboard mapping reply failed: {e}")))?;

    let per_kc = mapping.keysyms_per_keycode as usize;
    if per_kc == 0 {
        return Err(PlatformError::new("empty X11 keyboard mapping"));
    }

    for (idx, chunk) in mapping.keysyms.chunks_exact(per_kc).enumerate() {
        if chunk.contains(&keysym) {
            return Ok(min_kc + (idx as u8));
        }
    }
    Err(PlatformError::new(format!(
        "X11 keycode not found for keysym 0x{keysym:x}"
    )))
}

#[cfg(not(target_os = "linux"))]
fn simulate_paste_shortcut(_use_shift: bool) -> Result<(), PlatformError> {
    Err(PlatformError::new(
        "paste shortcut simulation is not yet implemented on this OS (planned for Phase 4)",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_linux_terminals() {
        assert!(is_terminal_wm_class("gnome-terminal-server\0Gnome-terminal"));
        assert!(is_terminal_wm_class("kitty\0kitty"));
        assert!(is_terminal_wm_class("Alacritty\0Alacritty"));
        assert!(!is_terminal_wm_class("Navigator\0firefox"));
        assert!(!is_terminal_wm_class("code\0Code"));
    }

    #[test]
    fn prepare_paste_text_appends_space_only_when_appropriate() {
        assert_eq!(prepare_paste_text("Привет.", true, false, false), "Привет. ");
        assert_eq!(prepare_paste_text("Привет. ", true, false, false), "Привет. ");
        assert_eq!(prepare_paste_text("ls -la", true, true, false), "ls -la");
        assert_eq!(prepare_paste_text("Привет.", true, false, true), "Привет.");
        assert_eq!(prepare_paste_text("Привет.", false, false, false), "Привет.");
        assert_eq!(prepare_paste_text("", true, false, false), "");
    }

    #[test]
    fn builds_wayland_paste_arguments() {
        assert_eq!(
            wayland_ydotool_args(false),
            vec!["key", "29:1", "47:1", "47:0", "29:0"]
        );
        assert_eq!(
            wayland_ydotool_args(true),
            vec!["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
        );
        assert_eq!(wayland_wtype_args(false), vec!["-M", "ctrl", "v", "-m", "ctrl"]);
        assert_eq!(
            wayland_wtype_args(true),
            vec!["-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl"]
        );
    }

    #[test]
    fn probes_command_existence_safely() {
        assert!(!command_exists(""));
        assert!(!command_exists("push2text_nonexistent_binary_xyz_123"));
        #[cfg(unix)]
        assert!(command_exists("sh"));
    }
}
