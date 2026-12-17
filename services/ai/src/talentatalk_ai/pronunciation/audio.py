"""WAV decoding with the standard library (no numpy/soundfile needed for the default provider)."""

import io
import wave
from array import array
from dataclasses import dataclass


class AudioError(ValueError):
    """The audio cannot be used for scoring (maps to gRPC INVALID_ARGUMENT)."""


@dataclass(frozen=True, slots=True)
class Clip:
    samples: array  # signed 16-bit mono
    sample_rate: int

    @property
    def duration_ms(self) -> int:
        return len(self.samples) * 1000 // self.sample_rate if self.sample_rate else 0


def decode_wav(data: bytes) -> Clip:
    try:
        with wave.open(io.BytesIO(data), "rb") as w:
            channels, width, rate = w.getnchannels(), w.getsampwidth(), w.getframerate()
            frames = w.readframes(w.getnframes())
    except (wave.Error, EOFError) as err:
        raise AudioError(f"not a readable WAV file: {err}") from err
    if width != 2:
        raise AudioError("only 16-bit PCM WAV is supported")
    if channels < 1 or rate <= 0:
        raise AudioError("invalid WAV header")
    pcm = array("h")
    pcm.frombytes(frames[: len(frames) - len(frames) % 2])
    if channels > 1:
        pcm = array("h", (sum(pcm[i : i + channels]) // channels for i in range(0, len(pcm), channels)))
    if not pcm:
        raise AudioError("audio is empty")
    return Clip(samples=pcm, sample_rate=rate)
