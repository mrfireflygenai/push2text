//! OS autostart management (XDG desktop entry on Linux, HKCU Run on Windows, LaunchAgent on macOS).

#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::fs;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::path::PathBuf;

use crate::{Autostart, PlatformError};

/// Render a clean-room macOS LaunchAgent plist (`org.push2text.desktop`) for `exe_path`.
pub fn render_macos_launch_agent_plist(exe_path: &str) -> String {
    let escaped = exe_path
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;");

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>org.push2text.desktop</string>
  <key>ProgramArguments</key>
  <array>
    <string>{escaped}</string>
    <string>--minimized</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
    )
}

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

    #[cfg(target_os = "macos")]
    fn launch_agent_path() -> Result<PathBuf, PlatformError> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| PlatformError::new("cannot determine HOME for LaunchAgents"))?;
        Ok(home
            .join("Library")
            .join("LaunchAgents")
            .join("org.push2text.desktop.plist"))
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
            "[Desktop Entry]\nType=Application\nName=Push2Text\nComment=100% offline voice-to-text dictation\nExec=\"{}\" --minimized\nTerminal=false\nCategories=Utility;\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        fs::write(&path, content)
            .map_err(|e| PlatformError::new(format!("cannot write autostart file: {e}")))?;
        Ok(())
    }
}

#[cfg(target_os = "windows")]
impl Autostart for OsAutostart {
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        use std::os::windows::process::CommandExt as _;
        use std::process::{Command, Stdio};

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

        let status = Command::new("reg")
            .args(["query", RUN_KEY, "/v", "Push2Text"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| PlatformError::new(format!("reg query failed: {e}")))?;
        Ok(status.success())
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError> {
        use std::os::windows::process::CommandExt as _;
        use std::process::{Command, Stdio};

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

        if !enabled {
            if !self.is_enabled()? {
                return Ok(());
            }
            let status = Command::new("reg")
                .args(["delete", RUN_KEY, "/v", "Push2Text", "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| PlatformError::new(format!("reg delete failed: {e}")))?;
            if !status.success() {
                return Err(PlatformError::new("failed to remove Windows autostart key"));
            }
            return Ok(());
        }

        let exe = std::env::current_exe()
            .map_err(|e| PlatformError::new(format!("cannot locate executable path: {e}")))?;
        let quoted = format!("\"{}\" --minimized", exe.display());

        let status = Command::new("reg")
            .args([
                "add", RUN_KEY, "/v", "Push2Text", "/t", "REG_SZ", "/d", &quoted, "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| PlatformError::new(format!("reg add failed: {e}")))?;
        if !status.success() {
            return Err(PlatformError::new("failed to register Windows autostart key"));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
impl Autostart for OsAutostart {
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        Ok(Self::launch_agent_path()?.is_file())
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError> {
        let path = Self::launch_agent_path()?;
        if !enabled {
            if path.exists() {
                fs::remove_file(&path).map_err(|e| {
                    PlatformError::new(format!("cannot remove LaunchAgent plist: {e}"))
                })?;
            }
            return Ok(());
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                PlatformError::new(format!("cannot create LaunchAgents directory: {e}"))
            })?;
        }
        let exe = std::env::current_exe()
            .map_err(|e| PlatformError::new(format!("cannot locate executable path: {e}")))?;
        let plist = render_macos_launch_agent_plist(&exe.to_string_lossy());
        fs::write(&path, plist)
            .map_err(|e| PlatformError::new(format!("cannot write LaunchAgent plist: {e}")))?;
        Ok(())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
impl Autostart for OsAutostart {
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        Ok(false)
    }

    fn set_enabled(&self, _enabled: bool) -> Result<(), PlatformError> {
        Err(PlatformError::new(
            "autostart is not supported on this OS",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_escaped_macos_launch_agent_plist() {
        let plist = render_macos_launch_agent_plist(
            "/Applications/Push2Text & Tools.app/Contents/MacOS/Push2Text",
        );
        assert!(plist.contains("<string>org.push2text.desktop</string>"));
        assert!(plist.contains("Push2Text &amp; Tools.app/Contents/MacOS/Push2Text"));
        assert!(plist.contains("<string>--minimized</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }
}
