# Security & Privacy Policy

## Architectural Privacy Guarantees

Push2Text is designed as a **100% offline, zero-network** voice-to-text application:

1. **Zero Network Dependencies (`deny.toml`):** Production Rust dependencies strictly ban HTTP, TLS, and network client crates (`reqwest`, `hyper`, `ureq`, `surf`, `curl`, `isahc`, `attohttpc`, `native-tls`, `rustls`, `openssl`, `openssl-sys`). Enforced automatically in CI via `cargo-deny`.
2. **Strict WebView CSP:** Tauri enforces `connect-src 'none'` so the UI cannot initiate any outbound network requests.
3. **Pinned Model Provenance & Integrity:** Desktop builds bundle the GigaAM-Dev ONNX RNN-T model (`encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, `vocab.txt`, `config.json`; MIT, `Valeriy-P/gigaam-dev-onnx`, encoder derived from `ai-sage/GigaAM-v4`), fetched at a pinned Hugging Face revision with mandatory strict SHA-256 verification in CI and verified against all five pinned digests at startup. `silero_vad.onnx` is fetched from `snakers4/silero-vad` (MIT); mobile ONNX builds retain the reproducible `ai-sage/GigaAM-v4` export path.
4. **Safe Model Loading:** Every `.onnx` file (GigaAM-Dev `encoder.int8.onnx`, `decoder.onnx`, `joint.onnx`, Silero VAD, and mobile ASR) is validated at the protobuf header level before loading into ONNX Runtime to reject `external_data.location` path traversal (`..`, `/`, `\`, or symlinks); desktop ASR files are additionally checked against their pinned SHA-256 digests. ONNX Runtime telemetry is explicitly disabled.
5. **Terminal Command Injection Protection:** `\r` and `\n` characters are sanitized to spaces before clipboard paste by default (multiline output is opt-in).
6. **Local Data Protection:** Dictation history and settings are stored with `0600` owner-only permissions on Unix; recognized text is never written to application logs.

## Reporting a Vulnerability

If you discover a security issue (for example, an unintended network call, path traversal in model loading, or privilege escalation), please report it privately via **GitHub Security Advisories** (`Security` -> `Report a vulnerability` in this repository) instead of opening a public issue.
