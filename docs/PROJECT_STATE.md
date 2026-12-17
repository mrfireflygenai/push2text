# Push2Text — Project State & Handoff Guide

**Repository:** `https://github.com/mrfireflygenai/push2text` (branch `main`, MIT License)  
**Purpose:** 100% offline, zero-network cross-platform voice-to-text dictation powered on desktop by **GigaAM-Dev (ONNX RNN-T via ONNX Runtime, CPU-only)** and **Silero VAD (ONNX)**; mobile keyboards keep the **GigaAM-v4 ONNX CTC** path.

---

## 1. Current Status

* **[x] Phase 0:** Clean-room repository, Cargo workspace, Tauri v2 + React 19 + Tailwind v4 skeleton, `LICENSE`, `THIRD_PARTY_LICENSES.txt`, `deny.toml`, `SECURITY.md`.
* **[x] Phase 1:** `crates/asr-core` — `ort 2.0.0-rc.15` (`load-dynamic`, `api-22`, telemetry disabled), exact HTK Log-Mel feature extractor (`320` FFT / `160` hop / `64` mel bands), Silero VAD + pause-aware chunking (`>=220ms` pauses + moving-average fallback + seam deduplication + `120ms` edge padding), greedy CTC decoder, text replacement engine, and ONNX `external_data.location` path-traversal/symlink guard + streaming SHA-256 verification.
* **[x] Phase 2:** Desktop MVP verified on Linux X11 — native PipeWire audio capture (`pw-record --latency=20ms`, `120ms` tail + `SIGINT` flush) and `pw-play` chimes (with `cpal` fallback), X11 passive `grab_key` + `query_keymap` PTT/Toggle hotkeys, `Ctrl+V` / terminal `Ctrl+Shift+V` paste with clipboard restoration and smart trailing space, XDG autostart, non-focus-stealing overlay pill, `0600` settings/history persistence, and offline Help & Sandbox.
* **[x] Phase 3:** Linux Wayland & Hardening — `--toggle` CLI flag + `$XDG_RUNTIME_DIR/push2text.sock` (`0600`, `AF_UNIX`), `wl-copy`/`wl-paste` + `ydotool`/`wtype` paste backend, `packaging/linux/apparmor-push2text` (`deny network`), `scripts/export_models.py`, all-in-one `.deb` & `.AppImage` packaging, GitHub Actions CI (`cargo-deny`, pinned SHAs), and `strace -f -e trace=network` verification (`0` IPv4/IPv6 calls).
* **[x] Phase 4:** Windows & macOS Porting + Cross-Platform Packaging — Win32 `GetAsyncKeyState`, `SendInput`, `HKCU\...\Run` (`CREATE_NO_WINDOW`), CoreGraphics `CGEventSourceKeyState`, `CGEventPost` + `AXIsProcessTrusted()`, macOS LaunchAgent + `Info.plist`, cross-platform icons (`.ico`, `.icns`, PNG), zero-config bundled asset auto-discovery (`APPDIR`, `../share`, `../Resources`, `../Frameworks`, `resources/`), `scripts/package_windows.ps1`, `scripts/package_macos.sh`, 3-OS CI matrix (`ci.yml`), and clean-room all-in-one `release.yml` pipeline.
* **[x] Phase 4.5 (v0.2.0 — Published on GitHub Releases):** Internationalization & UX Polish — clipboard text + image restoration (up to 32 MB, `arboard` `image-data` + Wayland `image/png`) + Windows `Win+V` exclusion (`exclude_from_history`), `RU`/`EN`/`Auto` UI + tray + diagnostics localization (`i18n.rs`, `src/i18n.ts`), tray-only default (`hide_from_taskbar: true`) + silent `--minimized` autostart across Linux/Windows/macOS, privacy-first history (`save_history: false` by default), auto-replacement trailing period stripping (automatic on whole-utterance match + per-rule `strip_trailing_period`), About tab with allowlisted browser links (`links.rs`), bilingual `README.md` / `README.ru.md` + `.github/FUNDING.yml` & `.github/ISSUE_TEMPLATE/`, macOS `AF_UNIX` `SUN_LEN` test fix, redesigned dark-blue vector/SDF icons (`icon.svg`, 32-bit DIB+PNG `icon.ico`, `icon.icns`) and branded Windows NSIS/WiX installer bitmaps (`nsis-header.bmp`, `nsis-sidebar.bmp`, `wix-banner.bmp`, `wix-dialog.bmp`), published at `https://github.com/mrfireflygenai/push2text/releases/tag/v0.2.0` with unified `SHA256SUMS.txt`.
* **[x] Phase 4.6 (v0.3.0 — Desktop GGUF ASR):** Desktop ASR migrated from ONNX to the community fine-tuned `GigaAM-Dev-Q8_0.gguf` (MIT, Q8_0, RU + EN) through `transcribe-cpp 0.6.0`/`ggml` with `default-features = false` (strictly CPU-only, static link, no Metal/CUDA/Vulkan). Added feature-gated `gguf` backend (`crates/asr-core/src/gguf.rs`), pinned SHA-256 enforcement at startup and in CI, Silero VAD kept on ONNX Runtime, desktop model discovery/diagnostics/UI updated to `GigaAM-Dev-Q8_0.gguf`, GGUF+Silero model preparation in `scripts/export_models.py` (mandatory strict SHA-256; `--onnx-for-mobile` retains ONNX export), packaging scripts and release workflow updated to bundle the GGUF instead of ONNX ASR files; published at `https://github.com/mrfireflygenai/push2text/releases/tag/v0.3.0` with Linux/Windows/macOS installers, the Arch Linux `.pkg.tar.zst`, and a unified `SHA256SUMS.txt`.
* **[x] Phase 4.6.1 (v0.3.0 portable CPU fix):** The initial v0.3.0 installers were compiled with `GGML_NATIVE=ON` on AVX-512 CI runners and died with `SIGILL` on consumer CPUs without AVX-512 (e.g. Ryzen 7 5700G). Added `.cargo/config.toml` pinning `TRANSCRIBE_CMAKE_ARGS=-DGGML_NATIVE=OFF` (portable x86-64 tier: SSE4.2/AVX/AVX2/FMA/F16C, AVX-512 off), plus `scripts/check_portable_binary.sh` and a release-workflow guard failing on any EVEX-encoded instruction; v0.3.0 release assets and AUR checksum rebuilt/replaced.
* **[x] Phase 4.6.2 (v0.3.1 — Desktop GigaAM-Dev ONNX RNN-T, quality + speed):** Replaced the GGUF desktop backend with the GigaAM-Dev RNN-T ONNX bundle (`Valeriy-P/gigaam-dev-onnx`, MIT, revision `a7f0ae4fc7f2d062db156ab7d4e5ba96663f8dfe`: `encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, `vocab.txt`, `config.json`) executed through the existing dynamic ONNX Runtime loader with greedy transducer decoding (`crates/asr-core/src/gigaam.rs`). Keeps GigaAM-Dev transcription quality while recovering fast CPU inference: on the reference 11 s English clip ~37–42x realtime vs ~30x GGUF (old 0.2.0 CTC ~52x), with transcribed text matching GGUF exactly. All five files are pinned by strict SHA-256 at download/startup/diagnostics and all three ONNX graphs pass `validate_onnx_model` before `ort` loads them; only the three ONNX graphs are validated for external_data. The optional `gguf` feature/backend (`crates/asr-core/src/gguf.rs`, `transcribe-cpp`) remains source-only and is no longer compiled into desktop builds. Packaging scripts, release workflow, `export_models.py`, UI strings, diagnostics, license/security docs updated for the new bundle; desktop version bumped to 0.3.1, v0.3.0 release/tag left untouched.
* **[x] Phase 5 (Core + Mobile Scaffolds Implemented):** `crates/asr-ffi` (`UniFFI 0.29`, zero network crates, pure-Rust PCM16/sinc resampler/RMS helpers), reproducible `scripts/build_android_ffi.sh` & `scripts/build_ios_ffi.sh`, `apps/mobile-android` (`Push2Text Keyboard` Kotlin `InputMethodService` + `AudioRecord` + JVM tests), and `apps/mobile-ios` (`Push2TextKit` SwiftPM core + `KeyboardViewController` with `RequestsOpenAccess = false` + `MemoryBudgetGuard` Jetsam Host App handoff + XCTests). Verified across 3-OS CI (`crates/asr-ffi` unit tests), `linux-ci` (`scripts/verify_mobile_projects.py`), and `macos-ci` (`swift test --package-path apps/mobile-ios/Push2TextKit`, no physical iPhone required). *(Android APK/NDK CI and Xcode Simulator build pending target SDK jobs.)*

---

## 2. Repository Architecture

```text
push2text/
├── crates/
│   ├── asr-core/
│   │   ├── src/lib.rs         # Public AsrConfig/AsrEngine + GigaamDevConfig/GigaamDevEngine + optional Gguf types, sanitization, chunk seam merge
│   │   ├── src/gigaam.rs      # Desktop GigaAM-Dev ONNX RNN-T ASR engine (ONNX Runtime + greedy transducer decoding)
│   │   ├── src/gguf.rs        # Optional source-only GGUF ASR engine via transcribe.cpp/ggml (feature `gguf`, CPU-only)
│   │   ├── src/engine.rs      # ORT dynamic loader (telemetry=false), legacy ONNX ASR (mobile) + Silero VAD
│   │   ├── src/features.rs    # HTK Log-Mel extractor (16 kHz, 64 mels, n_fft=320, hop=160)
│   │   ├── src/vad.rs         # Silero VAD v5 + pause-aware chunking
│   │   ├── src/vocab.rs       # Greedy CTC decoding preserving leading ASCII spaces
│   │   ├── src/onnx_guard.rs  # Zero-dep protobuf external_data path-traversal guard + SHA-256
│   │   └── examples/          # transcribe_wav.rs (mobile CTC ONNX) + transcribe_gigaam_wav.rs (desktop ONNX RNN-T) + transcribe_gguf_wav.rs (optional GGUF)
│   ├── asr-ffi/
│   │   ├── Cargo.toml         # UniFFI 0.29 cdylib/staticlib + bindgen-cli feature
│   │   ├── uniffi.toml        # org.push2text.ime.ffi (Kotlin) & Push2TextAsrFFI (Swift)
│   │   └── src/               # Push2TextEngine, PCM16/sinc resampler/RMS helpers
│   └── platform/
│       ├── src/lib.rs         # Traits: AudioInput, HotkeyBackend, TextInjector, Autostart
│       ├── src/audio.rs       # Linux PipeWire (pactl/pw-record/pw-play) + cross-platform cpal
│       ├── src/hotkey.rs      # X11 grab+keymap, Wayland --toggle guard, Win32 GetAsyncKeyState, macOS CGEvent
│       ├── src/paste.rs       # arboard + XTest / wl-copy+ydotool+wtype / Win32 SendInput / macOS CGEvent
│       └── src/autostart.rs   # XDG .desktop / Windows HKCU Run / macOS LaunchAgent plist
├── apps/
│   ├── desktop/               # Tauri v2 + React 19 + TypeScript + Tailwind v4 UI + non-focus Overlay
│   │   ├── src/               # React 19 + TypeScript + Tailwind v4 UI + non-focus Overlay
│   │   └── src-tauri/
│   │       ├── Info.plist     # macOS NSMicrophoneUsageDescription
│   │       ├── tauri.conf.json# CSP connect-src 'none', webviewInstallMode: skip, Linux deb metadata, Windows NSIS/WiX images
│   │       ├── icons/         # Clean-room SVG, PNGs, Windows ICO + NSIS/WiX BMPs, macOS ICNS
│   │       └── src/
│   │           ├── main.rs        # Handles CLI flags (--toggle, --version, --help) before GTK/Tauri init
│   │           ├── lib.rs         # Tray menu, silent --minimized startup, window close/minimize-to-tray, Tauri IPC command registry
│   │           ├── i18n.rs        # OS locale detection (auto/ru/en), tray & diagnostic localization
│   │           ├── links.rs       # Project links config & allowlisted external browser launcher
│   │           ├── ipc.rs         # Cross-platform single-instance guard + local IPC (AF_UNIX 0600 on Unix, local named pipe with PIPE_REJECT_REMOTE_CLIENTS on Windows)
│   │           ├── app_state.rs   # Dictation orchestrator + live 50ms RMS overlay stream
│   │           ├── commands.rs    # Settings, history, sandbox, Wayland/macOS/hardware diagnostics, project links
│   │           └── storage.rs     # 0600 persistence + auto-discovery (APPDIR, Resources, Frameworks, $XDG_DATA_HOME)
│   ├── mobile-android/        # Android Kotlin InputMethodService (zero INTERNET permission) + JVM tests
│   └── mobile-ios/            # SwiftPM Push2TextCore + iOS Keyboard Extension (RequestsOpenAccess=false) + Host App handoff
├── packaging/
│   ├── linux/
│   │   └── apparmor-push2text # Strict AppArmor confinement (`deny network inet/inet6/raw/packet`)
│   └── arch/                  # Arch Linux / AUR packaging (PKGBUILD, .SRCINFO, desktop entry)
├── scripts/
│   ├── export_models.py       # Pinned GigaAM-Dev ONNX RNN-T + Silero VAD downloader with strict SHA-256 (mobile ONNX export optional)
│   ├── generate_icons.py      # Deterministic dark-blue SDF icon + ICO/ICNS + NSIS/WiX BMP generator
│   ├── build_android_ffi.sh   # cargo-ndk ARM64 build + Kotlin UniFFI bindgen
│   ├── build_ios_ffi.sh       # iOS staticlib + XCFramework + Swift UniFFI bindgen
│   ├── verify_mobile_projects.py # Static audit for Android/iOS permissions, plists & UniFFI symbols
│   ├── package_linux.sh       # Self-contained .deb & .AppImage builder (--lite optional)
│   ├── package_macos.sh       # Self-contained .dmg & .app builder (--lite optional)
│   └── package_windows.ps1    # Self-contained .exe (NSIS) & .msi builder (-Lite optional)
├── .github/workflows/
│   ├── ci.yml                 # 3-OS CI matrix + cargo-deny + zero-network gate + verify_mobile_projects + macOS swift test
│   └── release.yml            # Clean-room prepare-models + 3-OS bundles + auto-publish GitHub Release (SHA256SUMS.txt) on v* tags
├── deny.toml                  # Enforces MIT-compatible licenses and bans HTTP/TLS crates
└── SECURITY.md                # Threat model & privacy guarantees
```

---

## 3. Non-Negotiable Security & Privacy Invariants

1. **Zero network crates & zero telemetry:** `deny.toml` and `ci.yml` fail the build if `reqwest`, `hyper`, `ureq`, `surf`, `curl`, `isahc`, `attohttpc`, `native-tls`, `rustls`, or `openssl` appear in desktop normal dependencies. ORT telemetry is explicitly disabled (`with_telemetry(false)`). WebView CSP enforces `connect-src 'none'`.
2. **Never log user dictation:** Only timing metrics, peaks, chunk counts, and character counts may be printed to stderr. Recognized text and filesystem paths are excluded from diagnostic reports.
3. **Model integrity:** Desktop GigaAM-Dev ONNX RNN-T files (`encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, `vocab.txt`, `config.json`) are verified against all five pinned SHA-256 digests at startup, in diagnostics, and in CI. Every ONNX graph (GigaAM-Dev encoder/decoder/joint, Silero VAD, mobile ASR) passes `validate_onnx_model` before `ort` opens it, rejecting symlinks or non-local `external_data.location` paths.
4. **Private local files:** Config, history (`<= 100` entries), and IPC socket are created with `0600` file / `0700` directory permissions on Unix.
5. **Clean-room git:** Never commit `.onnx`, `.weights`, `.gguf`, `.deb`, `.AppImage`, `.exe`, `.msi`, `.dmg`, `.pkg.tar.zst`, or machine-specific home paths (`/home/...`).

