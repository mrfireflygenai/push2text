//! Global hotkey parsing, display server detection, and X11 non-grabbing listener.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::{HotkeyBackend, HotkeyMode, PlatformError};

/// Detected OS display server / windowing backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayServer {
    X11,
    Wayland,
    Windows,
    MacOS,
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
    #[cfg(target_os = "windows")]
    {
        DisplayServer::Windows
    }
    #[cfg(target_os = "macos")]
    {
        DisplayServer::MacOS
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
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

const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(250);

/// Stateful edge detector for global hotkey polling loops with Toggle debounce.
#[derive(Debug, Clone)]
pub struct HotkeyEdgeTracker {
    mode: HotkeyMode,
    prev_pressed: bool,
    last_toggle_at: Option<Instant>,
}

impl HotkeyEdgeTracker {
    pub fn new(mode: HotkeyMode, initial_pressed: bool) -> Self {
        Self {
            mode,
            prev_pressed: initial_pressed,
            last_toggle_at: None,
        }
    }

    pub fn update(&mut self, is_pressed: bool, now: Instant) -> Option<HotkeyEvent> {
        if is_pressed == self.prev_pressed {
            return None;
        }
        self.prev_pressed = is_pressed;
        match self.mode {
            HotkeyMode::PushToTalk => {
                if is_pressed {
                    Some(HotkeyEvent::StartRecording)
                } else {
                    Some(HotkeyEvent::StopRecording)
                }
            }
            HotkeyMode::Toggle => {
                if !is_pressed {
                    return None;
                }
                let allow = self
                    .last_toggle_at
                    .map_or(true, |last| now.duration_since(last) >= TOGGLE_DEBOUNCE);
                if allow {
                    self.last_toggle_at = Some(now);
                    Some(HotkeyEvent::ToggleRecording)
                } else {
                    None
                }
            }
        }
    }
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

/// Cross-platform alias for the global hotkey watcher backend.
pub type GlobalHotkeyWatcher = X11HotkeyWatcher;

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

                let sample_pressed = || -> Option<bool> {
                    let reply = conn.query_keymap().ok()?.reply().ok()?;
                    Some(groups.iter().all(|codes| {
                        codes.iter().any(|&kc| {
                            let byte = (kc as usize) / 8;
                            let bit = (kc as usize) % 8;
                            byte < reply.keys.len() && (reply.keys[byte] & (1 << bit)) != 0
                        })
                    }))
                };

                let initial_pressed = sample_pressed().unwrap_or(false);
                let mut tracker = HotkeyEdgeTracker::new(mode, initial_pressed);

                while !stop_clone.load(Ordering::Relaxed) {
                    // Drain any grabbed key press/release events so the X11 queue stays empty.
                    while let Ok(Some(_)) = conn.poll_for_event() {}

                    if let Some(is_pressed) = sample_pressed() {
                        if let Some(ev) = tracker.update(is_pressed, Instant::now()) {
                            cb_clone(ev);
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

/// Map a normalized [`KeyToken`] to Windows Win32 virtual-key (`VK_*`) codes.
pub fn token_win_vkeys(token: KeyToken) -> Vec<i32> {
    match token {
        KeyToken::Ctrl => vec![0xA2, 0xA3],     // VK_LCONTROL, VK_RCONTROL
        KeyToken::Shift => vec![0xA0, 0xA1],    // VK_LSHIFT, VK_RSHIFT
        KeyToken::Alt => vec![0xA4, 0xA5],      // VK_LMENU, VK_RMENU
        KeyToken::LeftAlt => vec![0xA4],        // VK_LMENU
        KeyToken::RightAlt => vec![0xA5],       // VK_RMENU
        KeyToken::Super => vec![0x5B, 0x5C],    // VK_LWIN, VK_RWIN
        KeyToken::Space => vec![0x20],          // VK_SPACE
        KeyToken::Pause => vec![0x13],          // VK_PAUSE
        KeyToken::FnKey(n) => vec![0x6F + i32::from(n)], // VK_F1=0x70 .. VK_F12=0x7B
        KeyToken::Letter(ch) => vec![ch.to_ascii_uppercase() as i32],
    }
}

/// Map a normalized [`KeyToken`] to macOS Carbon/Quartz virtual keycodes (`kVK_*`).
pub fn token_macos_keycodes(token: KeyToken) -> Vec<u16> {
    const FN_CODES: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    match token {
        KeyToken::Ctrl => vec![59, 62],  // kVK_Control, kVK_RightControl
        KeyToken::Shift => vec![56, 60], // kVK_Shift, kVK_RightShift
        KeyToken::Alt => vec![58, 61],   // kVK_Option, kVK_RightOption
        KeyToken::LeftAlt => vec![58],   // kVK_Option
        KeyToken::RightAlt => vec![61],  // kVK_RightOption
        KeyToken::Super => vec![55, 54], // kVK_Command, kVK_RightCommand
        KeyToken::Space => vec![49],     // kVK_Space
        KeyToken::Pause => vec![113],    // kVK_F15 / Pause
        KeyToken::FnKey(n) => {
            if (1..=12).contains(&n) {
                vec![FN_CODES[(n - 1) as usize]]
            } else {
                Vec::new()
            }
        }
        KeyToken::Letter(ch) => match ch.to_ascii_uppercase() {
            'A' => vec![0],
            'S' => vec![1],
            'D' => vec![2],
            'F' => vec![3],
            'H' => vec![4],
            'G' => vec![5],
            'Z' => vec![6],
            'X' => vec![7],
            'C' => vec![8],
            'V' => vec![9],
            'B' => vec![11],
            'Q' => vec![12],
            'W' => vec![13],
            'E' => vec![14],
            'R' => vec![15],
            'Y' => vec![16],
            'T' => vec![17],
            'O' => vec![31],
            'U' => vec![32],
            'I' => vec![34],
            'P' => vec![35],
            'L' => vec![37],
            'J' => vec![38],
            'K' => vec![40],
            'N' => vec![45],
            'M' => vec![46],
            _ => Vec::new(),
        },
    }
}

#[cfg(target_os = "windows")]
impl HotkeyBackend for X11HotkeyWatcher {
    fn register(&mut self, shortcut: &str, mode: HotkeyMode) -> Result<(), PlatformError> {
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(v_key: i32) -> i16;
        }

        self.unregister()?;
        let tokens = parse_shortcut(shortcut)?;
        let groups: Vec<Vec<i32>> = tokens.iter().copied().map(token_win_vkeys).collect();
        if groups.iter().any(|g| g.is_empty()) {
            return Err(PlatformError::new(format!(
                "unsupported shortcut on Windows: {shortcut}"
            )));
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let cb_clone = Arc::clone(&self.callback);

        let handle = thread::Builder::new()
            .name("push2text-win-hotkey".to_string())
            .spawn(move || {
                let sample_pressed = || -> bool {
                    groups.iter().all(|codes| {
                        codes.iter().any(|&vk| {
                            // SAFETY: GetAsyncKeyState only checks the key-down state of our target VK.
                            let state = unsafe { GetAsyncKeyState(vk) };
                            (state as u16 & 0x8000) != 0
                        })
                    })
                };

                let mut tracker = HotkeyEdgeTracker::new(mode, sample_pressed());

                while !stop_clone.load(Ordering::Relaxed) {
                    if let Some(ev) = tracker.update(sample_pressed(), Instant::now()) {
                        cb_clone(ev);
                    }
                    thread::sleep(Duration::from_millis(15));
                }
            })
            .map_err(|e| PlatformError::new(format!("failed to spawn Windows hotkey thread: {e}")))?;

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

#[cfg(target_os = "macos")]
impl HotkeyBackend for X11HotkeyWatcher {
    fn register(&mut self, shortcut: &str, mode: HotkeyMode) -> Result<(), PlatformError> {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
        }
        const K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE: i32 = 0;

        self.unregister()?;
        let tokens = parse_shortcut(shortcut)?;
        let groups: Vec<Vec<u16>> = tokens.iter().copied().map(token_macos_keycodes).collect();
        if groups.iter().any(|g| g.is_empty()) {
            return Err(PlatformError::new(format!(
                "unsupported shortcut on macOS: {shortcut}"
            )));
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let cb_clone = Arc::clone(&self.callback);

        let handle = thread::Builder::new()
            .name("push2text-macos-hotkey".to_string())
            .spawn(move || {
                let sample_pressed = || -> bool {
                    groups.iter().all(|codes| {
                        codes.iter().any(|&kc| {
                            // SAFETY: CGEventSourceKeyState inspects only the configured hotkey state.
                            unsafe {
                                CGEventSourceKeyState(
                                    K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE,
                                    kc,
                                )
                            }
                        })
                    })
                };

                let mut tracker = HotkeyEdgeTracker::new(mode, sample_pressed());

                while !stop_clone.load(Ordering::Relaxed) {
                    if let Some(ev) = tracker.update(sample_pressed(), Instant::now()) {
                        cb_clone(ev);
                    }
                    thread::sleep(Duration::from_millis(15));
                }
            })
            .map_err(|e| PlatformError::new(format!("failed to spawn macOS hotkey thread: {e}")))?;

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

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
impl HotkeyBackend for X11HotkeyWatcher {
    fn register(&mut self, shortcut: &str, _mode: HotkeyMode) -> Result<(), PlatformError> {
        let _ = parse_shortcut(shortcut)?;
        Err(PlatformError::new(
            "global hotkey backend is not supported on this OS",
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

    #[test]
    fn maps_windows_and_macos_keycodes() {
        assert_eq!(token_win_vkeys(KeyToken::RightAlt), vec![0xA5]);
        assert_eq!(token_win_vkeys(KeyToken::Space), vec![0x20]);
        assert_eq!(token_win_vkeys(KeyToken::FnKey(8)), vec![0x77]);
        assert_eq!(token_win_vkeys(KeyToken::Letter('v')), vec![0x56]);

        assert_eq!(token_macos_keycodes(KeyToken::RightAlt), vec![61]);
        assert_eq!(token_macos_keycodes(KeyToken::Space), vec![49]);
        assert_eq!(token_macos_keycodes(KeyToken::FnKey(1)), vec![122]);
        assert_eq!(token_macos_keycodes(KeyToken::FnKey(8)), vec![100]);
        assert_eq!(token_macos_keycodes(KeyToken::FnKey(12)), vec![111]);
        for ch in 'A'..='Z' {
            assert_eq!(token_macos_keycodes(KeyToken::Letter(ch)).len(), 1);
        }
    }

    #[test]
    fn edge_tracker_handles_initial_press_ptt_and_toggle_debounce() {
        let t0 = Instant::now();

        // Initial key held must not trigger an immediate event.
        let mut ptt = HotkeyEdgeTracker::new(HotkeyMode::PushToTalk, true);
        assert_eq!(ptt.update(true, t0), None);
        assert_eq!(
            ptt.update(false, t0 + Duration::from_millis(20)),
            Some(HotkeyEvent::StopRecording)
        );
        assert_eq!(
            ptt.update(true, t0 + Duration::from_millis(40)),
            Some(HotkeyEvent::StartRecording)
        );

        // Toggle emits ToggleRecording on press, ignores bounce < 250ms, allows >= 250ms.
        let mut toggle = HotkeyEdgeTracker::new(HotkeyMode::Toggle, false);
        assert_eq!(
            toggle.update(true, t0),
            Some(HotkeyEvent::ToggleRecording)
        );
        assert_eq!(toggle.update(false, t0 + Duration::from_millis(50)), None);
        // Bounce within 250ms of t0 is suppressed.
        assert_eq!(toggle.update(true, t0 + Duration::from_millis(120)), None);
        assert_eq!(toggle.update(false, t0 + Duration::from_millis(160)), None);
        // Press >= 250ms after t0 is accepted.
        assert_eq!(
            toggle.update(true, t0 + Duration::from_millis(260)),
            Some(HotkeyEvent::ToggleRecording)
        );
    }
}
