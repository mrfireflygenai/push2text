//! Cross-platform OS adapter traits and concrete implementations for Push2Text.

pub mod audio;
pub mod autostart;
pub mod hotkey;
pub mod paste;

use std::fmt;

pub use audio::{play_feedback_tone, resample_to_16k, CpalAudioInput, TARGET_SAMPLE_RATE};
pub use autostart::OsAutostart;
pub use hotkey::{
    detect_display_server, parse_shortcut, DisplayServer, GlobalHotkeyWatcher, HotkeyEvent,
    KeyToken, X11HotkeyWatcher,
};
pub use paste::{
    is_accessibility_trusted, is_terminal_wm_class, probe_wayland_paste_tools,
    SystemTextInjector, WaylandPasteTools,
};

/// Error returned by platform adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformError {
    pub message: String,
}

impl PlatformError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PlatformError {}

/// Metadata describing an audio input device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Audio capture abstraction producing 16 kHz mono float32 PCM samples.
pub trait AudioInput: Send + Sync {
    fn list_devices(&self) -> Result<Vec<AudioDeviceInfo>, PlatformError>;
    fn start_capture(&mut self, device_id: Option<&str>) -> Result<(), PlatformError>;
    fn stop_capture(&mut self) -> Result<Vec<f32>, PlatformError>;
    fn current_rms(&self) -> f32;
}

/// Dictation trigger mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyMode {
    PushToTalk,
    Toggle,
}

/// Global hotkey backend abstraction.
pub trait HotkeyBackend: Send + Sync {
    fn register(&mut self, shortcut: &str, mode: HotkeyMode) -> Result<(), PlatformError>;
    fn unregister(&mut self) -> Result<(), PlatformError>;
}

/// Options controlling how recognized text is injected into the active window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteOptions {
    pub restore_clipboard: bool,
    pub restore_delay_ms: u64,
    pub copy_only: bool,
    pub allow_multiline: bool,
    pub append_trailing_space: bool,
}

impl Default for PasteOptions {
    fn default() -> Self {
        Self {
            restore_clipboard: true,
            restore_delay_ms: 150,
            copy_only: false,
            allow_multiline: false,
            append_trailing_space: true,
        }
    }
}

/// Active-window text injection abstraction.
pub trait TextInjector: Send + Sync {
    fn inject_text(&self, text: &str, options: &PasteOptions) -> Result<(), PlatformError>;
}

/// OS autostart and permission inspection abstraction.
pub trait Autostart: Send + Sync {
    fn is_enabled(&self) -> Result<bool, PlatformError>;
    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_options_defaults_are_safe() {
        let opts = PasteOptions::default();
        assert!(opts.restore_clipboard);
        assert!(opts.append_trailing_space);
        assert!(!opts.copy_only);
        assert!(!opts.allow_multiline);
        assert!(opts.restore_delay_ms >= 100);
    }
}
