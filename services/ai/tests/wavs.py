"""In-memory WAV generators for tests (no audio fixtures in the repo)."""

import io
import math
import struct
import wave


def wav_bytes(samples: list[int], sample_rate: int = 16_000, channels: int = 1, width: int = 2) -> bytes:
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(channels)
        w.setsampwidth(width)
        w.setframerate(sample_rate)
        if width == 2:
            w.writeframes(struct.pack(f"<{len(samples)}h", *samples))
        else:
            w.writeframes(bytes((s >> 8) + 128 for s in samples))
    return buf.getvalue()


def tone(ms: int, sample_rate: int = 16_000, amplitude: int = 8000) -> list[int]:
    n = sample_rate * ms // 1000
    return [int(math.sin(2 * math.pi * 220 * i / sample_rate) * amplitude) for i in range(n)]


def silence(ms: int, sample_rate: int = 16_000) -> list[int]:
    return [0] * (sample_rate * ms // 1000)
