# Clean-Room Model Preparation

`Push2Text` distributes only reproducibly exported open-source models built directly from upstream MIT-licensed repositories:

1. **GigaAM-v4 (ASR):**
   * Upstream repository: `https://huggingface.co/ai-sage/GigaAM-v4` (codebase: `https://github.com/salute-developers/GigaAM`, MIT License)
   * Target format: ONNX INT8 (`model.onnx`, `model.weights`, `vocab.txt`, `config.yaml`) for CPU execution via ONNX Runtime.
2. **Silero VAD (Voice Activity Detection):**
   * Upstream repository: `https://github.com/snakers4/silero-vad` (MIT License)
   * Target format: `silero_vad.onnx` (~1.8 MB).

Reproducible export and SHA-256 verification scripts will be added here in Phase 1 / Phase 3. Model binaries are excluded from git via `.gitignore` and bundled during release packaging.
