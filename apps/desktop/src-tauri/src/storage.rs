//! Local `0600` JSON persistence for Push2Text settings and dictation history.

use std::fs;
use std::path::{Path, PathBuf};

use asr_core::ReplacementRule;
use directories::ProjectDirs;
use platform::{HotkeyMode, PasteOptions};
use serde::{Deserialize, Serialize};

const MAX_HISTORY_ENTRIES: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplacementRuleDto {
    pub pattern: String,
    pub replacement: String,
    pub case_sensitive: bool,
}

impl From<&ReplacementRuleDto> for ReplacementRule {
    fn from(dto: &ReplacementRuleDto) -> Self {
        Self {
            pattern: dto.pattern.clone(),
            replacement: dto.replacement.clone(),
            case_sensitive: dto.case_sensitive,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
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
    pub save_history: bool,
    pub model_dir: String,
    pub vad_model_path: String,
    pub ort_dylib_path: String,
    pub replacements: Vec<ReplacementRuleDto>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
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
            save_history: true,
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
        && Path::new(settings.model_dir.trim()).join("model.onnx").is_file();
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
    if let Ok(val) = std::env::var("PUSH2TEXT_MODEL_DIR") {
        let p = PathBuf::from(&val);
        if p.join("model.onnx").is_file() {
            return val;
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("models/asr"));
            candidates.push(dir.join("resources/models/asr"));
        }
    }
    if let Some(proj) = ProjectDirs::from("org", "push2text", "Push2Text") {
        candidates.push(proj.data_local_dir().join("models/asr"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/share/push2text/models/asr"));
        candidates.push(PathBuf::from("/usr/lib/push2text/models/asr"));
    }
    for candidate in candidates {
        if candidate.join("model.onnx").is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    String::new()
}

fn discover_default_vad_path() -> String {
    if let Ok(val) = std::env::var("PUSH2TEXT_VAD_MODEL") {
        let p = PathBuf::from(&val);
        if p.is_file() {
            return val;
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("models/vad/silero_vad.onnx"));
            candidates.push(dir.join("resources/models/vad/silero_vad.onnx"));
        }
    }
    if let Some(proj) = ProjectDirs::from("org", "push2text", "Push2Text") {
        candidates.push(proj.data_local_dir().join("models/vad/silero_vad.onnx"));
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

fn discover_default_ort_path() -> String {
    if let Ok(val) = std::env::var("ORT_DYLIB_PATH") {
        let p = PathBuf::from(&val);
        if p.is_file() {
            return val;
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("libonnxruntime.so"));
        }
    }
    if let Some(proj) = ProjectDirs::from("org", "push2text", "Push2Text") {
        candidates.push(proj.data_local_dir().join("libonnxruntime.so"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/lib/push2text/libonnxruntime.so"));
        candidates.push(PathBuf::from("/usr/local/lib/libonnxruntime.so"));
        candidates.push(PathBuf::from("/usr/lib/libonnxruntime.so"));
    }
    for candidate in candidates {
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    String::new()
}
