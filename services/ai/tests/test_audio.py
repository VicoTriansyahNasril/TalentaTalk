import pytest
from wavs import tone, wav_bytes

from talentatalk_ai.pronunciation.audio import AudioError, decode_wav


def test_decodes_pcm16_mono():
    clip = decode_wav(wav_bytes(tone(500)))
    assert clip.sample_rate == 16_000
    assert len(clip.samples) == 8000
    assert clip.duration_ms == 500


def test_downmixes_stereo():
    frames = [v for s in tone(100) for v in (s, -s)]
    clip = decode_wav(wav_bytes(frames, channels=2))
    assert len(clip.samples) == 1600
    assert max(abs(s) for s in clip.samples) == 0


@pytest.mark.parametrize(
    "data",
    [b"", b"OggS not a wav", wav_bytes(tone(100), width=1), wav_bytes([])],
)
def test_rejects_unusable_audio(data):
    with pytest.raises(AudioError):
        decode_wav(data)
