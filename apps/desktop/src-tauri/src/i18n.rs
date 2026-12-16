//! Backend UI language detection (`auto` | `ru` | `en`) and localized tray/diagnostic strings.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiLang {
    Ru,
    En,
}

impl UiLang {
    pub fn as_code(self) -> &'static str {
        match self {
            UiLang::Ru => "ru",
            UiLang::En => "en",
        }
    }
}

/// Infer UI language from an OS locale identifier (e.g., `"ru_RU.UTF-8"` or `"ru-RU"`).
pub fn lang_from_locale_str(locale: &str) -> UiLang {
    let normalized = locale.trim().to_ascii_lowercase();
    if normalized == "ru"
        || normalized.starts_with("ru_")
        || normalized.starts_with("ru-")
    {
        UiLang::Ru
    } else {
        UiLang::En
    }
}

/// Detect UI language from the host OS locale, defaulting to English when unknown.
pub fn detect_os_lang() -> UiLang {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
        }
        let mut buf = [0u16; 85];
        // SAFETY: `buf` is a stack-allocated UTF-16 buffer of length 85 (`LOCALE_NAME_MAX_LENGTH`).
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            let locale = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
            return lang_from_locale_str(&locale);
        }
        UiLang::En
    }

    #[cfg(not(target_os = "windows"))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let trimmed = val.trim();
                if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("C") && !trimmed.eq_ignore_ascii_case("POSIX") {
                    return lang_from_locale_str(trimmed);
                }
            }
        }
        UiLang::En
    }
}

/// Resolve user language setting (`"auto"` | `"ru"` | `"en"`) into a concrete `UiLang`.
pub fn resolve_lang(setting: &str) -> UiLang {
    let trimmed = setting.trim();
    if trimmed.eq_ignore_ascii_case("ru") {
        UiLang::Ru
    } else if trimmed.eq_ignore_ascii_case("en") {
        UiLang::En
    } else {
        detect_os_lang()
    }
}

pub struct TrayStrings {
    pub show: &'static str,
    pub pause: &'static str,
    pub help: &'static str,
    pub about: &'static str,
    pub quit: &'static str,
    pub tooltip: &'static str,
}

pub fn tray_pause_label(lang: UiLang, paused: bool) -> &'static str {
    match (lang, paused) {
        (UiLang::Ru, false) => "Пауза диктовки",
        (UiLang::Ru, true) => "Возобновить диктовку (на паузе)",
        (UiLang::En, false) => "Pause Dictation",
        (UiLang::En, true) => "Resume Dictation (Paused)",
    }
}

pub fn tray_strings(lang: UiLang) -> TrayStrings {
    match lang {
        UiLang::Ru => TrayStrings {
            show: "Открыть Push2Text",
            pause: tray_pause_label(UiLang::Ru, false),
            help: "Помощь и диагностика",
            about: "О проекте",
            quit: "Выход",
            tooltip: "Push2Text — офлайн-диктовка",
        },
        UiLang::En => TrayStrings {
            show: "Open Push2Text",
            pause: tray_pause_label(UiLang::En, false),
            help: "Help & Diagnostics",
            about: "About",
            quit: "Quit",
            tooltip: "Push2Text — offline dictation",
        },
    }
}

pub fn err_model_dir_missing(lang: UiLang) -> String {
    match lang {
        UiLang::Ru => {
            "Не указана папка с моделью GigaAM-Dev (GigaAM-Dev-Q8_0.gguf)".to_string()
        }
        UiLang::En => {
            "GigaAM-Dev model folder (GigaAM-Dev-Q8_0.gguf) is not configured".to_string()
        }
    }
}

pub fn err_asr_not_loaded(lang: UiLang) -> String {
    match lang {
        UiLang::Ru => "Модель ASR не загружена — проверьте путь в Настройках".to_string(),
        UiLang::En => "ASR model is not loaded — check the path in Settings".to_string(),
    }
}

pub fn err_empty_audio(lang: UiLang) -> String {
    match lang {
        UiLang::Ru => "Аудиозапись пуста — проверьте выбранный микрофон в Настройках".to_string(),
        UiLang::En => "Recorded audio is empty — check the selected microphone in Settings".to_string(),
    }
}

pub fn err_recording_already_active(lang: UiLang) -> String {
    match lang {
        UiLang::Ru => "Запись уже идёт".to_string(),
        UiLang::En => "Recording is already in progress".to_string(),
    }
}

pub fn err_recording_not_active(lang: UiLang) -> String {
    match lang {
        UiLang::Ru => "Запись не активна".to_string(),
        UiLang::En => "Recording is not active".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_explicit_language_settings() {
        assert_eq!(resolve_lang("ru"), UiLang::Ru);
        assert_eq!(resolve_lang("RU"), UiLang::Ru);
        assert_eq!(resolve_lang("en"), UiLang::En);
        assert_eq!(resolve_lang("EN"), UiLang::En);
    }

    #[test]
    fn parses_locale_strings_cleanly() {
        assert_eq!(lang_from_locale_str("ru_RU.UTF-8"), UiLang::Ru);
        assert_eq!(lang_from_locale_str("ru-RU"), UiLang::Ru);
        assert_eq!(lang_from_locale_str("ru"), UiLang::Ru);
        assert_eq!(lang_from_locale_str("en_US.UTF-8"), UiLang::En);
        assert_eq!(lang_from_locale_str("de-DE"), UiLang::En);
        assert_eq!(lang_from_locale_str(""), UiLang::En);
    }
}
