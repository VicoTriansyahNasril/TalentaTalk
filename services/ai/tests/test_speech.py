import sys

import pytest
from wavs import silence, tone, wav_bytes

from talentatalk_ai.config import Settings
from talentatalk_ai.pronunciation.audio import AudioError
from talentatalk_ai.speech import FakeTranscriber, WhisperTranscriber, build_transcriber, words_per_minute
from talentatalk_ai.speech import whisper as whisper_module


def test_silence_has_no_text():
    result = FakeTranscriber().transcribe(wav_bytes(silence(1000)), "audio/wav")
    assert result.text == "" and result.words_per_minute == 0.0
    assert result.model_version == "fake-stt-v1"


def test_speech_gets_placeholder_words_and_wpm():
    result = FakeTranscriber().transcribe(wav_bytes(silence(300) + tone(3000) + silence(300)), "audio/wav")
    assert abs(result.speech_seconds - 3.0) < 0.1
    assert result.text.startswith("This is a placeholder") and result.text.endswith(".")
    assert len(result.text.split()) == 7
    assert result.words_per_minute == pytest.approx(7 * 60 / result.speech_seconds, abs=0.1)


def test_invalid_audio_raises():
    with pytest.raises(AudioError):
        FakeTranscriber().transcribe(b"not a wav", "audio/wav")
    with pytest.raises(AudioError):
        FakeTranscriber().transcribe(wav_bytes(tone(500)), "audio/ogg")


def test_words_per_minute():
    assert words_per_minute("one two three", 1.5) == 120.0
    assert words_per_minute("", 2) == 0.0
    assert words_per_minute("word", 0) == 0.0


def test_defaults_are_fake():
    settings = Settings(_env_file=None)
    assert settings.speech_provider == "fake" and settings.llm_provider == "fake"
    assert isinstance(build_transcriber(settings), FakeTranscriber)


def test_whisper_is_lazy(monkeypatch):
    transcriber = build_transcriber(Settings(_env_file=None, speech_provider="whisper"))
    assert isinstance(transcriber, WhisperTranscriber)
    assert "faster_whisper" not in sys.modules

    def missing(name):
        raise ImportError(name)

    monkeypatch.setattr(whisper_module.importlib, "import_module", missing)
    with pytest.raises(RuntimeError, match="uv sync --extra whisper"):
        transcriber.load()
