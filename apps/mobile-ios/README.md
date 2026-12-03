# Push2Text Keyboard (iOS)

100% offline iOS Keyboard Extension + Host App (`org.push2text.ime`) powered by `crates/asr-core` + `crates/asr-ffi` via UniFFI.

## Privacy & Jetsam Memory Architecture

- `Push2TextKeyboard/Info.plist` sets **`RequestsOpenAccess = false`**, guaranteeing at the iOS sandbox level that the keyboard extension cannot access the network.
- iOS Keyboard Extensions enforce a strict ~48–64 MiB process memory cap (Jetsam). `MemoryBudgetGuard` runs models <= 42 MiB directly inside the extension and automatically routes larger models (such as full `GigaAM-v4` ~230 MiB) through the `push2text://dictate` Host App handoff + one-shot `AppGroupHandoff` (deleted immediately after insertion).
- Dictated text is never logged.

## Testing Without a Physical iPhone

All pure-Swift core modules (`KeyboardStateMachine`, `TextInsertionFormatter`, `ReplacementRuleStore`, `MemoryBudgetGuard`, `AppGroupHandoff`) live in `Push2TextKit` and run on macOS (including GitHub Actions `macos-ci`) with **no iPhone and no Xcode project build**:

```bash
swift test --package-path apps/mobile-ios/Push2TextKit
```

## Full iOS Simulator / Xcode Build (macOS)

1. Build `Push2TextAsrFFI.xcframework` and regenerate Swift UniFFI bindings:
   ```bash
   ./scripts/build_ios_ffi.sh
   ```
2. Generate `Push2Text.xcodeproj` with [XcodeGen](https://github.com/yonaskolb/XcodeGen) and build for iOS Simulator (still requires no physical iPhone):
   ```bash
   cd apps/mobile-ios
   xcodegen generate
   xcodebuild -project Push2Text.xcodeproj -scheme Push2Text -destination 'generic/platform=iOS Simulator' build
   ```