---

## 4. Standard Local Verification & Packaging Commands

* **Rust tests:**
  * `cargo test --workspace`
  * `cargo test -p asr-core --features gguf`
  * `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml`
* **Frontend + standalone release build (must include `custom-protocol`!):**
  * `cd apps/desktop && npm run build`
  * `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --release --features custom-protocol`
  * `cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --release --features custom-protocol`
* **Clean-room model download/export & verification:**
  * `python3 scripts/export_models.py --output-dir ./models` (pinned GigaAM-Dev ONNX RNN-T + Silero VAD, strict SHA-256)
  * `python3 scripts/export_models.py --output-dir ./models --verify-only`
  * `python3 scripts/export_models.py --output-dir ./models --onnx-for-mobile` (legacy GigaAM-v4 ONNX for mobile)
* **All-in-one platform packaging:**
  * Linux: `./scripts/package_linux.sh` (bundles `.deb` + `.AppImage` with models & `libonnxruntime.so`)
  * Windows: `.\scripts\package_windows.ps1` (bundles NSIS `.exe` + MSI with models & `onnxruntime.dll`)
  * macOS: `./scripts/package_macos.sh` (bundles `.dmg` + `.app` with models & `libonnxruntime.dylib`)

---

## 5. Immediate Next Steps on Resume

