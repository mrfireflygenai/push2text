#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESKTOP_DIR="${ROOT_DIR}/apps/desktop"

export PATH="${HOME}/.cargo/bin:${PATH}"

echo "[1/3] Building frontend assets..."
cd "${DESKTOP_DIR}"
npm run build

echo "[2/3] Building Push2Text Debian package (.deb)..."
./node_modules/.bin/tauri build --bundles deb

DEB_DIR="${DESKTOP_DIR}/src-tauri/target/release/bundle/deb"
echo "[3/3] Generated Linux packages:"
if compgen -G "${DEB_DIR}/*.deb" > /dev/null; then
  sha256sum "${DEB_DIR}"/*.deb
else
  echo "No .deb artifacts found in ${DEB_DIR}" >&2
  exit 1
fi
