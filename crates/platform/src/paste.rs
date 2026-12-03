//! Clipboard-based active-window text injection with Linux terminal detection and restoration.

use std::env;
use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use arboard::Clipboard;

#[cfg(target_os = "linux")]
use crate::hotkey::{detect_display_server, DisplayServer};
use crate::{PasteOptions, PlatformError, TextInjector};

/// Return `true` if macOS Accessibility trust is granted for sending paste keystrokes.
/// Always returns `true` on Linux and Windows.
pub fn is_accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "ApplicationServices", kind = "framework")]
        extern "C" {
            fn AXIsProcessTrusted() -> bool;
        }
        // SAFETY: Queries OS process Accessibility trust boolean with no arguments.
        unsafe { AXIsProcessTrusted() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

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

const MAX_SAVED_IMAGE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
enum SavedClipboard {
    Text(String),
    Image(arboard::ImageData<'static>),
}

fn capture_clipboard(cb: &mut Clipboard) -> Option<SavedClipboard> {
    if let Ok(text) = cb.get_text() {
        return Some(SavedClipboard::Text(text));
    }
    if let Ok(img) = cb.get_image() {
        if img.bytes.len() <= MAX_SAVED_IMAGE_BYTES {
            let owned = arboard::ImageData {
                width: img.width,
                height: img.height,
                bytes: img.into_owned_bytes(),
            };
            return Some(SavedClipboard::Image(owned));
        }
    }
    None
}

fn set_clipboard_text_with_retry(
    cb: &mut Clipboard,
    text: &str,
    exclude_from_history: bool,
) -> Result<(), PlatformError> {
    let mut last_err = None;
    for attempt in 0..4 {
        #[cfg(target_os = "windows")]
        let res = {
            use arboard::SetExtWindows as _;
            if exclude_from_history {
                cb.set().exclude_from_history().text(text.to_string())
            } else {
                cb.set_text(text.to_string())
            }
        };
        #[cfg(not(target_os = "windows"))]
        let res = {
            let _ = exclude_from_history;
            cb.set_text(text.to_string())
        };

        match res {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = Some(err);
                if attempt < 3 {
                    thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }
    Err(PlatformError::new(format!(
        "clipboard set_text failed: {}",
        last_err.map(|e| e.to_string()).unwrap_or_default()
    )))
}

fn restore_clipboard_with_retry(cb: &mut Clipboard, saved: SavedClipboard) {
    match saved {
        SavedClipboard::Text(prev) => {
            let _ = set_clipboard_text_with_retry(cb, &prev, true);
        }
        SavedClipboard::Image(img) => {
            for attempt in 0..4 {
                #[cfg(target_os = "windows")]
                let res = {
                    use arboard::SetExtWindows as _;
                    cb.set().exclude_from_history().image(img.clone())
                };
                #[cfg(not(target_os = "windows"))]
                let res = cb.set_image(img.clone());

                if res.is_ok() {
                    break;
                }
                if attempt < 3 {
                    thread::sleep(Duration::from_millis(15));
                }
            }
        }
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
        set_clipboard_text_with_retry(cb, text, false)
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

        let prev_clipboard = if options.restore_clipboard && !options.copy_only {
            capture_clipboard(cb)
        } else {
            None
        };

        set_clipboard_text_with_retry(cb, &payload, !options.copy_only)?;

        if options.copy_only {
            return Ok(());
        }

        // Give the clipboard owner loop a moment before triggering Ctrl+V.
        thread::sleep(Duration::from_millis(50));
        simulate_paste_shortcut(is_terminal)?;

        if let Some(previous) = prev_clipboard {
            let restore_wait = options.restore_delay_ms.max(250);
            thread::sleep(Duration::from_millis(restore_wait));
            // Only restore if the user did not copy something else in the meantime.
            if let Ok(current) = cb.get_text() {
                if current == payload {
                    restore_clipboard_with_retry(cb, previous);
                }
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaylandClipboardKind {
    Text,
    ImagePng,
    None,
}

pub(crate) fn select_wayland_clipboard_kind(list_types: &str) -> WaylandClipboardKind {
    let mut has_png = false;
    for raw_line in list_types.lines() {
        let mime = raw_line.trim();
        if matches!(
            mime,
            "text/plain;charset=utf-8" | "text/plain" | "UTF8_STRING"
        ) {
            return WaylandClipboardKind::Text;
        }
        if mime == "image/png" {
            has_png = true;
        }
    }
    if has_png {
        WaylandClipboardKind::ImagePng
    } else {
        WaylandClipboardKind::None
    }
}

#[cfg(target_os = "linux")]
enum WaylandSavedClipboard {
    Text(String),
    ImagePng(Vec<u8>),
}

#[cfg(target_os = "linux")]
fn wayland_capture_clipboard() -> Option<WaylandSavedClipboard> {
    use std::process::{Command, Stdio};

    let Ok(types_out) = Command::new("wl-paste")
        .arg("--list-types")
        .stderr(Stdio::null())
        .output()
    else {
        return wayland_get_clipboard().map(WaylandSavedClipboard::Text);
    };

    if !types_out.status.success() {
        return wayland_get_clipboard().map(WaylandSavedClipboard::Text);
    }

    let list = String::from_utf8_lossy(&types_out.stdout);
    match select_wayland_clipboard_kind(&list) {
        WaylandClipboardKind::Text => wayland_get_clipboard().map(WaylandSavedClipboard::Text),
        WaylandClipboardKind::ImagePng => {
            let out = Command::new("wl-paste")
                .args(["--type", "image/png"])
                .stderr(Stdio::null())
                .output()
                .ok()?;
            if out.status.success() && !out.stdout.is_empty() && out.stdout.len() <= MAX_SAVED_IMAGE_BYTES {
                Some(WaylandSavedClipboard::ImagePng(out.stdout))
            } else {
                None
            }
        }
        WaylandClipboardKind::None => None,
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

    let prev_clipboard = if options.restore_clipboard && !options.copy_only {
        wayland_capture_clipboard()
    } else {
        None
    };

    wayland_set_clipboard(&payload)?;

    if options.copy_only {
        return Ok(());
    }

    thread::sleep(Duration::from_millis(50));
    simulate_wayland_paste(is_terminal)?;

    if let Some(previous) = prev_clipboard {
        let restore_wait = options.restore_delay_ms.max(250);
        thread::sleep(Duration::from_millis(restore_wait));
        if wayland_get_clipboard().as_deref() == Some(payload.as_str()) {
            match previous {
                WaylandSavedClipboard::Text(prev_text) => {
                    let _ = wayland_set_clipboard(&prev_text);
                }
                WaylandSavedClipboard::ImagePng(png_bytes) => {
                    let _ = wayland_set_clipboard_png(&png_bytes);
                }
            }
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
    wayland_set_clipboard_bytes(text.as_bytes(), None)
}

#[cfg(target_os = "linux")]
fn wayland_set_clipboard_png(png_bytes: &[u8]) -> Result<(), PlatformError> {
    wayland_set_clipboard_bytes(png_bytes, Some("image/png"))
}

#[cfg(target_os = "linux")]
fn wayland_set_clipboard_bytes(bytes: &[u8], mime_type: Option<&str>) -> Result<(), PlatformError> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    // stdout and stderr MUST be null because wl-copy forks a background selection holder
    // that inherits pipes and would otherwise stall wait().
    let mut cmd = Command::new("wl-copy");
    if let Some(mime) = mime_type {
        cmd.args(["--type", mime]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| PlatformError::new(format!("wl-copy unavailable (install wl-clipboard): {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(bytes)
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

#[repr(C)]
#[derive(Clone, Copy)]
struct WinMouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WinKeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
union WinInputUnion {
    _mi: WinMouseInput,
    ki: WinKeybdInput,
}

#[repr(C)]
struct WinInput {
    input_type: u32,
    u: WinInputUnion,
}

#[allow(dead_code)]
fn win_kbd_input(vk: u16, flags: u32) -> WinInput {
    WinInput {
        input_type: 1, // INPUT_KEYBOARD
        u: WinInputUnion {
            ki: WinKeybdInput {
                w_vk: vk,
                w_scan: 0,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

#[cfg(target_os = "windows")]
fn wait_for_modifiers_released(max_wait: Duration) {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(v_key: i32) -> i16;
    }

    const MOD_VKS: [i32; 5] = [
        0x10, // VK_SHIFT
        0x11, // VK_CONTROL
        0x12, // VK_MENU (Alt)
        0x5B, // VK_LWIN
        0x5C, // VK_RWIN
    ];

    let deadline = std::time::Instant::now() + max_wait;
    loop {
        let any_down = MOD_VKS.iter().any(|&vk| {
            // SAFETY: Queries key-down state of standard modifier virtual keys only.
            (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0
        });
        if !any_down || std::time::Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(target_os = "windows")]
fn simulate_paste_shortcut(_use_shift: bool) -> Result<(), PlatformError> {
    #[link(name = "user32")]
    extern "system" {
        fn SendInput(c_inputs: u32, p_inputs: *const WinInput, cb_size: i32) -> u32;
    }

    const VK_CONTROL: u16 = 0x11;
    const VK_V: u16 = 0x56;
    const KEYEVENTF_KEYUP: u32 = 0x0002;

    wait_for_modifiers_released(Duration::from_millis(250));

    let inputs = [
        win_kbd_input(VK_CONTROL, 0),
        win_kbd_input(VK_V, 0),
        win_kbd_input(VK_V, KEYEVENTF_KEYUP),
        win_kbd_input(VK_CONTROL, KEYEVENTF_KEYUP),
    ];

    // SAFETY: `inputs` is a valid contiguous array of 4 `WinInput` structs matching Win32 `INPUT`.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<WinInput>() as i32,
        )
    };
    if sent != inputs.len() as u32 {
        return Err(PlatformError::new(format!(
            "Win32 SendInput sent {sent}/{} keyboard events",
            inputs.len()
        )));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn simulate_paste_shortcut(_use_shift: bool) -> Result<(), PlatformError> {
    use std::ffi::c_void;

    if !is_accessibility_trusted() {
        return Err(PlatformError::new(
            "Accessibility permission required on macOS: System Settings -> Privacy & Security -> Accessibility -> Push2Text",
        ));
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateKeyboardEvent(
            source: *const c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    const K_VK_ANSI_V: u16 = 9;
    const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;
    const K_CG_HID_EVENT_TAP: u32 = 0;

    // SAFETY: Creates, flags, posts, and releases valid CoreGraphics keyboard events on trusted macOS session.
    unsafe {
        let down = CGEventCreateKeyboardEvent(std::ptr::null(), K_VK_ANSI_V, true);
        let up = CGEventCreateKeyboardEvent(std::ptr::null(), K_VK_ANSI_V, false);
        if down.is_null() || up.is_null() {
            if !down.is_null() {
                CFRelease(down);
            }
            if !up.is_null() {
                CFRelease(up);
            }
            return Err(PlatformError::new(
                "failed to create CoreGraphics Cmd+V paste event",
            ));
        }

        CGEventSetFlags(down, K_CG_EVENT_FLAG_MASK_COMMAND);
        CGEventSetFlags(up, K_CG_EVENT_FLAG_MASK_COMMAND);
        CGEventPost(K_CG_HID_EVENT_TAP, down);
        CGEventPost(K_CG_HID_EVENT_TAP, up);
        CFRelease(down);
        CFRelease(up);
    }

    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn simulate_paste_shortcut(_use_shift: bool) -> Result<(), PlatformError> {
    Err(PlatformError::new(
        "paste shortcut simulation is not supported on this OS",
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

    #[test]
    fn win32_input_struct_matches_abi_size() {
        let expected = if cfg!(target_pointer_width = "64") {
            40
        } else {
            28
        };
        assert_eq!(std::mem::size_of::<WinInput>(), expected);
        let inp = win_kbd_input(0x56, 0);
        assert_eq!(inp.input_type, 1);
    }

    #[test]
    fn selects_wayland_clipboard_kind_from_mime_list() {
        assert_eq!(
            select_wayland_clipboard_kind("text/plain;charset=utf-8\nUTF8_STRING\n"),
            WaylandClipboardKind::Text
        );
        assert_eq!(
            select_wayland_clipboard_kind("image/png\n"),
            WaylandClipboardKind::ImagePng
        );
        assert_eq!(
            select_wayland_clipboard_kind("text/html\nimage/png\n"),
            WaylandClipboardKind::ImagePng
        );
        assert_eq!(
            select_wayland_clipboard_kind(""),
            WaylandClipboardKind::None
        );
    }
}
