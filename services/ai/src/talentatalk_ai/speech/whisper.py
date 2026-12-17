"""faster-whisper transcriber (SPEECH_PROVIDER=whisper). Not installed by default.

`faster_whisper` is imported lazily in `load()`, so the default configuration and the tests
never import it or download a model. Install with `uv sync --extra whisper`.
"""

import importlib
import io
from typing import Any

from talentatalk_ai.pronunciation.audio import AudioError
from talentatalk_ai.speech.base import Transcript, words_per_minute


class WhisperTranscriber:
    name = "whisper"

    def __init__(self, model_size: str = "small", device: str = "cpu") -> None:
        self.model_size = model_size
        self.device = device
        self.model_version = f"faster-whisper:{model_size}"
        self._model: Any = None

    def load(self) -> None:
        try:
            faster_whisper = importlib.import_module("faster_whisper")
        except ImportError as err:
            raise RuntimeError("SPEECH_PROVIDER=whisper needs `uv sync --extra whisper`") from err
        self._model = faster_whisper.WhisperModel(  # pragma: no cover - needs the model
            self.model_size, device=self.device, compute_type="int8"
        )

    def transcribe(self, data: bytes, mime_type: str) -> Transcript:  # pragma: no cover - needs the model
        if self._model is None:
            raise RuntimeError("WhisperTranscriber.load() was not called")
        try:
            segments, _info = self._model.transcribe(io.BytesIO(data), language="en", vad_filter=True)
            segments = list(segments)
        except Exception as err:
            raise AudioError(f"cannot transcribe audio: {err}") from err
        text = " ".join(s.text.strip() for s in segments).strip()
        seconds = round(sum(max(0.0, s.end - s.start) for s in segments), 2)
        return Transcript(text, seconds, words_per_minute(text, seconds), self.model_version)
