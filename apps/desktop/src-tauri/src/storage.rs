//! Local `0600` JSON persistence for Push2Text settings and dictation history.

use std::fs;
use std::path::{Path, PathBuf};

use asr_core::{ReplacementRule, GIGAAM_DEV_ENCODER_FILENAME};
use directories::ProjectDirs;
use platform::{HotkeyMode, PasteOptions};
use serde::{Deserialize, Serialize};

const MAX_HISTORY_ENTRIES: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplacementRuleDto {
    pub pattern: String,
    pub replacement: String,
    pub case_sensitive: bool,
    #[serde(default)]
    pub strip_trailing_period: bool,
}

impl From<&ReplacementRuleDto> for ReplacementRule {
    fn from(dto: &ReplacementRuleDto) -> Self {
        Self {
            pattern: dto.pattern.clone(),
            replacement: dto.replacement.clone(),
            case_sensitive: dto.case_sensitive,
            strip_trailing_period: dto.strip_trailing_period,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: String, // "auto" | "ru" | "en"
    pub shortcut: String,
    pub mode: String, // "push_to_talk" | "toggle"
    pub device_id: String,
    pub intra_op_threads: usize,
    pub restore_clipboard: bool,
    pub restore_delay_ms: u64,
    pub copy_only: bool,
    pub allow_multiline: bool,
    pub append_trailing_space: bool,
    pub play_sounds: bool,
    pub autostart: bool,
    pub hide_from_taskbar: bool,
    pub save_history: bool,
    pub model_dir: String,
    pub vad_model_path: String,
    pub ort_dylib_path: String,
    pub replacements: Vec<ReplacementRuleDto>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "auto".to_string(),
            shortcut: "RightAlt".to_string(),
            mode: "push_to_talk".to_string(),
            device_id: "default".to_string(),
            intra_op_threads: 0,
            restore_clipboard: true,
            restore_delay_ms: 150,
            copy_only: false,
            allow_multiline: false,
            append_trailing_space: true,
            play_sounds: true,
            autostart: false,
            hide_from_taskbar: true,
            save_history: false,
            model_dir: discover_default_model_dir(),
            vad_model_path: discover_default_vad_path(),
            ort_dylib_path: discover_default_ort_path(),
            replacements: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn hotkey_mode(&self) -> HotkeyMode {
        if self.mode.eq_ignore_ascii_case("toggle") {
            HotkeyMode::Toggle
        } else {
            HotkeyMode::PushToTalk
        }
    }

    pub fn paste_options(&self) -> PasteOptions {
        PasteOptions {
            restore_clipboard: self.restore_clipboard,
            restore_delay_ms: self.restore_delay_ms,
            copy_only: self.copy_only,
            allow_multiline: self.allow_multiline,
            append_trailing_space: self.append_trailing_space,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: u64,
    pub timestamp_unix: u64,
    pub text: String,
    pub audio_duration_ms: u64,
    pub processing_ms: u64,
    pub rtf: f32,
}

#[derive(Debug, Clone)]
pub struct StoragePaths {
    pub settings_file: PathBuf,
    pub history_file: PathBuf,
}

impl StoragePaths {
    pub fn resolve() -> Result<Self, String> {
        let proj = ProjectDirs::from("org", "push2text", "Push2Text")
            .ok_or_else(|| "cannot resolve user config/data directory".to_string())?;
        Ok(Self {
            settings_file: proj.config_dir().to_path_buf().join("settings.json"),
            history_file: proj.data_local_dir().to_path_buf().join("history.json"),
        })
    }
}

pub fn load_settings(paths: &StoragePaths) -> AppSettings {
    let mut settings = match fs::read_to_string(&paths.settings_file) {
        Ok(raw) => serde_json::from_str::<AppSettings>(&raw).unwrap_or_default(),
        Err(_) => AppSettings::default(),
    };

    // Allow environment variables or standard install paths to supply paths when empty or stale.
    let model_dir_valid = !settings.model_dir.trim().is_empty()
        && Path::new(settings.model_dir.trim())
            .join(GIGAAM_DEV_ENCODER_FILENAME)
            .is_file();
    if !model_dir_valid {
        let discovered = discover_default_model_dir();
        if !discovered.is_empty() {
            settings.model_dir = discovered;
        }
    }

    let vad_valid = !settings.vad_model_path.trim().is_empty()
        && Path::new(settings.vad_model_path.trim()).is_file();
    if !vad_valid {
        let discovered = discover_default_vad_path();
        if !discovered.is_empty() {
            settings.vad_model_path = discovered;
        }
    }

    let ort_valid = !settings.ort_dylib_path.trim().is_empty()
        && Path::new(settings.ort_dylib_path.trim()).is_file();
    if !ort_valid {
        let discovered = discover_default_ort_path();
        if !discovered.is_empty() {
            settings.ort_dylib_path = discovered;
        }
    }

    settings
}

pub fn save_settings(paths: &StoragePaths, settings: &AppSettings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    write_private_file(&paths.settings_file, json.as_bytes())
}

pub fn load_history(paths: &StoragePaths) -> Vec<HistoryEntry> {
    match fs::read_to_string(&paths.history_file) {
        Ok(raw) => serde_json::from_str::<Vec<HistoryEntry>>(&raw).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save_history(paths: &StoragePaths, entries: &[HistoryEntry]) -> Result<(), String> {
    let truncated = if entries.len() > MAX_HISTORY_ENTRIES {
        &entries[..MAX_HISTORY_ENTRIES]
    } else {
        entries
    };
    let json = serde_json::to_string_pretty(truncated).map_err(|e| e.to_string())?;
    write_private_file(&paths.history_file, json.as_bytes())
}

fn write_private_file(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }

    fs::write(path, data).map_err(|e| format!("write file failed: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("chmod 0600 failed: {e}"))?;
    }

    Ok(())
}

fn discover_default_model_dir() -> String {
    let env_val = std::env::var("PUSH2TEXT_MODEL_DIR").ok();
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let data_dir = ProjectDirs::from("org", "push2text", "Push2Text")
        .map(|proj| proj.data_local_dir().to_path_buf());

    discover_model_dir_with(
        env_val.as_deref(),
        appdir.as_deref(),
        exe_dir.as_deref(),
        data_dir.as_deref(),
    )
}

fn discover_model_dir_with(
    env_val: Option<&str>,
    appdir: Option<&Path>,
    exe_dir: Option<&Path>,
    data_dir: Option<&Path>,
) -> String {
    if let Some(val) = env_val {
        let trimmed = val.trim();
        if !trimmed.is_empty() && Path::new(trimmed).join(GIGAAM_DEV_ENCODER_FILENAME).is_file() {
            return trimmed.to_string();
        }
    }

    let mut candidates = Vec::new();
    if let Some(root) = appdir {
        candidates.push(root.join("usr/share/push2text/models/asr"));
        candidates.push(root.join("usr/lib/push2text/models/asr"));
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("models/asr"));
        candidates.push(dir.join("resources/models/asr"));
        candidates.push(dir.join("../share/push2text/models/asr"));
        candidates.push(dir.join("../lib/push2text/models/asr"));
        candidates.push(dir.join("../Resources/models/asr"));
    }
    if let Some(data) = data_dir {
        candidates.push(data.join("models/asr"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/share/push2text/models/asr"));
        candidates.push(PathBuf::from("/usr/lib/push2text/models/asr"));
    }

    for candidate in candidates {
        if candidate.join(GIGAAM_DEV_ENCODER_FILENAME).is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    String::new()
}

fn discover_default_vad_path() -> String {
    let env_val = std::env::var("PUSH2TEXT_VAD_MODEL").ok();
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let data_dir = ProjectDirs::from("org", "push2text", "Push2Text")
        .map(|proj| proj.data_local_dir().to_path_buf());

    discover_vad_path_with(
        env_val.as_deref(),
        appdir.as_deref(),
        exe_dir.as_deref(),
        data_dir.as_deref(),
    )
}

fn discover_vad_path_with(
    env_val: Option<&str>,
    appdir: Option<&Path>,
    exe_dir: Option<&Path>,
    data_dir: Option<&Path>,
) -> String {
    if let Some(val) = env_val {
        let trimmed = val.trim();
        if !trimmed.is_empty() && Path::new(trimmed).is_file() {
            return trimmed.to_string();
        }
    }

    let mut candidates = Vec::new();
    if let Some(root) = appdir {
        candidates.push(root.join("usr/share/push2text/models/vad/silero_vad.onnx"));
        candidates.push(root.join("usr/lib/push2text/models/vad/silero_vad.onnx"));
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("models/vad/silero_vad.onnx"));
        candidates.push(dir.join("resources/models/vad/silero_vad.onnx"));
        candidates.push(dir.join("../share/push2text/models/vad/silero_vad.onnx"));
        candidates.push(dir.join("../lib/push2text/models/vad/silero_vad.onnx"));
        candidates.push(dir.join("../Resources/models/vad/silero_vad.onnx"));
    }
    if let Some(data) = data_dir {
        candidates.push(data.join("models/vad/silero_vad.onnx"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/share/push2text/models/vad/silero_vad.onnx"));
        candidates.push(PathBuf::from("/usr/lib/push2text/models/vad/silero_vad.onnx"));
    }

    for candidate in candidates {
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    String::new()
}

#[cfg(target_os = "windows")]
const ORT_LIB_NAME: &str = "onnxruntime.dll";
#[cfg(target_os = "macos")]
const ORT_LIB_NAME: &str = "libonnxruntime.dylib";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const ORT_LIB_NAME: &str = "libonnxruntime.so";

fn discover_default_ort_path() -> String {
    let env_val = std::env::var("ORT_DYLIB_PATH").ok();
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let data_dir = ProjectDirs::from("org", "push2text", "Push2Text")
        .map(|proj| proj.data_local_dir().to_path_buf());

    discover_ort_path_with(
        env_val.as_deref(),
        appdir.as_deref(),
        exe_dir.as_deref(),
        data_dir.as_deref(),
        ORT_LIB_NAME,
    )
}

fn discover_ort_path_with(
    env_val: Option<&str>,
    appdir: Option<&Path>,
    exe_dir: Option<&Path>,
    data_dir: Option<&Path>,
    ort_lib_name: &str,
) -> String {
    if let Some(val) = env_val {
        let trimmed = val.trim();
        if !trimmed.is_empty() && Path::new(trimmed).is_file() {
            return trimmed.to_string();
        }
    }

    let mut candidates = Vec::new();
    if let Some(root) = appdir {
        candidates.push(root.join("usr/lib/push2text").join(ort_lib_name));
        candidates.push(root.join("usr/lib").join(ort_lib_name));
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join(ort_lib_name));
        candidates.push(dir.join("resources").join(ort_lib_name));
        candidates.push(dir.join("../lib/push2text").join(ort_lib_name));
        candidates.push(dir.join("../lib").join(ort_lib_name));
        candidates.push(dir.join("../Frameworks").join(ort_lib_name));
        candidates.push(dir.join("../Resources").join(ort_lib_name));
    }
    if let Some(data) = data_dir {
        candidates.push(data.join(ort_lib_name));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/lib/push2text").join(ort_lib_name));
        candidates.push(PathBuf::from("/usr/local/lib").join(ort_lib_name));
        candidates.push(PathBuf::from("/usr/lib").join(ort_lib_name));
    }

    for candidate in candidates {
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn discovers_appimage_and_relative_bundle_assets() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("push2text-appdir-test-{nanos}"));
        let exe_dir = root.join("usr/bin");
        let asr_dir = root.join("usr/share/push2text/models/asr");
        let vad_dir = root.join("usr/share/push2text/models/vad");
        let ort_dir = root.join("usr/lib/push2text");

        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&asr_dir).unwrap();
        fs::create_dir_all(&vad_dir).unwrap();
        fs::create_dir_all(&ort_dir).unwrap();

        let model_encoder = asr_dir.join(GIGAAM_DEV_ENCODER_FILENAME);
        let vad_onnx = vad_dir.join("silero_vad.onnx");
        let ort_so = ort_dir.join("libonnxruntime.so");
        fs::write(&model_encoder, b"dummy-asr").unwrap();
        fs::write(&vad_onnx, b"dummy-vad").unwrap();
        fs::write(&ort_so, b"dummy-ort").unwrap();

        // 1. Resolution via APPDIR
        assert_eq!(
            fs::canonicalize(discover_model_dir_with(None, Some(&root), None, None)).unwrap(),
            fs::canonicalize(&asr_dir).unwrap()
        );
        assert_eq!(
            fs::canonicalize(discover_vad_path_with(None, Some(&root), None, None)).unwrap(),
            fs::canonicalize(&vad_onnx).unwrap()
        );
        assert_eq!(
            fs::canonicalize(discover_ort_path_with(
                None,
                Some(&root),
                None,
                None,
                "libonnxruntime.so"
            ))
            .unwrap(),
            fs::canonicalize(&ort_so).unwrap()
        );

        // 2. Resolution relative to exe_dir (usr/bin -> ../share & ../lib)
        let resolved_asr = discover_model_dir_with(None, None, Some(&exe_dir), None);
        assert_eq!(fs::canonicalize(resolved_asr).unwrap(), fs::canonicalize(&asr_dir).unwrap());

        let resolved_vad = discover_vad_path_with(None, None, Some(&exe_dir), None);
        assert_eq!(fs::canonicalize(resolved_vad).unwrap(), fs::canonicalize(&vad_onnx).unwrap());

        let resolved_ort =
            discover_ort_path_with(None, None, Some(&exe_dir), None, "libonnxruntime.so");
        assert_eq!(fs::canonicalize(resolved_ort).unwrap(), fs::canonicalize(&ort_so).unwrap());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discovers_macos_and_windows_bundle_assets() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("push2text-multi-os-test-{nanos}"));

        // macOS .app layout
        let mac_exe = root.join("Push2Text.app/Contents/MacOS");
        let mac_asr = root.join("Push2Text.app/Contents/Resources/models/asr");
        let mac_vad = root.join("Push2Text.app/Contents/Resources/models/vad");
        let mac_fw = root.join("Push2Text.app/Contents/Frameworks");
        fs::create_dir_all(&mac_exe).unwrap();
        fs::create_dir_all(&mac_asr).unwrap();
        fs::create_dir_all(&mac_vad).unwrap();
        fs::create_dir_all(&mac_fw).unwrap();
        fs::write(mac_asr.join(GIGAAM_DEV_ENCODER_FILENAME), b"mac-asr").unwrap();
        fs::write(mac_vad.join("silero_vad.onnx"), b"mac-vad").unwrap();
        fs::write(mac_fw.join("libonnxruntime.dylib"), b"mac-ort").unwrap();

        assert_eq!(
            fs::canonicalize(discover_model_dir_with(None, None, Some(&mac_exe), None)).unwrap(),
            fs::canonicalize(&mac_asr).unwrap()
        );
        assert_eq!(
            fs::canonicalize(discover_vad_path_with(None, None, Some(&mac_exe), None)).unwrap(),
            fs::canonicalize(mac_vad.join("silero_vad.onnx")).unwrap()
        );
        assert_eq!(
            fs::canonicalize(discover_ort_path_with(
                None,
                None,
                Some(&mac_exe),
                None,
                "libonnxruntime.dylib"
            ))
            .unwrap(),
            fs::canonicalize(mac_fw.join("libonnxruntime.dylib")).unwrap()
        );

        // Windows portable / installed layout
        let win_exe = root.join("win-app");
        let win_asr = win_exe.join("resources/models/asr");
        let win_vad = win_exe.join("resources/models/vad");
        let win_res = win_exe.join("resources");
        fs::create_dir_all(&win_asr).unwrap();
        fs::create_dir_all(&win_vad).unwrap();
        fs::write(win_asr.join(GIGAAM_DEV_ENCODER_FILENAME), b"win-asr").unwrap();
        fs::write(win_vad.join("silero_vad.onnx"), b"win-vad").unwrap();
        fs::write(win_res.join("onnxruntime.dll"), b"win-ort").unwrap();

        assert_eq!(
            fs::canonicalize(discover_model_dir_with(None, None, Some(&win_exe), None)).unwrap(),
            fs::canonicalize(&win_asr).unwrap()
        );
        assert_eq!(
            fs::canonicalize(discover_vad_path_with(None, None, Some(&win_exe), None)).unwrap(),
            fs::canonicalize(win_vad.join("silero_vad.onnx")).unwrap()
        );
        assert_eq!(
            fs::canonicalize(discover_ort_path_with(
                None,
                None,
                Some(&win_exe),
                None,
                "onnxruntime.dll"
            ))
            .unwrap(),
            fs::canonicalize(win_res.join("onnxruntime.dll")).unwrap()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn settings_defaults_and_legacy_deserialization_are_safe() {
        let def = AppSettings::default();
        assert!(!def.save_history);
        assert_eq!(def.language, "auto");
        assert!(def.hide_from_taskbar);

        let legacy_json = r#"{
            "shortcut": "F9",
            "replacements": [
                { "pattern": "гигаам", "replacement": "GigaAM", "case_sensitive": false }
            ]
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.shortcut, "F9");
        assert_eq!(parsed.language, "auto");
        assert!(parsed.hide_from_taskbar);
        assert!(!parsed.save_history);
        assert_eq!(parsed.replacements.len(), 1);
        assert!(!parsed.replacements[0].strip_trailing_period);
    }
}
