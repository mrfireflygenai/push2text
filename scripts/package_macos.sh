#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESKTOP_DIR="${ROOT_DIR}/apps/desktop"

export PATH="${HOME}/.cargo/bin:${PATH}"

DEFAULT_MODELS_DIR="${ROOT_DIR}/models"
if [[ ! -d "${DEFAULT_MODELS_DIR}" ]]; then
  DEFAULT_MODELS_DIR="${HOME}/Library/Application Support/org.push2text.Push2Text/models"
fi

DEFAULT_ORT_LIB="${ROOT_DIR}/libonnxruntime.dylib"
if [[ ! -f "${DEFAULT_ORT_LIB}" ]]; then
  DEFAULT_ORT_LIB="${HOME}/Library/Application Support/org.push2text.Push2Text/libonnxruntime.dylib"
fi

MODELS_DIR="${DEFAULT_MODELS_DIR}"
ORT_LIB="${DEFAULT_ORT_LIB}"
BUNDLES="dmg,app"
LITE_MODE=0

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
    --bundles)
      BUNDLES="$2"
      shift 2
      ;;
    --lite)
      LITE_MODE=1
      shift
      ;;
    -h|--help)
      cat <<'EOF'
Usage: scripts/package_macos.sh [OPTIONS]
  --models-dir DIR   Directory containing asr/ (GigaAM-Dev ONNX RNN-T) and vad/ models
  --ort-lib PATH     Path to libonnxruntime.dylib
  --bundles LIST     Comma-separated Tauri bundles (default: dmg,app)
  --lite             Build binary-only packages without bundling models/ORT
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

TMP_CFG=""
cleanup() {
  if [[ -n "${TMP_CFG}" && -f "${TMP_CFG}" ]]; then
    rm -f "${TMP_CFG}"
  fi
}
trap cleanup EXIT

if [[ "${LITE_MODE}" -eq 0 ]]; then
  MODELS_DIR="$(python3 -c 'import os, sys; print(os.path.abspath(sys.argv[1]))' "${MODELS_DIR}")"
  ORT_LIB="$(python3 -c 'import os, sys; print(os.path.abspath(sys.argv[1]))' "${ORT_LIB}")"
fi

echo "[1/3] Building frontend assets..."
cd "${DESKTOP_DIR}"
npm run build

TAURI_ARGS=(build --bundles "${BUNDLES}")
if [[ "${LITE_MODE}" -eq 0 ]]; then
  REQUIRED_FILES=(
    "${MODELS_DIR}/asr/encoder.int8.onnx"
    "${MODELS_DIR}/asr/decoder.onnx"
    "${MODELS_DIR}/asr/joint.onnx"
    "${MODELS_DIR}/asr/vocab.txt"
    "${MODELS_DIR}/asr/config.json"
    "${MODELS_DIR}/vad/silero_vad.onnx"
    "${ORT_LIB}"
  )
  for f in "${REQUIRED_FILES[@]}"; do
    if [[ ! -f "${f}" ]]; then
      echo "ERROR: Required runtime asset not found: ${f}" >&2
      echo "Hint: run python3 scripts/export_models.py --output-dir ./models or pass --models-dir / --ort-lib / --lite" >&2
      exit 1
    fi
  done

  TMP_CFG="$(mktemp /tmp/push2text-macos-bundle-XXXXXX.json)"
  python3 - "${TMP_CFG}" "${MODELS_DIR}" "${ORT_LIB}" "${ROOT_DIR}" <<'PY'
import json
import sys
from pathlib import Path

out_path, models_dir, ort_lib, root_dir = sys.argv[1:5]
mac_files = {
    "Resources/models/asr/encoder.int8.onnx": str(Path(models_dir) / "asr/encoder.int8.onnx"),
    "Resources/models/asr/decoder.onnx": str(Path(models_dir) / "asr/decoder.onnx"),
    "Resources/models/asr/joint.onnx": str(Path(models_dir) / "asr/joint.onnx"),
    "Resources/models/asr/vocab.txt": str(Path(models_dir) / "asr/vocab.txt"),
    "Resources/models/asr/config.json": str(Path(models_dir) / "asr/config.json"),
    "Resources/models/vad/silero_vad.onnx": str(Path(models_dir) / "vad/silero_vad.onnx"),
    "Frameworks/libonnxruntime.dylib": str(Path(ort_lib)),
    "Resources/THIRD_PARTY_LICENSES.txt": str(Path(root_dir) / "THIRD_PARTY_LICENSES.txt"),
}
cfg = {
    "bundle": {
        "macOS": {
            "files": mac_files,
        }
    }
}
Path(out_path).write_text(json.dumps(cfg, indent=2), encoding="utf-8")
PY
  TAURI_ARGS+=(--config "${TMP_CFG}")
fi

echo "[2/3] Building Push2Text macOS bundles (${BUNDLES})..."
./node_modules/.bin/tauri "${TAURI_ARGS[@]}"

BUNDLE_ROOT="${DESKTOP_DIR}/src-tauri/target/release/bundle"
echo "[3/3] Generated macOS bundles:"
if compgen -G "${BUNDLE_ROOT}/dmg/*.dmg" > /dev/null; then
  ls -lh "${BUNDLE_ROOT}/dmg"/*.dmg
  shasum -a 256 "${BUNDLE_ROOT}/dmg"/*.dmg
fi
if compgen -G "${BUNDLE_ROOT}/macos/*.app" > /dev/null; then
  ls -ldh "${BUNDLE_ROOT}/macos"/*.app
fi
