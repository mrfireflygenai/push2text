//! Global hotkey parsing, display server detection, and X11 non-grabbing listener.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::{HotkeyBackend, HotkeyMode, PlatformError};

/// Detected Linux/OS display server protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayServer {
    X11,
    Wayland,
    Unknown,
}

/// Detect the active desktop display server.
pub fn detect_display_server() -> DisplayServer {
    #[cfg(target_os = "linux")]
    {
        let session_type = std::env::var("XDG_SESSION_TYPE")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if session_type == "wayland" || std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return DisplayServer::Wayland;
        }
        if session_type == "x11" || std::env::var_os("DISPLAY").is_some() {
            return DisplayServer::X11;
        }
        DisplayServer::Unknown
    }
    #[cfg(not(target_os = "linux"))]
    {
        DisplayServer::Unknown
    }
}

/// Events emitted by the global hotkey watcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    StartRecording,
    StopRecording,
    ToggleRecording,
}

/// Normalized key token parsed from a shortcut string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyToken {
    Ctrl,
    Shift,
    Alt,
    LeftAlt,
    RightAlt,
    Super,
    Space,
    Pause,
    FnKey(u8),
    Letter(char),
}

/// Parse a user shortcut string such as `"RightAlt"`, `"F9"`, or `"Ctrl+Space"`.
pub fn parse_shortcut(shortcut: &str) -> Result<Vec<KeyToken>, PlatformError> {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return Err(PlatformError::new("shortcut cannot be empty"));
    }

    let mut tokens = Vec::new();
    for raw_part in trimmed.split('+') {
        let part = raw_part.trim().to_ascii_lowercase();
        let token = match part.as_str() {
            "ctrl" | "control" => KeyToken::Ctrl,
            "shift" => KeyToken::Shift,
            "alt" => KeyToken::Alt,
            "leftalt" | "lalt" | "alt_l" => KeyToken::LeftAlt,
            "rightalt" | "ralt" | "alt_r" | "altgr" => KeyToken::RightAlt,
            "super" | "win" | "meta" | "cmd" => KeyToken::Super,
            "space" => KeyToken::Space,
            "pause" | "break" => KeyToken::Pause,
            _ if part.starts_with('f') && part.len() <= 3 => {
                let num: u8 = part[1..].parse().map_err(|_| {
                    PlatformError::new(format!("unknown function key '{raw_part}'"))
                })?;
                if (1..=12).contains(&num) {
                    KeyToken::FnKey(num)
                } else {
                    return Err(PlatformError::new(format!(
                        "function key out of range: '{raw_part}'"
                    )));
                }
            }
            _ if part.len() == 1 => {
                let ch = part.chars().next().unwrap_or_default();
                if ch.is_ascii_alphabetic() {
                    KeyToken::Letter(ch.to_ascii_uppercase())
                } else {
                    return Err(PlatformError::new(format!("unsupported key '{raw_part}'")));
                }
            }
            _ => return Err(PlatformError::new(format!("unknown key '{raw_part}'"))),
        };
        if !tokens.contains(&token) {
            tokens.push(token);
        }
    }

    Ok(tokens)
}

/// Split shortcut tokens into `(modifier_tokens, trigger_token)` for passive X11 grabbing.
pub fn split_modifiers_and_trigger(tokens: &[KeyToken]) -> (Vec<KeyToken>, KeyToken) {
    let is_mod = |t: &KeyToken| {
        matches!(
            t,
            KeyToken::Ctrl | KeyToken::Shift | KeyToken::Alt | KeyToken::LeftAlt | KeyToken::RightAlt | KeyToken::Super
        )
    };
    if let Some(pos) = tokens.iter().rposition(|t| !is_mod(t)) {
        let mut mods = Vec::with_capacity(tokens.len().saturating_sub(1));
        for (i, &t) in tokens.iter().enumerate() {
            if i != pos {
                mods.push(t);
            }
        }
        (mods, tokens[pos])
    } else {
        let last = *tokens.last().expect("shortcut has at least one token");
        (tokens[..tokens.len().saturating_sub(1)].to_vec(), last)
    }
}

pub type HotkeyCallback = Box<dyn Fn(HotkeyEvent) + Send + Sync + 'static>;

/// Non-grabbing X11 `query_keymap` global hotkey watcher.
///
/// Inspects ONLY the configured shortcut keycodes and discards everything else,
/// avoiding global keyboard grabs and X11 auto-repeat glitches.
pub struct X11HotkeyWatcher {
    callback: Arc<HotkeyCallback>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    active_shortcut: Option<String>,
}

