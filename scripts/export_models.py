#!/usr/bin/env python3
"""Clean-room model preparation and verification script for Push2Text (MIT).

Reproducibly prepares desktop models by default:
  1. GigaAM-Dev ONNX RNN-T ASR (MIT, Valeriy-P/gigaam-dev-onnx) from Hugging
     Face at a pinned revision with mandatory strict SHA-256 verification:
     encoder.int8.onnx, decoder.onnx, joint.onnx, vocab.txt, config.json.
  2. Silero VAD v5.1.2 (silero_vad.onnx) from https://github.com/snakers4/silero-vad
     with mandatory SHA-256 verification.

Mobile keyboards still use the legacy ONNX CTC pipeline; pass
``--onnx-for-mobile`` to export GigaAM-v4 dynamic INT8 ONNX
(model.onnx, model.weights, vocab.txt, config.yaml) instead of the desktop
GigaAM-Dev RNN-T bundle.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import inspect
import json
import os
import shutil
import sys
import tempfile
import urllib.request
from pathlib import Path
from typing import Callable

DEFAULT_SILERO_URL = (
    "https://raw.githubusercontent.com/snakers4/silero-vad/v5.1.2/"
    "src/silero_vad/data/silero_vad.onnx"
)
DEFAULT_SILERO_SHA256 = "2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f"

# Pinned to Hugging Face revision a7f0ae4fc7f2d062db156ab7d4e5ba96663f8dfe.
GIGAAM_DEV_ONNX_REVISION = "a7f0ae4fc7f2d062db156ab7d4e5ba96663f8dfe"
GIGAAM_DEV_ONNX_BASE_URL = (
    "https://huggingface.co/Valeriy-P/gigaam-dev-onnx/resolve/"
    f"{GIGAAM_DEV_ONNX_REVISION}/"
)
GIGAAM_DEV_ONNX_FILES: tuple[tuple[str, str], ...] = (
    (
        "encoder.int8.onnx",
        "7d9a91d04c996e65f18faeaf3e8d9290b0a9e0fe1a75585b3741c3bdb687eed9",
    ),
    (
        "decoder.onnx",
        "5e3b500594b98b787a0dcb3c81863ab41567cc3ea6c27ccc619f7063cd02af36",
    ),
    (
        "joint.onnx",
        "cfb85e0b0813825d0e6b29faa63fece0239e99c90fac5cb87f21cf0344c24445",
    ),
    (
        "vocab.txt",
        "4af4f59269ff664ea6a55838b12fa0cb5e07bd5e019202b4d38b3fbc9275e923",
    ),
    (
        "config.json",
        "24fff75ee57b1c33364279eb1187fdc3efe04cdfb4dfdd491dcfcafefacf7068",
    ),
)
GIGAAM_DEV_ONNX_SHA256 = {name: digest for name, digest in GIGAAM_DEV_ONNX_FILES}
STALE_DESKTOP_FILES = ("GigaAM-Dev-Q8_0.gguf", "model.onnx", "model.weights", "config.yaml")
LEGACY_CTC_FILES = ("model.onnx", "model.weights", "config.yaml")


def sha256_file(path: Path) -> str:
    """Compute lowercase hexadecimal SHA-256 digest of a file using 1 MiB streaming chunks."""
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        while True:
            chunk = fh.read(1024 * 1024)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def verify_external_data_safe(onnx_path: Path) -> list[str]:
    """Validate that any ONNX external data locations stay strictly inside onnx_path.parent."""
    if not onnx_path.is_file():
        raise FileNotFoundError(f"ONNX file not found: {onnx_path}")

    try:
        import onnx  # type: ignore
    except ImportError:
        weights = onnx_path.parent / "model.weights"
        return ["model.weights"] if weights.is_file() else []

    model = onnx.load(str(onnx_path), load_external_data=False)
    model_dir = onnx_path.parent.resolve()
    locations: list[str] = []

    def _inspect_graph(graph) -> None:
        for init in graph.initializer:
            for kv in init.external_data:
                if kv.key == "location":
                    loc = kv.value
                    if not loc or "/" in loc or "\\" in loc or ".." in loc or Path(loc).is_absolute():
                        raise ValueError(f"Unsafe ONNX external_data location rejected: {loc!r}")
                    candidate = onnx_path.parent / loc
                    if candidate.is_symlink():
                        raise ValueError(f"Symlink ONNX external_data rejected: {candidate}")
                    resolved = candidate.resolve()
                    if resolved.parent != model_dir:
                        raise ValueError(f"External_data escapes model directory: {resolved}")
                    if not candidate.is_file():
                        raise FileNotFoundError(f"Missing ONNX external_data file: {candidate}")
                    if loc not in locations:
                        locations.append(loc)
        for node in graph.node:
            for attr in node.attribute:
                if attr.HasField("g"):
                    _inspect_graph(attr.g)
                for sub_g in attr.graphs:
                    _inspect_graph(sub_g)

    _inspect_graph(model.graph)
    return locations


def _extract_vocab(model) -> list[str]:
    """Extract ordered CTC vocabulary tokens plus `<blk>` matching `crates/asr-core/src/vocab.rs`."""
    decoding = model.decodings["e2e"] if hasattr(model, "decodings") else getattr(model, "decoding", None)
    if decoding is not None and hasattr(decoding, "tokenizer"):
        tok = decoding.tokenizer
        tokens = [tok.id_to_str(i).replace("\u2581", " ") for i in range(len(tok))]
        blank_id = int(getattr(decoding, "blank_id", len(tokens)))
    else:
        vocab = getattr(model, "vocab", None)
        if vocab is None and hasattr(model, "cfg"):
            vocab = model.cfg.get("decoding", {}).get("vocabulary")
        if isinstance(vocab, dict):
            tokens = [str(k) for k, _ in sorted(vocab.items(), key=lambda kv: int(kv[1]))]
        elif isinstance(vocab, (list, tuple)):
            tokens = [str(t) for t in vocab]
        else:
            raise RuntimeError(
                "Unable to extract tokenizer vocabulary from GigaAM model; inspect upstream API."
            )
        blank_id = len(tokens)

    while len(tokens) <= blank_id:
        tokens.append("<blk>")
    return tokens


def export_gigaam_int8(output_asr_dir: Path, model_name: str) -> None:
    """Export official GigaAM-v4 from upstream repo to dynamic INT8 ONNX with external weights."""
    try:
        import gigaam  # type: ignore
        import numpy as np  # type: ignore
        import onnx  # type: ignore
        import onnxruntime as ort  # type: ignore
        import torch  # type: ignore
        from onnx.external_data_helper import convert_model_to_external_data  # type: ignore
        from onnxruntime.quantization import QuantType, quantize_dynamic  # type: ignore
    except ImportError as exc:
        raise RuntimeError(
            "Clean-room ASR export requires Python packages: torch, gigaam, onnx, onnxruntime. "
            f"Missing dependency: {exc}"
        ) from exc

    output_asr_dir.mkdir(parents=True, exist_ok=True)
    print(f"[asr] Loading clean-room upstream model '{model_name}'...")
    model = gigaam.load_model(model_name, fp16_encoder=False, device="cpu")
    model.eval()

    is_dual = hasattr(model, "heads")
    if hasattr(model, "encoder"):
        model.encoder._onnx_context = None
        model.encoder.export_language_dim = 0

    class _OnnxAcousticWrapper(torch.nn.Module):
        def __init__(self, inner, dual_head: bool) -> None:
            super().__init__()
            self.inner = inner
            self.dual_head = dual_head

        def forward(self, audio_signal: torch.Tensor, length: torch.Tensor) -> torch.Tensor:
            if self.dual_head:
                encoded, *_ = self.inner.forward_for_export(audio_signal, length)
                return self.inner.heads["e2e"](encoded)
            encoded, _encoded_len = self.inner.encoder(audio_signal, length)
            return self.inner.head(encoded)

    wrapper = _OnnxAcousticWrapper(model, is_dual)
    wrapper.eval()
    dummy_features = torch.zeros(1, 64, 96, dtype=torch.float32)
    dummy_lengths = torch.tensor([96], dtype=torch.int64)

    with tempfile.TemporaryDirectory(prefix="push2text_export_") as tmp_dir_str:
        tmp_dir = Path(tmp_dir_str)
        fp32_path = tmp_dir / "model_fp32.onnx"
        quant_tmp_path = tmp_dir / "model_int8.onnx"

        export_ctx = (
            model.encoder.onnx_export_mode()
            if hasattr(model, "encoder") and hasattr(model.encoder, "onnx_export_mode")
            else contextlib.nullcontext()
        )
        export_kwargs: dict[str, object] = {
            "input_names": ["audio_signal", "length"],
            "output_names": ["logits"],
            "dynamic_axes": {
                "audio_signal": {0: "batch", 2: "time"},
                "length": {0: "batch"},
                "logits": {0: "batch", 1: "out_time"},
            },
            "opset_version": 17,
            "do_constant_folding": True,
        }
        if "dynamo" in inspect.signature(torch.onnx.export).parameters:
            export_kwargs["dynamo"] = False

        print("[asr] Tracing FP32 ONNX graph...")
        with torch.no_grad(), export_ctx:
            torch.onnx.export(
                wrapper,
                (dummy_features, dummy_lengths),
                str(fp32_path),
                **export_kwargs,
            )

        print("[asr] Applying ONNX Runtime dynamic INT8 quantization...")
        quantize_dynamic(
            model_input=str(fp32_path),
            model_output=str(quant_tmp_path),
            weight_type=QuantType.QInt8,
            op_types_to_quantize=["MatMul", "Gemm"],
        )

        # Normalize external data cleanly into relative 'model.weights'.
        model_proto = onnx.load(str(quant_tmp_path), load_external_data=True)
        dst_onnx = output_asr_dir / "model.onnx"
        dst_weights = output_asr_dir / "model.weights"
        for leftover in (dst_onnx, dst_weights):
            if leftover.exists():
                leftover.unlink()

        convert_model_to_external_data(
            model_proto,
            all_tensors_to_one_file=True,
            location="model.weights",
            size_threshold=1024,
            convert_attribute=False,
        )
        onnx.save_model(model_proto, str(dst_onnx))

    tokens = _extract_vocab(model)
    (output_asr_dir / "vocab.txt").write_text("\n".join(tokens) + "\n", encoding="utf-8")
    (output_asr_dir / "config.yaml").write_text(
        f"model_name: {model_name}\n"
        "sample_rate: 16000\n"
        "n_fft: 320\n"
        "hop_length: 160\n"
        "n_mels: 64\n",
        encoding="utf-8",
    )
    for stale_name in (
        "GigaAM-Dev-Q8_0.gguf",
        "encoder.int8.onnx",
        "decoder.onnx",
        "joint.onnx",
        "config.json",
    ):
        stale = output_asr_dir / stale_name
        if stale.is_file():
            stale.unlink()
            print(f"[asr] Removed stale {stale.name}")

    locs = verify_external_data_safe(dst_onnx)

    # Smoke test the quantized model with ONNX Runtime matching AsrEngine tensor names.
    sess = ort.InferenceSession(str(dst_onnx), providers=["CPUExecutionProvider"])
    (logits,) = sess.run(
        ["logits"],
        {
            "audio_signal": np.zeros((1, 64, 96), dtype=np.float32),
            "length": np.array([96], dtype=np.int64),
        },
    )
    if logits.shape[-1] != len(tokens):
        raise RuntimeError(
            f"Logits vocab dim mismatch: model={logits.shape[-1]}, vocab.txt={len(tokens)}"
        )
    if not np.isfinite(logits).all():
        raise RuntimeError("Exported ONNX model produced non-finite logits during smoke test")

    print(
        f"[asr] Exported & verified {output_asr_dir} "
        f"(external_data={locs}, vocab={len(tokens)}, logits_shape={tuple(logits.shape)})"
    )


def verify_expected_sha256(path: Path, expected_sha256: str, label: str) -> str:
    """Require a non-empty expected digest and raise on any mismatch; returns actual digest."""
    expected = expected_sha256.strip().lower()
    if not expected:
        raise ValueError(
            f"SHA-256 verification is mandatory for {label}; refusing an empty expected digest"
        )
    actual = sha256_file(path)
    if actual != expected:
        raise RuntimeError(
            f"SHA-256 mismatch for {label}: expected {expected}, got {actual}"
        )
    return actual


def download_verified_file(
    target: Path,
    url: str,
    expected_sha256: str,
    label: str,
    *,
    tmp_prefix: str,
    tmp_suffix: str,
    timeout: int = 60,
    remove_stale: tuple[str, ...] = (),
    validator: Callable[[Path], None] | None = None,
) -> Path:
    """Download a file into target and strictly verify its SHA-256 before installing it."""
    # Mandatory strict verification: never download/install without an expected digest.
    expected = expected_sha256.strip().lower()
    if not expected:
        raise ValueError(
            f"SHA-256 verification is mandatory for {label}; refusing an empty expected digest"
        )

    target.parent.mkdir(parents=True, exist_ok=True)
    if target.is_file():
        actual = sha256_file(target)
        if actual == expected:
            print(f"[{label}] Existing {target} matches expected SHA-256 {actual[:12]}...")
            return target
        print(
            f"[{label}] Existing {target} has SHA-256 {actual[:12]}... "
            f"(expected {expected[:12]}...); re-downloading"
        )

    print(f"[{label}] Downloading {url}...")
    fd, tmp_name = tempfile.mkstemp(
        prefix=tmp_prefix, suffix=tmp_suffix, dir=str(target.parent)
    )
    os.close(fd)
    tmp_path = Path(tmp_name)
    try:
        with urllib.request.urlopen(url, timeout=timeout) as resp, tmp_path.open("wb") as out:
            shutil.copyfileobj(resp, out)

        actual = verify_expected_sha256(tmp_path, expected, label)
        if validator is not None:
            validator(tmp_path)
        tmp_path.replace(target)
        for stale_name in remove_stale:
            stale = target.parent / stale_name
            if stale.is_file():
                stale.unlink()
                print(f"[{label}] Removed stale {stale.name}")
        print(f"[{label}] Verified {target} (SHA-256 {actual[:12]}...)")
        return target
    except Exception:
        if tmp_path.exists():
            tmp_path.unlink()
        raise


def validate_gigaam_dev_onnx_file(path: Path) -> None:
    """Validate a downloaded GigaAM-Dev ONNX RNN-T file beyond its SHA-256 digest."""
    name = path.name
    if name == "config.json":
        cfg = json.loads(path.read_text(encoding="utf-8"))
        if cfg.get("features_size", 64) != 64:
            raise RuntimeError(f"Unsupported features_size in {path}: {cfg.get('features_size')}")
        if cfg.get("subsampling_factor", 4) != 4:
            raise RuntimeError(
                f"Unsupported subsampling_factor in {path}: {cfg.get('subsampling_factor')}"
            )
        if not isinstance(cfg.get("max_tokens_per_step", 10), int):
            raise RuntimeError(f"Invalid max_tokens_per_step in {path}")
        return
    if name == "vocab.txt":
        lines = [ln for ln in path.read_text(encoding="utf-8").splitlines() if ln.strip()]
        if not any(ln.rsplit(" ", 1)[0] == "<blk>" for ln in lines):
            raise RuntimeError(f"Vocabulary {path} is missing the <blk> blank token")
        return
    if name.endswith(".onnx"):
        if path.stat().st_size == 0:
            raise RuntimeError(f"Downloaded {path.name} is empty")


def download_gigaam_dev_onnx(output_asr_dir: Path) -> None:
    """Download GigaAM-Dev ONNX RNN-T bundle with mandatory strict SHA-256 verification."""
    output_asr_dir.mkdir(parents=True, exist_ok=True)
    for stale_name in STALE_DESKTOP_FILES:
        stale = output_asr_dir / stale_name
        if stale.is_file():
            stale.unlink()
            print(f"[asr] Removed stale {stale.name}")
    for name, digest in GIGAAM_DEV_ONNX_FILES:
        download_verified_file(
            output_asr_dir / name,
            GIGAAM_DEV_ONNX_BASE_URL + name,
            digest,
            f"asr/{name}",
            tmp_prefix="gigaam_dev_",
            tmp_suffix=".tmp",
            timeout=180,
            validator=validate_gigaam_dev_onnx_file,
        )


def download_silero_vad(output_vad_dir: Path, url: str, expected_sha256: str) -> Path:
    """Download official MIT silero_vad.onnx and strictly verify SHA-256 before moving into place."""
    if not expected_sha256.strip():
        # Preserve the documented escape hatch for local experiments, but keep
        # the default release path strictly verified.
        print("[vad] WARNING: empty --silero-sha256 skips digest verification")
        output_vad_dir.mkdir(parents=True, exist_ok=True)
        target = output_vad_dir / "silero_vad.onnx"
        print(f"[vad] Downloading {url}...")
        fd, tmp_name = tempfile.mkstemp(
            prefix="silero_vad_", suffix=".onnx.tmp", dir=str(output_vad_dir)
        )
        os.close(fd)
        tmp_path = Path(tmp_name)
        try:
            with urllib.request.urlopen(url, timeout=60) as resp, tmp_path.open("wb") as out:
                shutil.copyfileobj(resp, out)
            verify_external_data_safe(tmp_path)
            tmp_path.replace(target)
            print(f"[vad] Saved {target} (digest check skipped)")
            return target
        except Exception:
            if tmp_path.exists():
                tmp_path.unlink()
            raise

    target = download_verified_file(
        output_vad_dir / "silero_vad.onnx",
        url,
        expected_sha256,
        "vad",
        tmp_prefix="silero_vad_",
        tmp_suffix=".onnx.tmp",
        validator=verify_external_data_safe,
    )
    return target


def write_sha256sums(output_dir: Path) -> Path:
    """Write SHA256SUMS manifest for all model artifacts under output_dir."""
    entries: list[str] = []
    for path in sorted(output_dir.rglob("*")):
        if not path.is_file() or path.name == "SHA256SUMS":
            continue
        rel = path.relative_to(output_dir).as_posix()
        entries.append(f"{sha256_file(path)}  {rel}")

    manifest = output_dir / "SHA256SUMS"
    manifest.write_text("\n".join(entries) + "\n", encoding="utf-8")
    print(f"[manifest] Wrote {manifest} ({len(entries)} files)")
    return manifest


def verify_sha256sums(output_dir: Path) -> None:
    """Verify GigaAM-Dev ONNX RNN-T / mobile ONNX integrity and SHA256SUMS under output_dir."""
    asr_dir = output_dir / "asr"
    present_desktop = [name for name, _ in GIGAAM_DEV_ONNX_FILES if (asr_dir / name).is_file()]
    if present_desktop:
        missing = [
            name for name, _ in GIGAAM_DEV_ONNX_FILES if not (asr_dir / name).is_file()
        ]
        if missing:
            raise FileNotFoundError(
                f"Incomplete GigaAM-Dev ONNX bundle in {asr_dir}; missing: {', '.join(missing)}"
            )
        for name, digest in GIGAAM_DEV_ONNX_FILES:
            path = asr_dir / name
            actual = verify_expected_sha256(path, digest, f"asr/{name}")
            validate_gigaam_dev_onnx_file(path)
            print(f"[verify] ASR {name} OK ({actual[:12]}...)")

    asr_onnx = asr_dir / "model.onnx"
    if asr_onnx.is_file():
        locs = verify_external_data_safe(asr_onnx)
        print(f"[verify] Mobile ASR ONNX external_data OK: {locs}")

    vad_onnx = output_dir / "vad" / "silero_vad.onnx"
    if vad_onnx.is_file():
        verify_external_data_safe(vad_onnx)
        print("[verify] VAD ONNX guard OK")

    manifest = output_dir / "SHA256SUMS"
    if not manifest.is_file():
        raise FileNotFoundError(f"Missing SHA256SUMS manifest in {output_dir}")

    for raw_line in manifest.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line:
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            raise ValueError(f"Malformed SHA256SUMS line: {raw_line!r}")
        expected_hash, rel_path = parts
        target = (output_dir / rel_path).resolve()
        if output_dir.resolve() not in target.parents:
            raise ValueError(f"Unsafe path in SHA256SUMS: {rel_path!r}")
        if not target.is_file():
            raise FileNotFoundError(f"Missing file referenced by SHA256SUMS: {target}")
        actual = sha256_file(target)
        if actual != expected_hash.lower():
            raise RuntimeError(f"Hash mismatch for {rel_path}: expected {expected_hash}, got {actual}")
        print(f"[verify] OK  {rel_path} ({actual[:12]}...)")


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Clean-room download/export and SHA-256 verification of Push2Text offline models."
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=Path("models"),
        help="Destination directory containing asr/ and vad/ subdirectories (default: ./models)",
    )
    parser.add_argument(
        "--onnx-for-mobile",
        action="store_true",
        help="Export legacy GigaAM-v4 INT8 CTC ONNX into asr/ for mobile builds instead of downloading the desktop GigaAM-Dev ONNX RNN-T bundle",
    )
    parser.add_argument(
        "--model-name",
        default="v4_ctc",
        help="Upstream GigaAM model identifier passed to gigaam.load_model for --onnx-for-mobile (default: v4_ctc)",
    )
    parser.add_argument(
        "--silero-url",
        default=DEFAULT_SILERO_URL,
        help="Upstream MIT silero_vad.onnx download URL",
    )
    parser.add_argument(
        "--silero-sha256",
        default=DEFAULT_SILERO_SHA256,
        help="Expected SHA-256 digest of silero_vad.onnx (empty string skips digest check)",
    )
    parser.add_argument(
        "--skip-asr",
        action="store_true",
        help="Skip ASR model preparation (GigaAM-Dev ONNX download or --onnx-for-mobile export)",
    )
    parser.add_argument(
        "--skip-vad",
        action="store_true",
        help="Skip Silero VAD download",
    )
    parser.add_argument(
        "--verify-only",
        action="store_true",
        help="Verify existing models and SHA256SUMS without exporting or downloading",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    output_dir: Path = args.output_dir

    if args.verify_only:
        verify_sha256sums(output_dir)
        return 0

    output_dir.mkdir(parents=True, exist_ok=True)
    if not args.skip_asr:
        if args.onnx_for_mobile:
            export_gigaam_int8(output_dir / "asr", args.model_name)
        else:
            download_gigaam_dev_onnx(output_dir / "asr")
    if not args.skip_vad:
        download_silero_vad(output_dir / "vad", args.silero_url, args.silero_sha256)

    write_sha256sums(output_dir)
    return 0


if __name__ == "__main__":
    sys.exit(main())
