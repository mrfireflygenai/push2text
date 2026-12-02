# Clean-Room Model Preparation

`Push2Text` distributes only reproducibly exported open-source models built directly from upstream MIT-licensed repositories:

1. **GigaAM-v4 (ASR):**
   * Upstream repository: `https://github.com/salute-developers/GigaAM` / `https://huggingface.co/ai-sage/GigaAM-v4` (MIT License)
   * Target format: ONNX INT8 (`model.onnx`, `model.weights`, `vocab.txt`, `config.yaml`) for CPU execution via ONNX Runtime.
2. **Silero VAD (Voice Activity Detection):**
   * Upstream repository: `https://github.com/snakers4/silero-vad` (MIT License)
   * Target format: `silero_vad.onnx` (~2.2 MB, SHA-256 `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31` for v5.1.2).

Model binaries are excluded from git via `.gitignore` and bundled during release packaging.

## Prerequisites

```bash
python3 -m venv .venv
source .venv/bin/activate
pip install --extra-index-url https://download.pytorch.org/whl/cpu torch torchaudio
pip install onnx "onnxruntime>=1.22.0,<2" sentencepiece hydra-core omegaconf tqdm \
  "git+https://github.com/salute-developers/GigaAM.git"
```

## Export and Verification Usage

```bash
# Export GigaAM-v4 (v4_ctc) INT8 ONNX + download & verify Silero VAD into ./models
python3 scripts/export_models.py --output-dir ./models --model-name v4_ctc

# Download only Silero VAD (skip PyTorch ASR export)
python3 scripts/export_models.py --output-dir ./models --skip-asr

# Verify existing models, external_data path safety, and SHA256SUMS offline
python3 scripts/export_models.py --output-dir ./models --verify-only
```

Expected layout:

```text
models/
├── asr/
│   ├── model.onnx
│   ├── model.weights
│   ├── vocab.txt
│   └── config.yaml
├── vad/
│   └── silero_vad.onnx
└── SHA256SUMS
```
