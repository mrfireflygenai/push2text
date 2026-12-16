**English** | [Русский](USER_GUIDE.ru.md)

# Push2Text User Guide

**Push2Text** is a 100% offline, zero-network voice-to-text dictation app supporting both English and Russian with instant clipboard-safe pasting into any active window.

---

## 1. First Launch & Window Behavior

* Launching **Push2Text** normally opens the settings window right away.
* When **“Launch on system startup (silently in tray)”** is enabled, Push2Text starts with `--minimized` directly into the system tray without popping up a window on login.
* Clicking the close button **`×`** hides Push2Text to the system tray so your global dictation hotkey keeps running in the background.
* Clicking the minimize button **`_`**: when **“Minimize to tray (hide from taskbar)”** is enabled, minimizing hides the window into the tray. On Windows, this option also hides the taskbar button even while the Settings window is open.

---

## 2. System Tray & “Pause Dictation”

Click or right-click the **Push2Text** icon in your system tray:

* **Open Push2Text** — restores and focuses the main window (left-click also works directly on Windows).
* **Pause Dictation / Resume Dictation (Paused)** — temporarily disables the dictation hotkey without unloading the speech model from memory. Handy during games, calls, or inside apps that use the same shortcut (`F8`, `RightAlt`, etc.).
* **Help & Diagnostics** — opens the built-in test sandbox, health checks, and offline guide.
* **About** — shows version, MIT license, and clickable GitHub links.
* **Quit** — completely exits Push2Text and unregisters the global hotkey.

---

## 3. Dictation Modes & Languages

* **Push-to-Talk (default):** hold your shortcut, speak, and release — the recognized text is pasted at your cursor immediately.
* **Toggle:** press once to start recording (a non-focus-stealing pill overlay shows live microphone volume), press again to stop and paste.
* **Long dictations:** **Silero VAD** trims silence and automatically splits long speech at natural pauses. For best punctuation, dictate in segments up to 1–2 minutes.
* **English & Russian in one model:** **GigaAM-Dev** natively understands English, Russian, and mixed-language phrases without switching models.

---

## 4. Clipboard Safety (Text & Images)

* When **“Restore clipboard after pasting”** is enabled, Push2Text saves your previous clipboard contents — both **text** and **images / screenshots (up to 32 MB)** — and restores them after pasting.
* On **Windows 10/11**, temporary dictation pastes and restores are excluded from the **`Win+V`** clipboard history.
* **Copy only** copies recognized text to the clipboard without simulating `Ctrl+V` / `Cmd+V`.
* Line breaks (`\n`) are sanitized to spaces by default to prevent accidental command execution in terminals (opt-in via **“Allow line breaks”**).

---

## 5. Auto-Replace & Trailing Periods

In the **Auto-Replace** tab, add rules like `recognized → replacement`:

* **Whole utterance:** `GigaAM-Dev` often adds a period after short phrases. When a rule matches the entire utterance, its trailing period is **stripped automatically**.
* **“Strip trailing period” checkbox:** enable this on a rule when it often appears at the end of a longer sentence and you don't want a trailing period (for example, emails, commands, or URLs).

---

## 6. Interface Language & Privacy

* Change **Interface Language** in **Settings** (`Auto (OS locale)`, `Русский`, or `English`). The UI, tray menu, overlay, and diagnostics update together on Save.
* **Zero network:** Push2Text has no network crates and enforces `connect-src 'none'`. Local dictation history (`0600`) is **disabled by default** and can be toggled on the **History** tab.

---

## 7. Troubleshooting

1. Open **Help & Diagnostics** and test your mic/model in the **Interactive Sandbox** without pasting into other apps.
2. Check **Self-Diagnostics (Health Check)** for mic status, `GigaAM-Dev` / `Silero VAD` integrity, hotkeys, and Linux Wayland tools (`wl-clipboard` + `ydotool`/`wtype`).
3. Use **Copy Diagnostic Report** when filing a GitHub Issue — it contains only OS metadata, timings, and check statuses, strictly **excluding** dictated text and personal paths.
