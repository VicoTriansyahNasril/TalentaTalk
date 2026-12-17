"""Deterministic transcriber stand-in (development, CI, E2E). It does NOT recognise speech.

Speech time is measured from the energy of 30 ms frames; the text is placeholder words at about
2.2 words per second of speech, so WPM and the rest of the pipeline behave realistically.
`model_version = fake-stt-v1` marks the result as test mode.
"""

import math

from talentatalk_ai.pronunciation.audio import AudioError, decode_wav
from talentatalk_ai.speech.base import Transcript, words_per_minute

_WORDS = (
    "this is a placeholder transcript from the test speech provider "
    "used while the real speech recognition model is not installed"
).split()
FRAME_MS = 30
MIN_SPEECH_SECONDS = 0.2
WORDS_PER_SECOND = 2.2


class FakeTranscriber:
    name = "fake"
    model_version = "fake-stt-v1"

    def __init__(self, silence_rms: int = 500) -> None:
        self.silence_rms = silence_rms

    def load(self) -> None:
        """Nothing to load."""

    def transcribe(self, data: bytes, mime_type: str) -> Transcript:
        if mime_type and mime_type not in ("audio/wav", "audio/x-wav", "audio/wave"):
            raise AudioError(f"unsupported audio type {mime_type}")
        clip = decode_wav(data)
        frame = max(1, clip.sample_rate * FRAME_MS // 1000)
        voiced = 0
        for start in range(0, len(clip.samples), frame):
            window = clip.samples[start : start + frame]
            if math.sqrt(sum(s * s for s in window) / len(window)) >= self.silence_rms:
                voiced += 1
        seconds = round(voiced * FRAME_MS / 1000, 2)
        if seconds < MIN_SPEECH_SECONDS:
            return Transcript("", seconds, 0.0, self.model_version)
        count = max(1, round(seconds * WORDS_PER_SECOND))
        words = [_WORDS[i % len(_WORDS)] for i in range(count)]
        text = " ".join(words)
        text = text[0].upper() + text[1:] + "."
        return Transcript(text, seconds, words_per_minute(text, seconds), self.model_version)
