#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESKTOP_DIR="${ROOT_DIR}/apps/desktop"
PKGNAME="push2text"

export PATH="${HOME}/.cargo/bin:${PATH}"

DEFAULT_MODELS_DIR="${ROOT_DIR}/models"
if [[ ! -d "${DEFAULT_MODELS_DIR}" ]]; then
  DEFAULT_MODELS_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/push2text/models"
fi

DEFAULT_ORT_LIB="${XDG_DATA_HOME:-${HOME}/.local/share}/push2text/libonnxruntime.so"
if [[ ! -f "${DEFAULT_ORT_LIB}" && -f "/usr/lib/push2text/libonnxruntime.so" ]]; then
  DEFAULT_ORT_LIB="/usr/lib/push2text/libonnxruntime.so"
fi

DEFAULT_GST_PLUGIN="${XDG_CACHE_HOME:-${HOME}/.cache}/tauri/gstreamer-1.0/x86_64/libgsttauriasset.so"

MODELS_DIR="${DEFAULT_MODELS_DIR}"
ORT_LIB="${DEFAULT_ORT_LIB}"
GST_PLUGIN="${DEFAULT_GST_PLUGIN}"
OUTPUT_DIR="${ROOT_DIR}/dist-arch"
PKGREL=1

while [[ $# -gt 0 ]]; do
  case "$1" in
    --models-dir)
      MODELS_DIR="$2"
      shift 2
      ;;
    --ort-lib)
      ORT_LIB="$2"
      shift 2
      ;;
    --gst-plugin)
      GST_PLUGIN="$2"
      shift 2
      ;;
    --pkgrel)
      PKGREL="$2"
      shift 2
      ;;
    --output-dir)
      OUTPUT_DIR="$2"
      shift 2
      ;;
    -h|--help)
      cat <<'EOF'
Usage: scripts/package_arch.sh [OPTIONS]
  --models-dir DIR   Directory containing asr/ (GigaAM-Dev ONNX RNN-T) and vad/ models
  --ort-lib PATH     Path to libonnxruntime.so
  --gst-plugin PATH  Path to Tauri's libgsttauriasset.so
  --pkgrel N         Arch package release number (default: 1)
  --output-dir DIR   Directory for the resulting .pkg.tar.zst (default: ./dist-arch)
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if ! command -v makepkg >/dev/null 2>&1; then
  echo "ERROR: makepkg not found. Run this script on Arch Linux (base-devel)." >&2
  exit 1
fi
if [[ "${EUID}" -eq 0 ]]; then
  echo "ERROR: makepkg refuses to run as root. Run as a regular user." >&2
  exit 1
fi
if ! [[ "${PKGREL}" =~ ^[0-9]+$ ]]; then
  echo "ERROR: --pkgrel must be a positive integer, got: ${PKGREL}" >&2
  exit 1
fi

MODELS_DIR="$(realpath -- "${MODELS_DIR}")"
ORT_LIB="$(realpath -- "${ORT_LIB}")"
GST_PLUGIN="$(realpath -- "${GST_PLUGIN}")"
mkdir -p "${OUTPUT_DIR}"
OUTPUT_DIR="$(realpath -- "${OUTPUT_DIR}")"

REQUIRED_FILES=(
  "${MODELS_DIR}/asr/encoder.int8.onnx"
  "${MODELS_DIR}/asr/decoder.onnx"
  "${MODELS_DIR}/asr/joint.onnx"
  "${MODELS_DIR}/asr/vocab.txt"
  "${MODELS_DIR}/asr/config.json"
  "${MODELS_DIR}/vad/silero_vad.onnx"
  "${ORT_LIB}"
  "${GST_PLUGIN}"
)
for f in "${REQUIRED_FILES[@]}"; do
  if [[ ! -f "${f}" ]]; then
    echo "ERROR: Required runtime asset not found: ${f}" >&2
    echo "Hint: run python3 scripts/export_models.py --output-dir ./models or pass --models-dir / --ort-lib / --gst-plugin" >&2
    exit 1
  fi
done

PKGVER="$(grep -m1 -o '"version"[[:space:]]*:[[:space:]]*"[^"]*"' "${DESKTOP_DIR}/package.json" | sed 's/.*"\([^"]*\)"$/\1/')"
if [[ -z "${PKGVER}" ]]; then
  echo "ERROR: Could not determine package version from apps/desktop/package.json" >&2
  exit 1
fi

STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/push2text-arch-stage-XXXXXX")"
BUILD_DIR="$(mktemp -d "${TMPDIR:-/tmp}/push2text-arch-pkgbuild-XXXXXX")"
cleanup() {
  rm -rf "${STAGE_DIR}" "${BUILD_DIR}"
}
trap cleanup EXIT

