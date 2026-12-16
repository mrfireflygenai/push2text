# Clean-Room Model Preparation

`Push2Text` distributes only pinned open-source models from upstream MIT-licensed sources:

1. **GigaAM-Dev GGUF (Desktop ASR, default):**
   * Upstream repository: `https://huggingface.co/alesha-pro/GigaAM-Dev-GGUF` (MIT License; community Q8_0 fine-tune based on `ai-sage/GigaAM-v4`)
   * Model file: `GigaAM-Dev-Q8_0.gguf` (~243 MiB, pinned Hugging Face revision)
   * Mandatory strict SHA-256: `058bf20a7e3ad2184b25178aa4ec00fcaf6f7622d4563641521d0e98f6b7448b`
   * Runtime: `transcribe.cpp`/`ggml` (CPU-only, statically linked into desktop builds)
2. **GigaAM-v4 ONNX (Mobile/legacy ASR, optional):**
   * Upstream repository: `https://github.com/salute-developers/GigaAM` / `https://huggingface.co/ai-sage/GigaAM-v4` (MIT License)
   * Target format: ONNX INT8 (`model.onnx`, `model.weights`, `vocab.txt`, `config.yaml`) for CPU execution via ONNX Runtime
   * Prepared only when `--onnx-for-mobile` is passed; desktop release builds no longer require ONNX ASR export.
3. **Silero VAD (Voice Activity Detection):**
   * Upstream repository: `https://github.com/snakers4/silero-vad` (MIT License)
   * Target format: `silero_vad.onnx` (~2.2 MB, SHA-256 `2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f` for v5.1.2).

Model binaries are excluded from git via `.gitignore` (`*.onnx`, `*.weights`, `*.gguf`) and bundled during release packaging.

## Prerequisites

Desktop GGUF download/verification needs only Python 3.10+ (standard library):

```bash
python3 scripts/export_models.py --output-dir ./models
```

The optional `--onnx-for-mobile` export requires PyTorch and GigaAM:

```bash
python3 -m venv .venv
source .venv/bin/activate
pip install --extra-index-url https://download.pytorch.org/whl/cpu torch torchaudio
pip install onnx "onnxruntime>=1.22.0,<2" sentencepiece hydra-core omegaconf tqdm \
  "git+https://github.com/salute-developers/GigaAM.git"
```

## Download, Export and Verification Usage

```bash
# Desktop default: download pinned GigaAM-Dev GGUF (strict SHA-256) + Silero VAD into ./models
python3 scripts/export_models.py --output-dir ./models

# Download only Silero VAD (skip ASR)
python3 scripts/export_models.py --output-dir ./models --skip-asr

# Optional mobile/legacy: export GigaAM-v4 (v4_ctc) INT8 ONNX instead of downloading GGUF
python3 scripts/export_models.py --output-dir ./models --onnx-for-mobile --model-name v4_ctc

# Verify existing models, GGUF/ONNX integrity, external_data safety, and SHA256SUMS offline
python3 scripts/export_models.py --output-dir ./models --verify-only
```

Expected desktop layout:

```text
models/
├── asr/
│   └── GigaAM-Dev-Q8_0.gguf
├── vad/
│   └── silero_vad.onnx
└── SHA256SUMS
```
