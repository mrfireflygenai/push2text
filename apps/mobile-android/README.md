# Push2Text Keyboard (Android)

100% offline Android `InputMethodService` (`org.push2text.ime`) powered by `crates/asr-core` + `crates/asr-ffi` via UniFFI.

## Privacy & Permissions

- Only `android.permission.RECORD_AUDIO` is requested.
- `INTERNET` and `ACCESS_NETWORK_STATE` permissions are intentionally absent.
- `android:allowBackup="false"` keeps settings and local ONNX models off cloud backups.
- Dictated text is never logged and is committed directly to `InputConnection` without touching the clipboard.

## Build & Test

1. Generate native `.so` libraries and Kotlin UniFFI bindings (requires `cargo-ndk` and `ANDROID_NDK_HOME`):
   ```bash
   ./scripts/build_android_ffi.sh
   ```
2. Place `libonnxruntime.so` (`arm64-v8a`) into `app/src/main/jniLibs/arm64-v8a/`, and place offline `GigaAM-v4` + `silero_vad.onnx` models in the app's private `filesDir/models/` directory (`asr/` and `vad/`).
3. Run pure-JVM unit tests (no phone required):
   ```bash
   cd apps/mobile-android && ./gradlew testDebugUnitTest
   ```
4. Build APK:
   ```bash
   cd apps/mobile-android && ./gradlew assembleDebug
   ```
