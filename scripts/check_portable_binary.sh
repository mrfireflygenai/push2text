#!/usr/bin/env bash
# Fail if a release binary was compiled with AVX-512 (EVEX-encoded) instructions.
#
# ggml defaults to GGML_NATIVE=ON, i.e. "optimize for the CPU of the build
# host". CI runners are often AVX-512 capable (Ice Lake / EPYC), so a native
# build silently produces installers that crash with SIGILL ("Illegal
# instruction") on consumer CPUs that lack AVX-512. The workspace
# `.cargo/config.toml` pins `-DGGML_NATIVE=OFF`; this check makes sure that
# pin never regresses.
#
# Usage: scripts/check_portable_binary.sh <path-to-binary>
set -euo pipefail

BIN="${1:?usage: $0 <path-to-binary>}"

if [[ ! -f "${BIN}" ]]; then
  echo "ERROR: binary not found: ${BIN}" >&2
  exit 1
fi

if ! command -v objdump >/dev/null 2>&1; then
  echo "objdump not available; skipping AVX-512 portability check" >&2
  exit 0
fi

EVEX_COUNT="$(objdump -d "${BIN}" | grep -c '{evex}' || true)"

if [[ "${EVEX_COUNT}" -ne 0 ]]; then
  echo "ERROR: ${BIN} contains ${EVEX_COUNT} AVX-512 (EVEX) instructions." >&2
  echo "Build with TRANSCRIBE_CMAKE_ARGS=-DGGML_NATIVE=OFF (see .cargo/config.toml)." >&2
  exit 1
fi

echo "OK: ${BIN} contains no AVX-512 (EVEX) instructions"
