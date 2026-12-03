#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IOS_KIT_DIR="${IOS_KIT_DIR:-$ROOT_DIR/apps/mobile-ios/Push2TextKit}"
SWIFT_OUT_DIR="${SWIFT_OUT_DIR:-$IOS_KIT_DIR/Sources/Push2TextAsrFFI}"
XCFRAMEWORK_OUT="${XCFRAMEWORK_OUT:-$IOS_KIT_DIR/Push2TextAsrFFI.xcframework}"
IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-15.0}"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: iOS XCFramework builds require macOS with Xcode." >&2
  exit 1
fi

if ! command -v xcodebuild >/dev/null 2>&1; then
  echo "ERROR: xcodebuild not found. Install Xcode Command Line Tools." >&2
  exit 1
fi

TARGETS=("aarch64-apple-ios" "aarch64-apple-ios-sim")
if [[ "${INCLUDE_X86_64_SIM:-0}" == "1" ]]; then
  TARGETS+=("x86_64-apple-ios")
fi

echo "[1/4] Building iOS static libraries (${TARGETS[*]})..."
(
  cd "$ROOT_DIR"
  export IPHONEOS_DEPLOYMENT_TARGET
  for target in "${TARGETS[@]}"; do
    cargo build -p asr-ffi --release --target "$target"
  done
  cargo build -p asr-ffi --release
)

HOST_LIB="$ROOT_DIR/target/release/libpush2text_asr_ffi.dylib"
if [[ ! -f "$HOST_LIB" ]]; then
  echo "ERROR: Host FFI dylib not found at $HOST_LIB" >&2
  exit 1
fi

TMP_GEN="$(mktemp -d)"
trap 'rm -rf "$TMP_GEN"' EXIT

echo "[2/4] Generating Swift UniFFI bindings..."
(
  cd "$ROOT_DIR"
  cargo run -p asr-ffi --features bindgen-cli --bin uniffi-bindgen -- \
    generate \
    --library "$HOST_LIB" \
    --config crates/asr-ffi/uniffi.toml \
    --language swift \
    --out-dir "$TMP_GEN"
)

mkdir -p "$SWIFT_OUT_DIR"
cp "$TMP_GEN/Push2TextAsrFFI.swift" "$SWIFT_OUT_DIR/Push2TextAsrFFI.swift"

HEADERS_DIR="$TMP_GEN/headers"
mkdir -p "$HEADERS_DIR"
cp "$TMP_GEN/Push2TextAsrFFIInternal.h" "$HEADERS_DIR/Push2TextAsrFFIInternal.h"
if [[ -f "$TMP_GEN/Push2TextAsrFFIInternal.modulemap" ]]; then
  cp "$TMP_GEN/Push2TextAsrFFIInternal.modulemap" "$HEADERS_DIR/module.modulemap"
fi

echo "[3/4] Preparing simulator fat/thin static library..."
SIM_LIB="$ROOT_DIR/target/aarch64-apple-ios-sim/release/libpush2text_asr_ffi.a"
if [[ "${INCLUDE_X86_64_SIM:-0}" == "1" ]]; then
  SIM_FAT="$TMP_GEN/libpush2text_asr_ffi_sim.a"
  lipo -create \
    "$ROOT_DIR/target/aarch64-apple-ios-sim/release/libpush2text_asr_ffi.a" \
    "$ROOT_DIR/target/x86_64-apple-ios/release/libpush2text_asr_ffi.a" \
    -output "$SIM_FAT"
  SIM_LIB="$SIM_FAT"
fi

echo "[4/4] Packaging XCFramework at $XCFRAMEWORK_OUT..."
rm -rf "$XCFRAMEWORK_OUT"
xcodebuild -create-xcframework \
  -library "$ROOT_DIR/target/aarch64-apple-ios/release/libpush2text_asr_ffi.a" \
  -headers "$HEADERS_DIR" \
  -library "$SIM_LIB" \
  -headers "$HEADERS_DIR" \
  -output "$XCFRAMEWORK_OUT"

echo "iOS FFI build complete."
