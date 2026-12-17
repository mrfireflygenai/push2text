**English** | [Русский](README.ru.md)

# Push2Text

**100% offline, zero-network, CPU-only cross-platform voice-to-text dictation (English & Russian) powered by GigaAM-Dev (ONNX RNN-T via ONNX Runtime) and Silero VAD — combines GigaAM-Dev accuracy with fast ONNX Runtime CPU inference on any ordinary office or budget PC, with no GPU, no Python/ffmpeg, and no internet access.**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## Download (`v0.3.1`)

All-in-one offline installers (GigaAM-Dev ONNX RNN-T model + Silero VAD + ONNX Runtime included, verified by `SHA256SUMS.txt`) are published on **[GitHub Releases](https://github.com/mrfireflygenai/push2text/releases/latest)**:

* **Windows (x64):** `.exe` (NSIS) & `.msi`
* **Linux (amd64):** `.deb` & `.AppImage`
* **Arch Linux (x86_64):** `.pkg.tar.zst` (prebuilt, install with `sudo pacman -U`)
* **macOS (Apple Silicon):** `.dmg`

## Key Features

* **Runs Anywhere (CPU-Only + Zero-Network):** Works on ordinary office, school, clinic, and public-sector PCs without a discrete GPU or CUDA drivers, as well as in air-gapped networks and behind strict corporate firewalls. Single self-contained installer — no Python, `ffmpeg`, or post-install downloads.
* **100% Private & Zero-Network:** Zero telemetry, zero cloud APIs, and zero outbound requests. Production builds strictly ban HTTP/TLS crates via [`deny.toml`](deny.toml), Tauri enforces `connect-src 'none'`, and Linux users can apply the included [`AppArmor` profile](packaging/linux/apparmor-push2text) (`deny network`).
* **Bilingual Russian & English in One Model:** Desktop builds are powered by the fine-tuned **GigaAM-Dev** model by **alesha-pro** (not the stock GigaAM-v4), packaged as ONNX RNN-T (`encoder.int8.onnx` + `decoder.onnx` + `joint.onnx` via ONNX Runtime, CPU-only) with native punctuation, capitalization, and mixed Russian/English code-switching. Mobile keyboards keep the legacy ONNX CTC path.
* **Smart Speech Segmentation:** **Silero VAD (ONNX)** trims leading/trailing silence and splits long dictations at natural pauses.
* **Clipboard-Safe Injection (Text & Images):** Works in **Push-to-Talk** and **Toggle** modes across Windows, macOS, and Linux (X11 + Wayland). Preserves and restores both **text and images (up to 32 MB)** in the clipboard, and excludes temporary dictation pastes from Windows `Win+V` clipboard history.
* **Tray-Only & Silent Autostart:** Hides from the taskbar by default (configurable in Settings), supports silent `--minimized` system startup directly into the tray, and shows a non-focus-stealing floating RMS overlay.
* **Smart Auto-Replace & Privacy-First History:** Built-in replacement rules automatically strip the trailing period on whole-utterance matches (plus per-rule option for sentence endings). Local history (`0600`) is **disabled by default**.
* **Bilingual Interface:** Full **English** and **Russian** UI, tray menu, and diagnostics (`Auto` detects your OS locale).
* **Pinned & Verified Models:** Desktop downloads the GigaAM-Dev RNN-T ONNX bundle (`encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, `vocab.txt`, `config.json`; MIT, `Valeriy-P/gigaam-dev-onnx`, converted from the fine-tuned Dev decoder/joint weights) from Hugging Face at a pinned revision with mandatory strict SHA-256 verification for every file, plus `silero_vad.onnx` from `snakers4/silero-vad` (MIT), via [`scripts/export_models.py`](scripts/export_models.py). Mobile ONNX exports from `ai-sage/GigaAM-v4` remain available via `--onnx-for-mobile`.

## Model & CPU Performance (GigaAM-Dev ONNX RNN-T)

* **Fine-tuned model, not stock:** Desktop builds use **GigaAM-Dev by alesha-pro** ([`alesha-pro/GigaAM-Dev-GGUF`](https://huggingface.co/alesha-pro/GigaAM-Dev-GGUF), MIT), a fine-tune of the GigaAM-v4 E2E RNN-T head. Its strengths are **IT/AI terminology in Latin script** (`Claude Code`, `GitHub Actions`, `vLLM`, `VLM`, `Docker`, `Kotlin`, `GPU`, etc.), mixed Russian/English speech in one model, native punctuation and capitalization, and clean everyday Russian — with **no hotword dictionaries, post-processing hacks, cloud APIs, or subscriptions**.
* **ONNX format via ONNX Runtime:** The model runs as **ONNX RNN-T** (`encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, `vocab.txt`, `config.json`) on CPU through ONNX Runtime, with a greedy RNN-T decoder and an INT8 encoder. The ONNX bundle is built from the original GigaAM-v4 PyTorch encoder plus the **fine-tuned decoder/joint tensors extracted from alesha-pro’s `GigaAM-Dev-Q8_0.gguf`** ([`Valeriy-P/gigaam-dev-onnx`](https://huggingface.co/Valeriy-P/gigaam-dev-onnx), MIT); it is the Dev model, not stock GigaAM-v4.
* **Maximum CPU speed on ordinary and older PCs:** **~30–40x realtime** on typical office CPUs and higher on short utterances — e.g. 12.4 s of speech recognized in **354 ms (35.1x)** on Windows, **37–42x** on the Linux test machine — with **no GPU, no Python, no ffmpeg, no internet, and no AVX-512 requirement**. This makes it practical for budget organizations (schools, clinics, public-sector offices) and large fleets of aging office PCs.
* **Pinned & verified provenance:** All five files are fetched from Hugging Face at a pinned revision with mandatory strict SHA-256 verification at download, startup, and diagnostics; every ONNX graph passes `validate_onnx_model` (rejecting external-data path traversal) before loading.

## Repository Structure

```text
push2text/
├── crates/
│   ├── asr-core/        # ASR core: GigaAM-Dev ONNX RNN-T (desktop) + ONNX Silero VAD & mobile CTC path, optional GGUF feature, auto-replace
│   ├── asr-ffi/         # UniFFI bindings over asr-core for Android Kotlin & iOS Swift
│   └── platform/        # OS adapters: PipeWire/CPAL, X11/Wayland/Win32/macOS hotkeys, clipboard & paste, autostart
├── apps/
│   ├── desktop/         # Tauri v2 + React 19 + TypeScript + Tailwind v4 + local IPC (--toggle / --minimized)
│   ├── mobile-android/  # Push2Text Keyboard (Android InputMethodService, Kotlin, zero INTERNET permission)
│   └── mobile-ios/      # Push2Text Keyboard (iOS Keyboard Extension + SwiftPM Push2TextCore, RequestsOpenAccess=false)
├── packaging/
│   ├── linux/           # AppArmor confinement profile (deny network)
│   └── arch/            # Arch Linux / AUR package files (PKGBUILD, .SRCINFO, desktop entry)
├── scripts/             # Clean-room model export & Windows/Linux/macOS bundle scripts
├── docs/                # Product specification and project state
├── deny.toml            # MIT-compatible license & zero-network crate policy
└── SECURITY.md          # Threat model and privacy guarantees
```

## Platform Notes

* **Windows (10/11, x64):** Self-contained `.exe` (NSIS) and `.msi` installers with bundled GigaAM-Dev ONNX RNN-T models, Silero VAD, and `onnxruntime.dll`. Uses `GetAsyncKeyState`, `SendInput`, WASAPI (`cpal`), and `HKCU\...\Run` (`--minimized`).
* **Linux (X11 & Wayland):** Self-contained `.deb`, `.AppImage`, and Arch `.pkg.tar.zst` bundles with GigaAM-Dev ONNX RNN-T models, Silero VAD, and ONNX Runtime. X11 global hotkeys and `Ctrl+V` / terminal `Ctrl+Shift+V` work out of the box; on Wayland, bind an OS shortcut to `push2text-desktop --toggle` (local `0600` Unix socket `$XDG_RUNTIME_DIR/push2text.sock`) and install `wl-clipboard` + `ydotool` (or `wtype`).
* **macOS (12+):** Self-contained `.dmg` / `.app` with GigaAM-Dev ONNX RNN-T models, Silero VAD, and `libonnxruntime.dylib`. Grant **Microphone** and **Accessibility** permissions in System Settings on first launch.

## Build & Privacy Verification

```bash
# 1. Run Rust workspace, GGUF backend & desktop tests
cargo test --workspace
cargo test -p asr-core --features gguf
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml

# 2. Download pinned GigaAM-Dev ONNX RNN-T + Silero VAD with strict SHA-256 verification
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
