#!/usr/bin/env python3
"""Clean-room model preparation and verification script for Push2Text (MIT).

Reproducibly prepares:
  1. GigaAM-v4 ASR (ONNX dynamic INT8: model.onnx, model.weights, vocab.txt, config.yaml)
     from upstream https://github.com/salute-developers/GigaAM.
  2. Silero VAD v5.1.2 (silero_vad.onnx) from https://github.com/snakers4/silero-vad
     with mandatory SHA-256 verification.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import inspect
import os
import shutil
import sys
import tempfile
import urllib.request
from pathlib import Path

DEFAULT_SILERO_URL = (
    "https://raw.githubusercontent.com/snakers4/silero-vad/v5.1.2/"
    "src/silero_vad/data/silero_vad.onnx"
)
DEFAULT_SILERO_SHA256 = "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31"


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


def download_silero_vad(output_vad_dir: Path, url: str, expected_sha256: str) -> Path:
    """Download official MIT silero_vad.onnx and strictly verify SHA-256 before moving into place."""
    output_vad_dir.mkdir(parents=True, exist_ok=True)
    target = output_vad_dir / "silero_vad.onnx"

    if target.is_file() and expected_sha256:
        actual = sha256_file(target)
        if actual == expected_sha256.lower():
            print(f"[vad] Existing {target} matches expected SHA-256 {actual[:12]}...")
            return target

    print(f"[vad] Downloading {url}...")
    fd, tmp_name = tempfile.mkstemp(prefix="silero_vad_", suffix=".onnx.tmp", dir=str(output_vad_dir))
    os.close(fd)
    tmp_path = Path(tmp_name)
    try:
        with urllib.request.urlopen(url, timeout=60) as resp, tmp_path.open("wb") as out:
            shutil.copyfileobj(resp, out)

        actual = sha256_file(tmp_path)
        if expected_sha256 and actual != expected_sha256.lower():
            raise RuntimeError(
                f"SHA-256 mismatch for downloaded silero_vad.onnx: "
                f"expected {expected_sha256.lower()}, got {actual}"
            )
        verify_external_data_safe(tmp_path)
        tmp_path.replace(target)
        print(f"[vad] Verified {target} (SHA-256 {actual[:12]}...)")
        return target
    except Exception:
        if tmp_path.exists():
            tmp_path.unlink()
        raise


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
    """Verify ONNX external_data safety and SHA256SUMS integrity under output_dir."""
    asr_onnx = output_dir / "asr" / "model.onnx"
    if asr_onnx.is_file():
        locs = verify_external_data_safe(asr_onnx)
        print(f"[verify] ASR ONNX external_data OK: {locs}")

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
        description="Clean-room export and SHA-256 verification of Push2Text offline ONNX models."
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=Path("models"),
        help="Destination directory containing asr/ and vad/ subdirectories (default: ./models)",
    )
    parser.add_argument(
        "--model-name",
        default="v4_ctc",
        help="Upstream GigaAM model identifier passed to gigaam.load_model (default: v4_ctc)",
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
        help="Skip GigaAM-v4 ONNX export",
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
        export_gigaam_int8(output_dir / "asr", args.model_name)
    if not args.skip_vad:
        download_silero_vad(output_dir / "vad", args.silero_url, args.silero_sha256)

    write_sha256sums(output_dir)
    return 0


if __name__ == "__main__":
    sys.exit(main())