echo "[1/4] Building frontend assets..."
cd "${DESKTOP_DIR}"
if [[ ! -d node_modules ]]; then
  npm ci --no-audit --no-fund
fi
npm run build

echo "[2/4] Building desktop binary (custom-protocol)..."
cd "${ROOT_DIR}"
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --release --features custom-protocol

echo "[3/4] Assembling Arch package tree..."
install -Dm755 "${DESKTOP_DIR}/src-tauri/target/release/push2text-desktop" \
  "${STAGE_DIR}/usr/bin/push2text-desktop"
install -Dm755 "${ORT_LIB}" "${STAGE_DIR}/usr/lib/push2text/libonnxruntime.so"
install -Dm755 "${GST_PLUGIN}" \
  "${STAGE_DIR}/usr/lib/Push2Text/gstreamer-1.0/libgsttauriasset.so"

for rel in \
  asr/encoder.int8.onnx \
  asr/decoder.onnx \
  asr/joint.onnx \
  asr/vocab.txt \
  asr/config.json \
  vad/silero_vad.onnx; do
  install -Dm644 "${MODELS_DIR}/${rel}" "${STAGE_DIR}/usr/share/push2text/models/${rel}"
done

install -Dm644 "${ROOT_DIR}/packaging/arch/Push2Text.desktop" \
  "${STAGE_DIR}/usr/share/applications/Push2Text.desktop"
install -Dm644 "${DESKTOP_DIR}/src-tauri/icons/32x32.png" \
  "${STAGE_DIR}/usr/share/icons/hicolor/32x32/apps/push2text-desktop.png"
install -Dm644 "${DESKTOP_DIR}/src-tauri/icons/64x64.png" \
  "${STAGE_DIR}/usr/share/icons/hicolor/64x64/apps/push2text-desktop.png"
install -Dm644 "${DESKTOP_DIR}/src-tauri/icons/128x128.png" \
  "${STAGE_DIR}/usr/share/icons/hicolor/128x128/apps/push2text-desktop.png"
install -Dm644 "${DESKTOP_DIR}/src-tauri/icons/128x128@2x.png" \
  "${STAGE_DIR}/usr/share/icons/hicolor/256x256/apps/push2text-desktop.png"

install -Dm644 "${ROOT_DIR}/LICENSE" \
  "${STAGE_DIR}/usr/share/licenses/${PKGNAME}/LICENSE"
install -Dm644 "${ROOT_DIR}/THIRD_PARTY_LICENSES.txt" \
  "${STAGE_DIR}/usr/share/licenses/${PKGNAME}/THIRD_PARTY_LICENSES.txt"
install -Dm644 "${ROOT_DIR}/packaging/linux/apparmor-push2text" \
  "${STAGE_DIR}/usr/share/doc/push2text/apparmor-push2text"

cat > "${BUILD_DIR}/PKGBUILD" <<EOF
pkgname=${PKGNAME}
pkgver=${PKGVER}
pkgrel=${PKGREL}
pkgdesc="100% offline zero-network voice-to-text dictation (GigaAM-Dev ONNX RNN-T + Silero VAD)"
arch=('x86_64')
url="https://github.com/mrfireflygenai/push2text"
license=('MIT')
depends=(
  'alsa-lib'
  'gtk3'
  'libayatana-appindicator'
  'webkit2gtk-4.1'
)
optdepends=(
  'pipewire: low-latency audio capture via pw-record and chimes via pw-play (recommended)'
  'libpulse: pactl for enumerating PipeWire/PulseAudio input sources'
  'wl-clipboard: clipboard support on Wayland (wl-copy/wl-paste)'
  'ydotool: paste simulation on Wayland via uinput'
  'wtype: alternative paste simulation on Wayland'
  'apparmor: optional kernel-level confinement profile blocking IP networking'
)
conflicts=('push2text-bin')
options=('!debug')
source=()

package() {
  cp -a -- "\${PUSH2TEXT_STAGE_DIR}/." "\${pkgdir}/"
}
EOF

echo "[4/4] Creating Arch package..."
(
  cd "${BUILD_DIR}"
  PUSH2TEXT_STAGE_DIR="${STAGE_DIR}" PKGDEST="${OUTPUT_DIR}" \
    makepkg --noconfirm --nodeps --clean
)

PKG_FILE="${OUTPUT_DIR}/${PKGNAME}-${PKGVER}-${PKGREL}-x86_64.pkg.tar.zst"
if [[ ! -f "${PKG_FILE}" ]]; then
  echo "ERROR: Expected package not found: ${PKG_FILE}" >&2
  ls -lh "${OUTPUT_DIR}" >&2 || true
  exit 1
fi

ls -lh "${PKG_FILE}"
sha256sum "${PKG_FILE}"
