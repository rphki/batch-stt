"""Runs today's Python batch-stt on one recording and writes text, tokens and timings as JSON.

Usage: <old project>/.venv/bin/python scripts/reference.py AUDIO MODEL LANGUAGE OUT.json
"""

import json
import sys
import time
from pathlib import Path

import mlx.core as mx
from batch_stt_mlx.audio import audio_duration_secs
from batch_stt_mlx.settings import Settings
from batch_stt_mlx.transcribe import transcribe_with_retry
from mlx_whisper.audio import N_SAMPLES, log_mel_spectrogram
from mlx_whisper.load_models import load_model
from mlx_whisper.transcribe import ModelHolder

audio, model, language, out = sys.argv[1:]
t0 = time.perf_counter()
ModelHolder.model, ModelHolder.model_path = load_model(model, dtype=mx.float16), model
t1 = time.perf_counter()
# One read of the file; the program itself repeats this for every 90 s chunk.
mx.eval(log_mel_spectrogram(audio, n_mels=ModelHolder.model.dims.n_mels, padding=N_SAMPLES))
t2 = time.perf_counter()
duration = audio_duration_secs(Path(audio))
settings = Settings(model=model, language=language)
t3 = time.perf_counter()
result, attempts = transcribe_with_retry(Path(audio), settings, audio_duration=duration)
t4 = time.perf_counter()
result["timings"] = {
    "audio_duration": duration,
    "load": t1 - t0,
    "audio": t2 - t1,
    "whisper_with_audio": t4 - t3,
    "peak_gb": mx.get_peak_memory() / 1e9,
}
result["attempts"] = attempts
Path(out).write_text(json.dumps(result, ensure_ascii=False, indent=1))
