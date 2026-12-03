//! Single-source project metadata and allowlisted external browser launcher.

use serde::Serialize;

pub const AUTHOR_NAME: &str = "mrfireflygenai";
pub const GITHUB_URL: &str = "https://github.com/mrfireflygenai/push2text";
pub const ISSUES_URL: &str = "https://github.com/mrfireflygenai/push2text/issues";
pub const DISCUSSIONS_URL: &str = "https://github.com/mrfireflygenai/push2text/discussions";
// Fill these URLs once the Boosty / Telegram pages are live; empty strings hide those buttons in UI.
pub const BOOSTY_URL: &str = "";
pub const TELEGRAM_URL: &str = "";

#[derive(Debug, Clone, Serialize)]
pub struct ProjectLinksDto {
    pub author_name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub github_url: &'static str,
    pub issues_url: &'static str,
    pub discussions_url: &'static str,
    pub boosty_url: &'static str,
    pub telegram_url: &'static str,
}

pub fn project_links() -> ProjectLinksDto {
    ProjectLinksDto {
        author_name: AUTHOR_NAME,
        version: env!("CARGO_PKG_VERSION"),
        license: "MIT",
        github_url: GITHUB_URL,
        issues_url: ISSUES_URL,
        discussions_url: DISCUSSIONS_URL,
        boosty_url: BOOSTY_URL,
        telegram_url: TELEGRAM_URL,
    }
}

/// Map a fixed UI `link_id` to a compile-time allowlisted HTTPS URL.
pub fn resolve_allowed_url(link_id: &str) -> Result<&'static str, String> {
    let url = match link_id {
        "github" => GITHUB_URL,
        "issues" => ISSUES_URL,
        "discussions" => DISCUSSIONS_URL,
        "boosty" => BOOSTY_URL,
        "telegram" => TELEGRAM_URL,
        _ => return Err(format!("Unknown link id: {link_id}")),
    };
    if url.trim().is_empty() {
        return Err("Link is not configured yet".to_string());
    }
    Ok(url)
}

/// Open an allowlisted `https://` URL in the user's default system browser without network crates.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Refusing to open non-HTTPS URL".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        use std::process::{Command, Stdio};
        Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to launch browser via xdg-open: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};
        Command::new("open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to launch browser via open: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> *mut c_void;
        }

        fn to_wide_null(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        }

        let op_w = to_wide_null("open");
        let url_w = to_wide_null(url);
        const SW_SHOWNORMAL: i32 = 1;
        // SAFETY: `op_w` and `url_w` are valid null-terminated UTF-16 strings for `ShellExecuteW`.
        let res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op_w.as_ptr(),
                url_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res as isize) <= 32 {
            return Err(format!("ShellExecuteW failed with code {}", res as isize));
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        Err("Opening external browser is not supported on this OS".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_accepts_github_and_rejects_unconfigured_or_arbitrary_ids() {
        assert_eq!(resolve_allowed_url("github").unwrap(), GITHUB_URL);
        assert_eq!(resolve_allowed_url("issues").unwrap(), ISSUES_URL);
        assert_eq!(resolve_allowed_url("discussions").unwrap(), DISCUSSIONS_URL);

        // Boosty & Telegram default to empty placeholders until configured.
        assert!(resolve_allowed_url("boosty").is_err());
        assert!(resolve_allowed_url("telegram").is_err());

        // Arbitrary strings / URLs must never pass the allowlist.
        assert!(resolve_allowed_url("https://evil.com").is_err());
        assert!(resolve_allowed_url("other").is_err());
    }
}
