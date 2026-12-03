**English** | [Русский](README.ru.md)

# Push2Text

**100% offline, zero-network cross-platform voice-to-text dictation (English & Russian) powered by GigaAM-v4 and ONNX Runtime (CPU).**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## Key Features

* **100% Private & Zero-Network:** Zero telemetry, zero cloud APIs, and zero outbound requests. Production builds strictly ban HTTP/TLS crates via [`deny.toml`](deny.toml), Tauri enforces `connect-src 'none'`, and Linux users can apply the included [`AppArmor` profile](packaging/linux/apparmor-push2text) (`deny network`).
* **Bilingual Russian & English in One Model:** Powered by **GigaAM-v4** (INT8 ONNX, ~60 ms per 4 s of speech on CPU) with native punctuation, capitalization, and mixed Russian/English code-switching — no model switching required and no GPU needed.
* **Smart Speech Segmentation:** **Silero VAD (ONNX)** trims leading/trailing silence and splits long dictations at natural pauses.
* **Clipboard-Safe Injection (Text & Images):** Works in **Push-to-Talk** and **Toggle** modes across Windows, macOS, and Linux (X11 + Wayland). Preserves and restores both **text and images (up to 32 MB)** in the clipboard, and excludes temporary dictation pastes from Windows `Win+V` clipboard history.
* **Tray-Only & Silent Autostart:** Hides from the taskbar by default (configurable in Settings), supports silent `--minimized` system startup directly into the tray, and shows a non-focus-stealing floating RMS overlay.
* **Smart Auto-Replace & Privacy-First History:** Built-in replacement rules automatically strip the trailing period on whole-utterance matches (plus per-rule option for sentence endings). Local history (`0600`) is **disabled by default**.
* **Bilingual Interface:** Full **English** and **Russian** UI, tray menu, and diagnostics (`Auto` detects your OS locale).
* **Clean-Room Models:** Reproducibly exported from upstream MIT repositories (`ai-sage/GigaAM-v4` and `snakers4/silero-vad`) via [`scripts/export_models.py`](scripts/export_models.py).

## Repository Structure

```text
push2text/
├── crates/
│   ├── asr-core/        # ASR core: ONNX Runtime (GigaAM-v4 + Silero VAD), HTK Mel, CTC, auto-replace
│   └── platform/        # OS adapters: PipeWire/CPAL, X11/Wayland/Win32/macOS hotkeys, clipboard & paste, autostart
├── apps/
│   └── desktop/         # Tauri v2 + React 19 + TypeScript + Tailwind v4 + local IPC (--toggle / --minimized)
├── packaging/
│   └── linux/           # AppArmor confinement profile (deny network)
├── scripts/             # Clean-room model export & Windows/Linux/macOS bundle scripts
├── docs/                # Product specification and project state
├── deny.toml            # MIT-compatible license & zero-network crate policy
└── SECURITY.md          # Threat model and privacy guarantees
```

## Platform Notes

* **Windows (10/11, x64):** Self-contained `.exe` (NSIS) and `.msi` installers with bundled models and `onnxruntime.dll`. Uses `GetAsyncKeyState`, `SendInput`, WASAPI (`cpal`), and `HKCU\...\Run` (`--minimized`).
* **Linux (X11 & Wayland):** Self-contained `.deb` and `.AppImage` bundles. X11 global hotkeys and `Ctrl+V` / terminal `Ctrl+Shift+V` work out of the box; on Wayland, bind an OS shortcut to `push2text-desktop --toggle` (local `0600` Unix socket `$XDG_RUNTIME_DIR/push2text.sock`) and install `wl-clipboard` + `ydotool` (or `wtype`).
* **macOS (12+):** Self-contained `.dmg` / `.app`. Grant **Microphone** and **Accessibility** permissions in System Settings on first launch.

## Build & Privacy Verification

```bash
# 1. Run Rust workspace & desktop tests
cargo test --workspace
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml

# 2. Clean-room export & SHA-256 verification (GigaAM-v4 + Silero VAD)
python3 scripts/export_models.py --output-dir ./models

# 3. Build self-contained Linux packages (.deb and .AppImage)
./scripts/package_linux.sh

# 4. Optional strict AppArmor confinement (blocks all IP networking at kernel level)
sudo install -Dm644 packaging/linux/apparmor-push2text /etc/apparmor.d/usr.bin.push2text-desktop
sudo apparmor_parser -r /etc/apparmor.d/usr.bin.push2text-desktop

# 5. Independent zero-network audit
strace -f -e trace=network push2text-desktop
```

More details: [docs/USER_GUIDE.md](docs/USER_GUIDE.md) ([Русский](docs/USER_GUIDE.ru.md)), [docs/PROJECT_STATE.md](docs/PROJECT_STATE.md), [docs/PRODUCT_SPEC.md](docs/PRODUCT_SPEC.md), and [scripts/README.md](scripts/README.md).

## Feedback & Feature Requests

* **Feature ideas & Q&A:** [GitHub Discussions](https://github.com/mrfireflygenai/push2text/discussions)
* **Bug reports:** [GitHub Issues](https://github.com/mrfireflygenai/push2text/issues)

## Author & Support

Created by **mrfireflygenai**. Push2Text is free and open-source under the MIT License.  
If you find Push2Text useful, starring the repository on GitHub and sharing feedback helps a lot!

## License

**Push2Text** source code is licensed under the [MIT License](LICENSE).  
Third-party components and models are listed in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
