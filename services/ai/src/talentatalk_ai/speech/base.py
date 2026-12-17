from dataclasses import dataclass
from typing import Protocol


@dataclass(frozen=True, slots=True)
class Transcript:
    text: str
    speech_seconds: float
    words_per_minute: float
    model_version: str


class Transcriber(Protocol):
    """Speech-to-text. `load()` runs once at start-up; `transcribe` is CPU bound (thread pool)."""

    name: str
    model_version: str

    def load(self) -> None: ...

    def transcribe(self, data: bytes, mime_type: str) -> Transcript:
        """Raises `pronunciation.audio.AudioError` for unusable audio."""
        ...


def words_per_minute(text: str, speech_seconds: float) -> float:
    words = len(text.split())
    if not words or speech_seconds <= 0:
        return 0.0
    return round(words * 60 / speech_seconds, 1)