impl X11HotkeyWatcher {
    pub fn new(callback: impl Fn(HotkeyEvent) + Send + Sync + 'static) -> Self {
        Self {
            callback: Arc::new(Box::new(callback)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            worker: None,
            active_shortcut: None,
        }
    }

    pub fn active_shortcut(&self) -> Option<&str> {
        self.active_shortcut.as_deref()
    }
}

impl Drop for X11HotkeyWatcher {
    fn drop(&mut self) {
        let _ = self.unregister();
    }
}

#[cfg(target_os = "linux")]
impl HotkeyBackend for X11HotkeyWatcher {
    fn register(&mut self, shortcut: &str, mode: HotkeyMode) -> Result<(), PlatformError> {
        use x11rb::connection::Connection as _;

        self.unregister()?;
        if detect_display_server() == DisplayServer::Wayland && std::env::var_os("DISPLAY").is_none()
        {
            return Err(PlatformError::new(
                "Wayland session without X11: bind a compositor shortcut to 'push2text-desktop --toggle' (local Unix socket IPC)",
            ));
        }
        let tokens = parse_shortcut(shortcut)?;

        let (conn, screen_num) = x11rb::connect(None)
            .map_err(|e| PlatformError::new(format!("X11 connect failed for hotkeys: {e}")))?;

        let groups = resolve_x11_keycodes(&conn, &tokens)?;
        let (mod_tokens, trigger_token) = split_modifiers_and_trigger(&tokens);
        let trigger_keycodes = resolve_x11_keycodes(&conn, &[trigger_token])?
            .into_iter()
            .next()
            .unwrap_or_default();
        let base_mods = modifier_mask_from_tokens(&mod_tokens);
        let root = conn.setup().roots[screen_num].root;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let cb_clone = Arc::clone(&self.callback);

        let handle = thread::Builder::new()
            .name("push2text-x11-hotkey".to_string())
            .spawn(move || {
                use x11rb::connection::Connection as _;
                use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask};

                // Passively grab the configured shortcut in ASYNC mode so X11 key
                // auto-repeat events never reach or flicker the active window's cursor.
                let lock_variants = [
                    ModMask::from(0u16),
                    ModMask::LOCK,
                    ModMask::M2,
                    ModMask::LOCK | ModMask::M2,
                ];
                let mut grabbed: Vec<(u8, ModMask)> = Vec::new();
                for &kc in &trigger_keycodes {
                    for &lock in &lock_variants {
                        let mask = base_mods | lock;
                        if let Ok(cookie) = conn.grab_key(
                            false,
                            root,
                            mask,
                            kc,
                            GrabMode::ASYNC,
                            GrabMode::ASYNC,
                        ) {
                            if cookie.check().is_ok() {
                                grabbed.push((kc, mask));
                            }
                        }
                    }
                }
                let _ = conn.flush();

                let mut prev_pressed = false;
                let mut toggle_recording = false;

                while !stop_clone.load(Ordering::Relaxed) {
                    // Drain any grabbed key press/release events so the X11 queue stays empty.
                    while let Ok(Some(_)) = conn.poll_for_event() {}

                    if let Ok(cookie) = conn.query_keymap() {
                        if let Ok(reply) = cookie.reply() {
                            let is_pressed = groups.iter().all(|codes| {
                                codes.iter().any(|&kc| {
                                    let byte = (kc as usize) / 8;
                                    let bit = (kc as usize) % 8;
                                    byte < reply.keys.len() && (reply.keys[byte] & (1 << bit)) != 0
                                })
                            });

                            if is_pressed != prev_pressed {
                                prev_pressed = is_pressed;
                                match mode {
                                    HotkeyMode::PushToTalk => {
                                        if is_pressed {
                                            cb_clone(HotkeyEvent::StartRecording);
                                        } else {
                                            cb_clone(HotkeyEvent::StopRecording);
                                        }
                                    }
                                    HotkeyMode::Toggle => {
                                        if is_pressed {
                                            toggle_recording = !toggle_recording;
                                            if toggle_recording {
                                                cb_clone(HotkeyEvent::StartRecording);
                                            } else {
                                                cb_clone(HotkeyEvent::StopRecording);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(15));
                }

                for (kc, mask) in grabbed {
                    let _ = conn.ungrab_key(kc, root, mask);
                }
                let _ = conn.flush();
            })
            .map_err(|e| PlatformError::new(format!("failed to spawn hotkey thread: {e}")))?;

        self.stop_flag = stop_flag;
        self.worker = Some(handle);
        self.active_shortcut = Some(shortcut.to_string());
        Ok(())
    }

    fn unregister(&mut self) -> Result<(), PlatformError> {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.active_shortcut = None;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn modifier_mask_from_tokens(tokens: &[KeyToken]) -> x11rb::protocol::xproto::ModMask {
    use x11rb::protocol::xproto::ModMask;
    let mut mask = ModMask::from(0u16);
    for token in tokens {
        match token {
            KeyToken::Ctrl => mask = mask | ModMask::CONTROL,
            KeyToken::Shift => mask = mask | ModMask::SHIFT,
            KeyToken::Alt | KeyToken::LeftAlt | KeyToken::RightAlt => mask = mask | ModMask::M1,
            KeyToken::Super => mask = mask | ModMask::M4,
            _ => {}
        }
    }
    mask
}

#[cfg(not(target_os = "linux"))]
impl HotkeyBackend for X11HotkeyWatcher {
    fn register(&mut self, shortcut: &str, _mode: HotkeyMode) -> Result<(), PlatformError> {
        let _ = parse_shortcut(shortcut)?;
        Err(PlatformError::new(
            "global hotkey backend is not yet implemented on this OS (planned for Phase 4)",
        ))
    }

    fn unregister(&mut self) -> Result<(), PlatformError> {
        self.active_shortcut = None;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn token_keysyms(token: KeyToken) -> Vec<u32> {
    match token {
        KeyToken::Ctrl => vec![0xffe3, 0xffe4],        // Control_L, Control_R
        KeyToken::Shift => vec![0xffe1, 0xffe2],       // Shift_L, Shift_R
        KeyToken::Alt => vec![0xffe9, 0xffea, 0xfe03], // Alt_L, Alt_R, ISO_Level3_Shift
        KeyToken::LeftAlt => vec![0xffe9],             // Alt_L
        KeyToken::RightAlt => vec![0xffea, 0xfe03],    // Alt_R, ISO_Level3_Shift (AltGr)
        KeyToken::Super => vec![0xffeb, 0xffec],       // Super_L, Super_R
        KeyToken::Space => vec![0x0020],               // space
        KeyToken::Pause => vec![0xff13],               // Pause
        KeyToken::FnKey(n) => vec![0xffbd + u32::from(n)], // F1=0xffbe .. F12=0xffc9
        KeyToken::Letter(ch) => {
            let lower = ch.to_ascii_lowercase() as u32;
            let upper = ch.to_ascii_uppercase() as u32;
            vec![lower, upper]
        }
    }
}

#[cfg(target_os = "linux")]
fn resolve_x11_keycodes<C: x11rb::connection::Connection>(
    conn: &C,
    tokens: &[KeyToken],
) -> Result<Vec<Vec<u8>>, PlatformError> {
    use x11rb::protocol::xproto::ConnectionExt as _;

    let setup = conn.setup();
    let min_kc = setup.min_keycode;
    let max_kc = setup.max_keycode;
    let count = max_kc.saturating_sub(min_kc).saturating_add(1);

    let mapping = conn
        .get_keyboard_mapping(min_kc, count)
        .map_err(|e| PlatformError::new(format!("get_keyboard_mapping failed: {e}")))?
        .reply()
        .map_err(|e| PlatformError::new(format!("keyboard mapping reply failed: {e}")))?;

    let per_kc = mapping.keysyms_per_keycode as usize;
    if per_kc == 0 {
        return Err(PlatformError::new("empty X11 keyboard mapping"));
    }

    let mut groups = Vec::with_capacity(tokens.len());
    for &token in tokens {
        let targets = token_keysyms(token);
        let mut matched = Vec::new();
        for (idx, chunk) in mapping.keysyms.chunks_exact(per_kc).enumerate() {
            if chunk.iter().any(|sym| targets.contains(sym)) {
                matched.push(min_kc + (idx as u8));
            }
        }
        if matched.is_empty() {
            return Err(PlatformError::new(format!(
                "no X11 keycode mapped for token {token:?}"
            )));
        }
        groups.push(matched);
    }

    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_and_combo_shortcuts() {
        assert_eq!(parse_shortcut("RightAlt").unwrap(), vec![KeyToken::RightAlt]);
        assert_eq!(
            parse_shortcut("ctrl + shift + space").unwrap(),
            vec![KeyToken::Ctrl, KeyToken::Shift, KeyToken::Space]
        );
        assert_eq!(parse_shortcut("F9").unwrap(), vec![KeyToken::FnKey(9)]);
    }

    #[test]
    fn rejects_invalid_shortcuts() {
        assert!(parse_shortcut("").is_err());
        assert!(parse_shortcut("F25").is_err());
        assert!(parse_shortcut("NonExistentKey").is_err());
    }

    #[test]
    fn splits_modifiers_and_trigger_properly() {
        let f8 = parse_shortcut("F8").unwrap();
        assert_eq!(split_modifiers_and_trigger(&f8), (vec![], KeyToken::FnKey(8)));

        let ralt = parse_shortcut("RightAlt").unwrap();
        assert_eq!(split_modifiers_and_trigger(&ralt), (vec![], KeyToken::RightAlt));

        let combo = parse_shortcut("Ctrl+Shift+Space").unwrap();
        assert_eq!(
            split_modifiers_and_trigger(&combo),
            (vec![KeyToken::Ctrl, KeyToken::Shift], KeyToken::Space)
        );
    }
}
