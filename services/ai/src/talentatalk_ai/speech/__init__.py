"""Speech-to-text behind one interface (`Transcriber`), chosen with SPEECH_PROVIDER:
`fake` (default, deterministic, no model) or `whisper` (faster-whisper, optional extra)."""

from talentatalk_ai.config import Settings
from talentatalk_ai.speech.base import Transcriber, Transcript, words_per_minute
from talentatalk_ai.speech.fake import FakeTranscriber
from talentatalk_ai.speech.whisper import WhisperTranscriber

__all__ = [
    "FakeTranscriber",
    "Transcriber",
    "Transcript",
    "WhisperTranscriber",
    "build_transcriber",
    "words_per_minute",
]


def build_transcriber(settings: Settings) -> Transcriber:
    """Builds (does not load) the configured transcriber."""
    if settings.speech_provider == "whisper":
        return WhisperTranscriber(model_size=settings.whisper_model, device=settings.whisper_device)
    return FakeTranscriber(silence_rms=settings.heuristic_silence_rms)
