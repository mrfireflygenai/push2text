# Clean-Room Model Preparation

`Push2Text` distributes only pinned open-source models from upstream MIT-licensed sources:

1. **GigaAM-Dev ONNX RNN-T (Desktop ASR, default):**
   * Upstream repository: `https://huggingface.co/Valeriy-P/gigaam-dev-onnx` (MIT License; ONNX RNN-T conversion of the GigaAM-Dev fine-tune, encoder derived from `ai-sage/GigaAM-v4`)
   * Model files (pinned Hugging Face revision `a7f0ae4fc7f2d062db156ab7d4e5ba96663f8dfe`):
     * `encoder.int8.onnx` (~235 MiB, SHA-256 `7d9a91d04c996e65f18faeaf3e8d9290b0a9e0fe1a75585b3741c3bdb687eed9`)
     * `decoder.onnx` (~4.4 MiB, SHA-256 `5e3b500594b98b787a0dcb3c81863ab41567cc3ea6c27ccc619f7063cd02af36`)
     * `joint.onnx` (~2.6 MiB, SHA-256 `cfb85e0b0813825d0e6b29faa63fece0239e99c90fac5cb87f21cf0344c24445`)
     * `vocab.txt` (~10 KiB, SHA-256 `4af4f59269ff664ea6a55838b12fa0cb5e07bd5e019202b4d38b3fbc9275e923`)
     * `config.json` (SHA-256 `24fff75ee57b1c33364279eb1187fdc3efe04cdfb4dfdd491dcfcafefacf7068`)
   * Runtime: ONNX Runtime (CPU-only, greedy RNN-T transducer decoding)
2. **GigaAM-v4 ONNX (Mobile/legacy ASR, optional):**
   * Upstream repository: `https://github.com/salute-developers/GigaAM` / `https://huggingface.co/ai-sage/GigaAM-v4` (MIT License)
   * Target format: ONNX INT8 CTC (`model.onnx`, `model.weights`, `vocab.txt`, `config.yaml`) for CPU execution via ONNX Runtime
   * Prepared only when `--onnx-for-mobile` is passed; desktop release builds use the downloaded GigaAM-Dev RNN-T ONNX bundle.
3. **Silero VAD (Voice Activity Detection):**
   * Upstream repository: `https://github.com/snakers4/silero-vad` (MIT License)
   * Target format: `silero_vad.onnx` (~2.2 MB, SHA-256 `2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f` for v5.1.2).

Model binaries are excluded from git via `.gitignore` (`*.onnx`, `*.weights`, `*.gguf`) and bundled during release packaging.

## Prerequisites

Desktop ONNX model download/verification needs only Python 3.10+ (standard library):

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
# Desktop default: download pinned GigaAM-Dev ONNX RNN-T (strict SHA-256 on all files) + Silero VAD into ./models
python3 scripts/export_models.py --output-dir ./models

# Download only Silero VAD (skip ASR)
python3 scripts/export_models.py --output-dir ./models --skip-asr

# Optional mobile/legacy: export GigaAM-v4 (v4_ctc) INT8 CTC ONNX instead of downloading GigaAM-Dev ONNX RNN-T
python3 scripts/export_models.py --output-dir ./models --onnx-for-mobile --model-name v4_ctc

# Verify existing models, ONNX/model integrity, external_data safety, and SHA256SUMS offline
python3 scripts/export_models.py --output-dir ./models --verify-only
```

Expected desktop layout:

```text
models/
├── asr/
│   ├── encoder.int8.onnx
│   ├── decoder.onnx
│   ├── joint.onnx
│   ├── vocab.txt
│   └── config.json
├── vad/
│   └── silero_vad.onnx
└── SHA256SUMS
```