1. **Android IME CI & APK Build:**
   * Add an Android CI job (Android SDK + NDK + `cargo-ndk` + `onnxruntime` AAR/SO) running `./gradlew testDebugUnitTest` and building an installable offline APK (`assembleDebug` / `assembleRelease`).
2. **iOS Simulator Compile Check (no physical iPhone required):**
   * Add a macOS CI check running `./scripts/build_ios_ffi.sh` + `xcodegen generate` + `xcodebuild -destination 'generic/platform=iOS Simulator' build`.
3. **Pre-v1.0 Distribution & Hardening:**
   * Cryptographic release signing (GPG/Sigstore) on `SHA256SUMS.txt`.
   * Publish clean-room ONNX INT8 weights on Hugging Face and configure read-only repo mirror on Codeberg/GitLab.
   * Package channels after stabilization: Flathub & AUR (Linux), Winget (Windows), Homebrew Cask (macOS), F-Droid (Android IME).
   * Bump SHA-pinned GitHub Actions (`actions/checkout`, `setup-node`, `setup-python`, `upload-artifact`, `download-artifact`) to Node 24-compatible versions.
4. **Offline Feature Backlog:** see [FEATURE_BACKLOG.md](FEATURE_BACKLOG.md) (local audio file transcription via pure-Rust `symphonia`, `TXT`/`MD`/`SRT`/`VTT` timestamped export, `Auto/Dark/Light` theme toggle, long-dictation live preview, and dual-track mic + loopback call transcription).
