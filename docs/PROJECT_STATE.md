# Push2Text — Project State & Handoff Guide

**Repository:** `https://github.com/mrfireflygenai/push2text` (branch `main`, MIT License)  
**Purpose:** 100% offline, zero-network cross-platform voice-to-text dictation powered by **GigaAM-v4 (ONNX INT8, CPU-only)** and **Silero VAD (ONNX)**.

---

## 1. Current Status

* **[x] Phase 0:** Clean-room repository, Cargo workspace, Tauri v2 + React 19 + Tailwind v4 skeleton, `LICENSE`, `THIRD_PARTY_LICENSES.txt`, `deny.toml`, `SECURITY.md`.
* **[x] Phase 1:** `crates/asr-core` — `ort 2.0.0-rc.15` (`load-dynamic`, `api-22`, telemetry disabled), exact HTK Log-Mel feature extractor (`320` FFT / `160` hop / `64` mel bands), Silero VAD + pause-aware chunking (`>=220ms` pauses + moving-average fallback + seam deduplication + `120ms` edge padding), greedy CTC decoder, text replacement engine, and ONNX `external_data.location` path-traversal/symlink guard + streaming SHA-256 verification.
* **[x] Phase 2:** Desktop MVP verified on Linux X11 — native PipeWire audio capture (`pw-record --latency=20ms`, `120ms` tail + `SIGINT` flush) and `pw-play` chimes (with `cpal` fallback), X11 passive `grab_key` + `query_keymap` PTT/Toggle hotkeys, `Ctrl+V` / terminal `Ctrl+Shift+V` paste with clipboard restoration and smart trailing space, XDG autostart, non-focus-stealing overlay pill, `0600` settings/history persistence, and offline Help & Sandbox.
* **[x] Phase 3:** Linux Wayland & Hardening — `--toggle` CLI flag + `$XDG_RUNTIME_DIR/push2text.sock` (`0600`, `AF_UNIX`), `wl-copy`/`wl-paste` + `ydotool`/`wtype` paste backend, `packaging/linux/apparmor-push2text` (`deny network`), `scripts/export_models.py`, all-in-one `.deb` & `.AppImage` packaging, GitHub Actions CI (`cargo-deny`, pinned SHAs), and `strace -f -e trace=network` verification (`0` IPv4/IPv6 calls).
* **[x] Phase 4:** Windows & macOS Porting + Cross-Platform Packaging — Win32 `GetAsyncKeyState`, `SendInput`, `HKCU\...\Run` (`CREATE_NO_WINDOW`), CoreGraphics `CGEventSourceKeyState`, `CGEventPost` + `AXIsProcessTrusted()`, macOS LaunchAgent + `Info.plist`, cross-platform icons (`.ico`, `.icns`, PNG), zero-config bundled asset auto-discovery (`APPDIR`, `../share`, `../Resources`, `../Frameworks`, `resources/`), `scripts/package_windows.ps1`, `scripts/package_macos.sh`, 3-OS CI matrix (`ci.yml`), and clean-room all-in-one `release.yml` pipeline.
* **[ ] Phase 5 (Upcoming):** `crates/asr-ffi` (`UniFFI`) + mobile system keyboard `Push2Text Keyboard` (Android Kotlin `InputMethodService` & iOS Swift `Keyboard Extension`).

---

## 2. Repository Architecture

```text
push2text/
├── crates/
│   ├── asr-core/
│   │   ├── src/lib.rs         # Public AsrConfig/AsrEngine types, sanitization, chunk seam merge
│   │   ├── src/engine.rs      # ORT dynamic loader (telemetry=false), ASR+VAD execution
│   │   ├── src/features.rs    # HTK Log-Mel extractor (16 kHz, 64 mels, n_fft=320, hop=160)
│   │   ├── src/vad.rs         # Silero VAD v5 + pause-aware chunking
│   │   ├── src/vocab.rs       # Greedy CTC decoding preserving leading ASCII spaces
│   │   ├── src/onnx_guard.rs  # Zero-dep protobuf external_data path-traversal guard + SHA-256
│   │   └── examples/transcribe_wav.rs
│   └── platform/
│       ├── src/lib.rs         # Traits: AudioInput, HotkeyBackend, TextInjector, Autostart
│       ├── src/audio.rs       # Linux PipeWire (pactl/pw-record/pw-play) + cross-platform cpal
│       ├── src/hotkey.rs      # X11 grab+keymap, Wayland --toggle guard, Win32 GetAsyncKeyState, macOS CGEvent
│       ├── src/paste.rs       # arboard + XTest / wl-copy+ydotool+wtype / Win32 SendInput / macOS CGEvent
│       └── src/autostart.rs   # XDG .desktop / Windows HKCU Run / macOS LaunchAgent plist
├── apps/desktop/
│   ├── src/                   # React 19 + TypeScript + Tailwind v4 UI + non-focus Overlay
│   └── src-tauri/
│       ├── Info.plist         # macOS NSMicrophoneUsageDescription
│       ├── tauri.conf.json    # CSP connect-src 'none', webviewInstallMode: skip, Linux deb metadata
│       ├── icons/             # Clean-room icon.png, icon.ico, icon.icns, PNGs
│       └── src/
│           ├── main.rs        # Handles CLI flags (--toggle, --version, --help) before GTK/Tauri init
│           ├── lib.rs         # Tray menu, window close-to-tray, Tauri IPC command registry
│           ├── ipc.rs         # AF_UNIX 0600 socket server & --toggle client
│           ├── app_state.rs   # Dictation orchestrator + live 50ms RMS overlay stream
│           ├── commands.rs    # Settings, history, sandbox, Wayland/macOS/hardware diagnostics
│           └── storage.rs     # 0600 persistence + auto-discovery (APPDIR, Resources, Frameworks, $XDG_DATA_HOME)
├── packaging/linux/
│   └── apparmor-push2text     # Strict AppArmor confinement (`deny network inet/inet6/raw/packet`)
├── scripts/
│   ├── export_models.py       # Clean-room GigaAM-v4 INT8 ONNX exporter + Silero VAD SHA-256 verifier
│   ├── package_linux.sh       # Self-contained .deb & .AppImage builder (--lite optional)
│   ├── package_macos.sh       # Self-contained .dmg & .app builder (--lite optional)
│   └── package_windows.ps1    # Self-contained .exe (NSIS) & .msi builder (-Lite optional)
├── .github/workflows/
│   ├── ci.yml                 # 3-OS CI matrix + cargo-deny + zero-network cargo tree gate (SHA-pinned)
│   └── release.yml            # Clean-room prepare-models + 3-OS self-contained all-in-one bundle builds
├── deny.toml                  # Enforces MIT-compatible licenses and bans HTTP/TLS crates
└── SECURITY.md                # Threat model & privacy guarantees
```

