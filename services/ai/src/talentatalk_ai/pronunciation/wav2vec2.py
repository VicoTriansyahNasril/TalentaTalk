"""Real phoneme recognition with a Wav2Vec2 CTC model (default `bookbot/wav2vec2-ljspeech-gruut`,
the v1 model: English phonemes in gruut's IPA inventory, ~380 MB download on first load).

Heavy dependencies (torch, transformers, numpy) are the optional extra `wav2vec2` and are imported
only in `load()`, so the default (heuristic) configuration never pulls them in. Enable with
`uv sync --extra wav2vec2` and `SCORER_PROVIDER=wav2vec2` (see services/ai/README.md).
"""

import importlib
from typing import Any

from talentatalk_ai.pronunciation.audio import Clip
from talentatalk_ai.pronunciation.ipa import tokenize

MODEL_RATE = 16_000
INSTALL_HINT = "SCORER_PROVIDER=wav2vec2 needs the optional dependencies: run `uv sync --extra wav2vec2`"


class Wav2Vec2Recognizer:
    name = "wav2vec2"

    def __init__(self, model_name: str, device: str = "cpu") -> None:
        self.model_name = model_name
        self.device = device
        self.model_version = f"wav2vec2:{model_name}"
        self._np: Any = None
        self._torch: Any = None
        self._processor: Any = None
        self._model: Any = None

    def load(self) -> None:
        try:
            self._np = importlib.import_module("numpy")
            self._torch = importlib.import_module("torch")
            transformers = importlib.import_module("transformers")
        except ImportError as err:
            raise RuntimeError(INSTALL_HINT) from err
        self._processor = transformers.AutoProcessor.from_pretrained(self.model_name)
        model = transformers.AutoModelForCTC.from_pretrained(self.model_name)
        self._model = model.to(self.device).eval()

    def recognize(self, clip: Clip, target: list[str]) -> list[str]:
        if self._model is None:
            raise RuntimeError("Wav2Vec2Recognizer.load() was not called")
        np, torch = self._np, self._torch
        audio = np.asarray(clip.samples, dtype=np.float32) / 32768.0
        if clip.sample_rate != MODEL_RATE:
            duration = len(audio) / clip.sample_rate
            positions = np.linspace(0, len(audio) - 1, num=max(1, int(duration * MODEL_RATE)))
            audio = np.interp(positions, np.arange(len(audio)), audio).astype(np.float32)
        inputs = self._processor(audio, sampling_rate=MODEL_RATE, return_tensors="pt")
        with torch.inference_mode():
            logits = self._model(inputs.input_values.to(self.device)).logits
        ids = torch.argmax(logits, dim=-1)
        return tokenize(self._processor.batch_decode(ids)[0])
