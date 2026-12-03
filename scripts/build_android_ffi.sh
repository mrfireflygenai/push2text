#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
JNI_OUT_DIR="${JNI_OUT_DIR:-$ROOT_DIR/apps/mobile-android/app/src/main/jniLibs}"
KOTLIN_OUT_DIR="${KOTLIN_OUT_DIR:-$ROOT_DIR/apps/mobile-android/app/src/main/java}"
ANDROID_MIN_SDK="${ANDROID_MIN_SDK:-26}"

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "ERROR: cargo-ndk is required (install with: cargo install cargo-ndk)" >&2
  exit 1
fi

if [[ -z "${ANDROID_NDK_HOME:-}" && -z "${ANDROID_NDK_ROOT:-}" ]]; then
  echo "ERROR: ANDROID_NDK_HOME or ANDROID_NDK_ROOT must point to your Android NDK installation." >&2
  exit 1
fi

if [[ "${ALL_ABIS:-0}" == "1" ]]; then
  ABIS=("arm64-v8a" "armeabi-v7a" "x86_64")
else
  ABIS=("arm64-v8a")
fi

mkdir -p "$JNI_OUT_DIR" "$KOTLIN_OUT_DIR"

echo "[1/3] Cross-compiling libpush2text_asr_ffi.so for Android (${ABIS[*]})..."
NDK_ARGS=()
for abi in "${ABIS[@]}"; do
  NDK_ARGS+=("-t" "$abi")
done

(
  cd "$ROOT_DIR"
  cargo ndk "${NDK_ARGS[@]}" -p "$ANDROID_MIN_SDK" -o "$JNI_OUT_DIR" build -p asr-ffi --release
)

echo "[2/3] Building host library for UniFFI metadata extraction..."
(
  cd "$ROOT_DIR"
  cargo build -p asr-ffi --release
)

case "$(uname -s)" in
  Darwin) HOST_LIB="$ROOT_DIR/target/release/libpush2text_asr_ffi.dylib" ;;
  *)      HOST_LIB="$ROOT_DIR/target/release/libpush2text_asr_ffi.so" ;;
esac

if [[ ! -f "$HOST_LIB" ]]; then
  echo "ERROR: Host FFI library not found at $HOST_LIB" >&2
  exit 1
fi

echo "[3/3] Generating Kotlin UniFFI bindings into $KOTLIN_OUT_DIR..."
(
  cd "$ROOT_DIR"
  cargo run -p asr-ffi --features bindgen-cli --bin uniffi-bindgen -- \
    generate \
    --library "$HOST_LIB" \
    --config crates/asr-ffi/uniffi.toml \
    --language kotlin \
    --out-dir "$KOTLIN_OUT_DIR"
)

echo "Android FFI build complete."
