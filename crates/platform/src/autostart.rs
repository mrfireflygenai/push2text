//! OS autostart management (XDG autostart desktop entry on Linux).

use std::fs;
use std::path::PathBuf;

use crate::{Autostart, PlatformError};

/// Manages Push2Text autostart registration with the operating system.
pub struct OsAutostart;

impl Default for OsAutostart {
    fn default() -> Self {
        Self
    }
}

impl OsAutostart {
    pub fn new() -> Self {
        Self
    }

    #[cfg(target_os = "linux")]
    fn desktop_entry_path() -> Result<PathBuf, PlatformError> {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or_else(|| PlatformError::new("cannot determine XDG_CONFIG_HOME or HOME"))?;
        Ok(config_home.join("autostart").join("push2text.desktop"))
    }
}

#[cfg(target_os = "linux")]
impl Autostart for OsAutostart {
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        Ok(Self::desktop_entry_path()?.is_file())
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError> {
        let path = Self::desktop_entry_path()?;
        if !enabled {
            if path.exists() {
                fs::remove_file(&path)
                    .map_err(|e| PlatformError::new(format!("cannot remove autostart: {e}")))?;
            }
            return Ok(());
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                PlatformError::new(format!("cannot create autostart directory: {e}"))
            })?;
        }
        let exe = std::env::current_exe()
            .map_err(|e| PlatformError::new(format!("cannot locate executable path: {e}")))?;

        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Push2Text\nComment=100% offline voice-to-text dictation\nExec=\"{}\"\nTerminal=false\nCategories=Utility;\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        fs::write(&path, content)
            .map_err(|e| PlatformError::new(format!("cannot write autostart file: {e}")))?;
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
impl Autostart for OsAutostart {
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        Ok(false)
    }

    fn set_enabled(&self, _enabled: bool) -> Result<(), PlatformError> {
        Err(PlatformError::new(
            "autostart is not yet implemented on this OS (planned for Phase 4)",
        ))
    }
}