---

## 3. Non-Negotiable Security & Privacy Invariants

1. **Zero network crates & zero telemetry:** `deny.toml` and `ci.yml` fail the build if `reqwest`, `hyper`, `ureq`, `surf`, `curl`, `isahc`, `attohttpc`, `native-tls`, `rustls`, or `openssl` appear in desktop normal dependencies. ORT telemetry is explicitly disabled (`with_telemetry(false)`). WebView CSP enforces `connect-src 'none'`.
2. **Never log user dictation:** Only timing metrics, peaks, chunk counts, and character counts may be printed to stderr. Recognized text and filesystem paths are excluded from diagnostic reports.
3. **ONNX safety:** Every `.onnx` file passes `validate_onnx_model` before `ort` opens it, rejecting symlinks or non-local `external_data.location` paths.
4. **Private local files:** Config, history (`<= 100` entries), and IPC socket are created with `0600` file / `0700` directory permissions on Unix.
5. **Clean-room git:** Never commit `.onnx`, `.weights`, `.deb`, `.AppImage`, `.exe`, `.msi`, `.dmg`, or machine-specific home paths (`/home/...`).

---

## 4. Standard Local Verification & Packaging Commands

* **Rust tests:**
  * `cargo test --workspace`
  * `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml`
* **Frontend + standalone release build (must include `custom-protocol`!):**
  * `cd apps/desktop && npm run build`
  * `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --release --features custom-protocol`
  * `cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --release --features custom-protocol`
* **Clean-room model export & verification:**
  * `python3 scripts/export_models.py --output-dir ./models --model-name v4_ctc`
  * `python3 scripts/export_models.py --output-dir ./models --verify-only`
* **All-in-one platform packaging:**
  * Linux: `./scripts/package_linux.sh` (bundles `.deb` + `.AppImage` with models & `libonnxruntime.so`)
  * Windows: `.\scripts\package_windows.ps1` (bundles NSIS `.exe` + MSI with models & `onnxruntime.dll`)
  * macOS: `./scripts/package_macos.sh` (bundles `.dmg` + `.app` with models & `libonnxruntime.dylib`)

---

## 5. Immediate Next Steps on Resume

1. **Windows 11 field-test fixes (implemented, ready to re-verify on Windows 11):**
   * Added cross-platform single-instance guard (`Local\org.push2text.desktop.single_instance` Win32 mutex + local named-pipe `show` IPC with `PIPE_REJECT_REMOTE_CLIENTS` on Windows; `0600` `AF_UNIX` `show` IPC on Unix) and left-click tray restore (`show_menu_on_left_click(false)` on Windows) so reopening Push2Text after close-to-tray focuses the running instance instead of spawning duplicate processes.
   * Replaced local `toggle_recording` booleans in `crates/platform/src/hotkey.rs` with `HotkeyEdgeTracker` (live initial-state sampling + `250 ms` Toggle debounce + single-source `AppState::is_recording`).
   * Hardened the overlay lifecycle (`OverlayHideGuard`, generation-ordered main-thread `show_overlay`/`hide_overlay`, `set_focusable(false)` + `set_ignore_cursor_events(true)`, idle rendering `null` in `Overlay.tsx`, non-blocking `try_lock` in RMS meter, and recording cancellation on pause/settings-reload/quit).
   * Added Windows modifier-release wait (`GetAsyncKeyState` before `SendInput`), clipboard `set_text` retry (`4x` / `15 ms`), and `60 ms` `cpal` stop tail.
2. **Start Phase 5 (`crates/asr-ffi` via `UniFFI`):** expose `asr-core` cleanly to Kotlin (`Android InputMethodService`) and Swift (`iOS Keyboard Extension`) and begin building `Push2Text Keyboard`.
