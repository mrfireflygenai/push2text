export type UiLang = "ru" | "en";

export function normalizeUiLang(raw: string | undefined | null): UiLang {
  return raw?.trim().toLowerCase() === "ru" ? "ru" : "en";
}

export const TRANSLATIONS = {
  ru: {
    app: {
      subtitle: "100% офлайн-диктовка (RU + EN) · GigaAM-Dev (ONNX RNN-T, CPU) · Ноль сетевых запросов",
      networkIsolated: "Сетевая изоляция активна",
      close: "Закрыть",
      loadingSettings: "Загрузка параметров…",
      settingsSaved: "Настройки сохранены и применены",
      tabs: {
        settings: "Настройки",
        history: "История",
        replacements: "Автозамены",
        help: "Помощь и диагностика",
        about: "О проекте",
      },
    },
    overlay: {
      recording: "Запись",
      processing: "Распознавание…",
    },
    settings: {
      controlsTitle: "Управление диктовкой",
      shortcutLabel: "Горячая клавиша (комбинация)",
      shortcutPlaceholder: "RightAlt или Ctrl+Space",
      triggerModeLabel: "Режим триггера",
      modePtt: "Push-to-Talk (удерживать клавишу)",
      modeToggle: "Toggle (нажал — старт, нажал — стоп)",
      audioCpuTitle: "Аудио и процессор",
      refreshDevices: "Обновить список",
      microphoneLabel: "Микрофон",
      systemDefault: "По умолчанию в системе",
      defaultSuffix: "(по умолчанию)",
      cpuThreadsLabel: "Потоки CPU (0 = автоматически)",
      behaviorTitle: "Вставка текста, интерфейс и трей",
      languageLabel: "Язык интерфейса",
      langAuto: "Авто (как в системе)",
      langRu: "Русский",
      langEn: "English",
      restoreClipboard: "Восстанавливать буфер обмена после вставки",
      restoreClipboardHint: "(текст и картинки до 32 МБ; без засорения Win+V)",
      copyOnly: "Только копировать (без Ctrl+V)",
      playSounds: "Звуковые сигналы старт / стоп",
      autostart: "Запускать вместе с системой (сразу в трей)",
      hideFromTaskbar: "Сворачивать в трей (скрывать с панели задач)",
      hideFromTaskbarHint:
        "(при сворачивании и автозапуске приложение работает в трее; на Windows также скрывает значок внизу)",
      appendTrailingSpace: "Добавлять пробел в конце фразы",
      appendTrailingSpaceHint: "(в терминалах и при «Только копировать» не добавляется)",
      allowMultiline: "Разрешить переносы строк (\\n) при вставке",
      allowMultilineHint: "(включите осторожно: в терминале \\n запускает команду)",
      modelsTitle: "Локальные файлы моделей (100% офлайн)",
      modelDirLabel:
        "Папка модели GigaAM-Dev (RU + EN в одной модели: encoder.int8.onnx, decoder.onnx, joint.onnx)",
      vadPathLabel: "Файл Silero VAD (silero_vad.onnx, опционально)",
      ortPathLabel: "Библиотека ONNX Runtime (если не рядом с бинарником)",
      ortPlaceholder: "Оставьте пустым для автопоиска или укажите путь к библиотеке",
      saving: "Сохранение…",
      saveBtn: "Сохранить и применить",
    },
    history: {
      saveHistoryLabel:
        "Сохранять локальную историю (отключено по умолчанию, файл с правами 0600)",
      clearBtn: "Очистить историю",
      empty: "История диктовок пуста.",
      audioSecSuffix: "с аудио",
      msUnit: "мс",
      copyBtn: "Копировать",
    },
    replacements: {
      addTitle: "Добавить правило автозамены",
      patternPlaceholder: "Распознано (например: гигаам)",
      replacementPlaceholder: "Заменить на (например: GigaAM)",
      caseSensitive: "Учитывать регистр",
      stripPeriod: "Убирать точку в конце",
      addBtn: "Добавить",
      wholePhraseTip:
        "Подсказка: если правило совпало со всей фразой целиком («Гигаам.» → «GigaAM»), конечная точка убирается автоматически. Галочка «Убирать точку в конце» нужна, когда правило стоит в конце длинного предложения.",
      empty: "Правила автозамены не заданы.",
      exactCaseBadge: "(точн. регистр)",
      ignoreCaseBadge: "(без регистра)",
      stripPeriodBadge: "без точки в конце",
      deleteBtn: "Удалить",
    },
    help: {
      quickStartTitle: "Быстрый старт и тестовая песочница",
      currentHotkey: "Текущий хоткей:",
      modeLabel: "режим:",
      modeToggleDesc: "Toggle (нажал старт / нажал стоп)",
      modePttDesc: "Push-to-Talk (удержание)",
      sandboxProcessing: "Распознавание…",
      sandboxStop: "Остановить и распознать",
      sandboxStart: "Надиктуйте пробную фразу",
      sandboxPlaceholder:
        "Здесь появится текст тестовой диктовки без вставки в сторонние окна…",
      statsAudio: "Аудио:",
      statsSec: "с",
      statsFeatures: "Фичи",
      statsInfer: "Инференс",
      statsTotal: "Итого",
      statsMs: "мс",
      longTextTipTitle: "Совет по длинным текстам:",
      longTextTipBody:
        "для максимальной точности пунктуации и минимальной задержки рекомендуем диктовать фрагментами не длиннее 1–2 минут (оптимально по 1–3 предложения за раз). GigaAM-Dev понимает русский и английский в одной модели.",
      guideTitle: "Краткое руководство по функциям",
      guideItems: [
        {
          title: "Системный трей и «Пауза диктовки»",
          body: "Закрытие окна (×) не завершает программу, а прячет её в системный трей. Пункт «Пауза диктовки» в трее временно отключает горячую клавишу (удобно для игр, звонков или редакторов) без выгрузки модели; полное завершение — пункт «Выход».",
        },
        {
          title: "Режимы Push-to-Talk и Toggle",
          body: "В Push-to-Talk запись идёт, пока вы удерживаете клавишу. В Toggle первое нажатие запускает запись, второе останавливает и вставляет текст. Длинную речь Silero VAD сам делит по паузам.",
        },
        {
          title: "Русский и английский в одной модели",
          body: "Модель GigaAM-Dev распознаёт и русский, и английский (включая смешанные фразы) без переключения моделей. Отдельно в Настройках выбирается только язык интерфейса (Авто / Русский / English).",
        },
        {
          title: "Буфер обмена (текст и картинки)",
          body: "Если до диктовки в буфере был текст или изображение (до 32 МБ), Push2Text вернёт их обратно после вставки. На Windows временная вставка не засоряет историю Win+V.",
        },
        {
          title: "Автозамены и точка в конце",
          body: "Если правило совпало со всей фразой целиком («Гигаам.» → «GigaAM»), конечная точка удаляется автоматически. Для замены в конце длинной фразы включите «Убирать точку в конце» в правиле.",
        },
        {
          title: "Приватность и история",
          body: "В программе 0 сетевых модулей и 0 запросов в интернет. Локальная история диктовок (файл с правами 0600) отключена по умолчанию и пишется только при включении во вкладке «История».",
        },
      ],
      osGuideTitle: "Настройка вашей ОС",
      linuxX11:
        "На X11 глобальные хоткеи и авто-вставка (Ctrl+V, в терминалах автоматически Ctrl+Shift+V) работают без дополнительных разрешений.",
      linuxWaylandHotkey:
        "На Wayland назначьте системный глобальный хоткей в настройках композитора (GNOME / KDE / Sway / Hyprland) на команду push2text-desktop --toggle (через локальный Unix-сокет $XDG_RUNTIME_DIR/push2text.sock, без сети).",
      linuxWaylandPaste:
        "Для автовставки на Wayland установите пакеты wl-clipboard (wl-copy / wl-paste) и ydotool (или wtype).",
      linuxPrivacy:
        "Скрытая история и настройки хранятся локально с правами 0600 (только владелец).",
      macosGuide:
        "Разрешите доступ к Микрофону и Универсальному доступу (Accessibility) в Системных настройках macOS для вставки текста.",
      windowsGuide:
        "Проверьте в параметрах конфиденциальности Windows, что приложениям разрешён доступ к микрофону. При включении автозапуска Push2Text стартует сразу в системный трей.",
      diagnosticsTitle: "Самодиагностика (Health Check)",
      recheckBtn: "Перепроверить",
      privacyTitle: "Проверка приватности и лицензии",
      privacyAuditBody:
        "Независимая проверка нулевого трафика на Linux: strace -f -e trace=network push2text-desktop — ни одного исходящего соединения.",
      copyReportBtn: "Скопировать диагностический отчёт",
      reportCopied:
        "Безопасный отчёт скопирован (без текста диктовок и личных путей)",
      hideLicenses: "Скрыть лицензии",
      showLicenses: "Показать THIRD_PARTY_LICENSES.txt",
    },
    about: {
      projectTitle: "О приложении",
      projectSummary:
        "Push2Text — полностью локальная и бесплатная программа для голосовой диктовки на русском и английском языках без облаков и телеметрии.",
      versionLabel: "Версия:",
      licenseLabel: "Лицензия:",
      authorLabel: "Автор:",
      feedbackTitle: "Обратная связь и идеи новых функций",
      feedbackBody:
        "Сообщить об ошибке, предложить новую функцию или проголосовать за идеи можно через GitHub Discussions и Issues.",
      githubBtn: "Репозиторий на GitHub",
      discussionsBtn: "Предложить идею (Discussions)",
      issuesBtn: "Сообщить об ошибке (Issues)",
      telegramBtn: "Telegram-канал",
      supportTitle: "Поддержать автора",
      supportBody:
        "Push2Text полностью бесплатен и открыт (MIT). Вы можете поддержать развитие проекта:",
      boostyBtn: "Поддержать на Boosty",
      supportPending:
        "Ссылка на страницу донатов (Boosty) скоро появится — а пока лучшая поддержка проекта это звезда на GitHub и обратная связь!",
      privacyNote:
        "Само приложение никогда не выходит в сеть. Нажатие кнопок выше лишь открывает страницу в вашем браузере по умолчанию.",
    },
  },
  en: {
    app: {
      subtitle: "100% offline dictation (RU + EN) · GigaAM-Dev (ONNX RNN-T, CPU) · Zero network requests",
      networkIsolated: "Network isolation active",
      close: "Close",
      loadingSettings: "Loading settings…",
      settingsSaved: "Settings saved and applied",
      tabs: {
        settings: "Settings",
        history: "History",
        replacements: "Auto-Replace",
        help: "Help & Diagnostics",
        about: "About",
      },
    },
    overlay: {
      recording: "Recording",
      processing: "Transcribing…",
    },
    settings: {
      controlsTitle: "Dictation Controls",
      shortcutLabel: "Global Shortcut",
      shortcutPlaceholder: "RightAlt or Ctrl+Space",
      triggerModeLabel: "Trigger Mode",
      modePtt: "Push-to-Talk (hold key)",
      modeToggle: "Toggle (press to start, press to stop)",
      audioCpuTitle: "Audio & CPU",
      refreshDevices: "Refresh list",
      microphoneLabel: "Microphone",
      systemDefault: "System Default",
      defaultSuffix: "(default)",
      cpuThreadsLabel: "CPU Threads (0 = automatic)",
      behaviorTitle: "Paste Behavior, UI & System Tray",
      languageLabel: "Interface Language",
      langAuto: "Auto (OS locale)",
      langRu: "Русский",
      langEn: "English",
      restoreClipboard: "Restore clipboard after pasting",
      restoreClipboardHint: "(text & images up to 32 MB; excluded from Windows Win+V)",
      copyOnly: "Copy only (skip Ctrl+V / Cmd+V)",
      playSounds: "Start / stop audio chimes",
      autostart: "Launch on system startup (silently in tray)",
      hideFromTaskbar: "Minimize to tray (hide from taskbar)",
      hideFromTaskbarHint:
        "(hides into the system tray on minimize/autostart; on Windows also hides the taskbar button)",
      appendTrailingSpace: "Append trailing space after dictation",
      appendTrailingSpaceHint: "(disabled in terminals and Copy-only mode)",
      allowMultiline: "Allow line breaks (\\n) when pasting",
      allowMultilineHint: "(use carefully: \\n executes commands inside a terminal)",
      modelsTitle: "Local Model Files (100% Offline)",
      modelDirLabel:
        "GigaAM-Dev model folder (bilingual RU + EN: encoder.int8.onnx, decoder.onnx, joint.onnx)",
      vadPathLabel: "Silero VAD file (silero_vad.onnx, optional)",
      ortPathLabel: "ONNX Runtime library (if not bundled next to executable)",
      ortPlaceholder: "Leave empty for auto-discovery or specify shared library path",
      saving: "Saving…",
      saveBtn: "Save & Apply",
    },
    history: {
      saveHistoryLabel:
        "Save local dictation history (disabled by default, 0600 owner-only file)",
      clearBtn: "Clear History",
      empty: "Dictation history is empty.",
      audioSecSuffix: "s audio",
      msUnit: "ms",
      copyBtn: "Copy",
    },
    replacements: {
      addTitle: "Add Auto-Replace Rule",
      patternPlaceholder: "Recognized text (e.g. gigam)",
      replacementPlaceholder: "Replace with (e.g. GigaAM)",
      caseSensitive: "Case sensitive",
      stripPeriod: "Strip trailing period",
      addBtn: "Add",
      wholePhraseTip:
        "Tip: when a rule matches the entire utterance (e.g. “Gigaam.” → “GigaAM”), the trailing period is stripped automatically. Enable “Strip trailing period” if the replacement appears at the end of a longer sentence.",
      empty: "No replacement rules configured.",
      exactCaseBadge: "(case-sensitive)",
      ignoreCaseBadge: "(case-insensitive)",
      stripPeriodBadge: "strip trailing .",
      deleteBtn: "Delete",
    },
    help: {
      quickStartTitle: "Quick Start & Interactive Sandbox",
      currentHotkey: "Current shortcut:",
      modeLabel: "mode:",
      modeToggleDesc: "Toggle (press start / press stop)",
      modePttDesc: "Push-to-Talk (hold)",
      sandboxProcessing: "Transcribing…",
      sandboxStop: "Stop & Transcribe",
      sandboxStart: "Dictate a test phrase",
      sandboxPlaceholder:
        "Recognized test dictation will appear here without pasting into external apps…",
      statsAudio: "Audio:",
      statsSec: "s",
      statsFeatures: "Features",
      statsInfer: "Inference",
      statsTotal: "Total",
      statsMs: "ms",
      longTextTipTitle: "Tip for long dictations:",
      longTextTipBody:
        "for best punctuation accuracy and lowest latency, dictate in segments up to 1–2 minutes (ideally 1–3 sentences at a time). GigaAM-Dev natively supports both English and Russian in a single model.",
      guideTitle: "Feature Guide",
      guideItems: [
        {
          title: "System Tray & “Pause Dictation”",
          body: "Closing the window (×) hides Push2Text into the system tray instead of exiting. “Pause Dictation” in the tray menu temporarily disables the dictation hotkey (handy during games, calls, or key-heavy apps) without unloading the model. Use “Quit” to exit completely.",
        },
        {
          title: "Push-to-Talk & Toggle Modes",
          body: "In Push-to-Talk, audio is recorded while you hold the shortcut. In Toggle, the first press starts recording and the second press stops and pastes. Long dictations are automatically split on natural pauses via Silero VAD.",
        },
        {
          title: "English & Russian in One Model",
          body: "GigaAM-Dev handles English, Russian, and mixed phrases natively in a single model—no model switching needed. Only the UI language (Auto / Russian / English) is selected in Settings.",
        },
        {
          title: "Clipboard Safety (Text & Images)",
          body: "Text and images (up to 32 MB) in your clipboard are saved before pasting and restored automatically afterward. On Windows, temporary pastes are excluded from Win+V clipboard history.",
        },
        {
          title: "Auto-Replace & Trailing Periods",
          body: "When a rule matches the entire utterance, the trailing period is stripped automatically. Enable “Strip trailing period” on a rule to also drop the final period when it matches at the end of a longer sentence.",
        },
        {
          title: "Privacy & History",
          body: "Push2Text has zero network modules and makes zero outbound connections. Local dictation history (0600 file) is disabled by default and only recorded if you enable it on the History tab.",
        },
      ],
      osGuideTitle: "OS Setup Guide",
      linuxX11:
        "On X11, global hotkeys and auto-paste (Ctrl+V, or Ctrl+Shift+V automatically in terminals) work out of the box.",
      linuxWaylandHotkey:
        "On Wayland, bind a global shortcut in your compositor settings (GNOME / KDE / Sway / Hyprland) to push2text-desktop --toggle (uses local Unix socket $XDG_RUNTIME_DIR/push2text.sock, zero network).",
      linuxWaylandPaste:
        "For auto-paste on Wayland, install wl-clipboard (wl-copy / wl-paste) and ydotool (or wtype).",
      linuxPrivacy:
        "Settings and optional history are stored locally with 0600 owner-only permissions.",
      macosGuide:
        "Grant Microphone and Accessibility permissions in macOS System Settings so Push2Text can record audio and paste text.",
      windowsGuide:
        "Verify in Windows Privacy Settings that desktop apps are allowed to access your microphone. With autostart enabled, Push2Text launches silently into the system tray.",
      diagnosticsTitle: "Self-Diagnostics (Health Check)",
      recheckBtn: "Re-check",
      privacyTitle: "Privacy Audit & Licenses",
      privacyAuditBody:
        "Verify zero network traffic independently on Linux: strace -f -e trace=network push2text-desktop — zero outbound connections.",
      copyReportBtn: "Copy Diagnostic Report",
      reportCopied:
        "Sanitized report copied (excludes dictation text and personal paths)",
      hideLicenses: "Hide Licenses",
      showLicenses: "Show THIRD_PARTY_LICENSES.txt",
    },
    about: {
      projectTitle: "About Push2Text",
      projectSummary:
        "Push2Text is a free, open-source, 100% offline speech-to-text dictation tool supporting both English and Russian with zero cloud APIs or telemetry.",
      versionLabel: "Version:",
      licenseLabel: "License:",
      authorLabel: "Author:",
      feedbackTitle: "Feedback & Feature Requests",
      feedbackBody:
        "Report bugs, suggest new features, or upvote community ideas via GitHub Discussions and Issues.",
      githubBtn: "GitHub Repository",
      discussionsBtn: "Request a Feature (Discussions)",
      issuesBtn: "Report a Bug (Issues)",
      telegramBtn: "Telegram Channel",
      supportTitle: "Support the Author",
      supportBody:
        "Push2Text is completely free and open-source (MIT). You can support ongoing development:",
      boostyBtn: "Support on Boosty",
      supportPending:
        "A donation page link (Boosty) will be added soon — meanwhile, starring the project on GitHub and sharing feedback helps a lot!",
      privacyNote:
        "Push2Text itself never connects to the internet. Clicking any button above simply opens the page in your default browser.",
    },
  },
} as const;
