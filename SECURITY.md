# Security & Privacy Policy

## Architectural Privacy Guarantees

Push2Text is designed as a **100% offline, zero-network** voice-to-text application:

1. **Zero Network Dependencies (`deny.toml`):** Production Rust dependencies strictly ban HTTP, TLS, and network client crates (`reqwest`, `hyper`, `ureq`, `surf`, `curl`, `isahc`, `attohttpc`, `native-tls`, `rustls`, `openssl`, `openssl-sys`). Enforced automatically in CI via `cargo-deny`.
2. **Strict WebView CSP:** Tauri enforces `connect-src 'none'` so the UI cannot initiate any outbound network requests.
3. **Clean-Room Model Provenance:** All bundled models are reproducibly exported directly from upstream MIT sources (`ai-sage/GigaAM-v4` and `snakers4/silero-vad`) and verified by SHA-256 at startup.
4. **Malicious ONNX Protection:** User-imported `.onnx` files are validated at the protobuf header level before loading into ONNX Runtime to reject `external_data.location` path traversal (`..`, `/`, `\`, or symlinks).
5. **Terminal Command Injection Protection:** `\r` and `\n` characters are sanitized to spaces before clipboard paste by default (multiline output is opt-in).
6. **Local Data Protection:** Dictation history and settings are stored with `0600` owner-only permissions on Unix; recognized text is never written to application logs.

## Reporting a Vulnerability

If you discover a security issue (for example, an unintended network call, path traversal in model loading, or privilege escalation), please report it privately via **GitHub Security Advisories** (`Security` -> `Report a vulnerability` in this repository) instead of opening a public issue.
