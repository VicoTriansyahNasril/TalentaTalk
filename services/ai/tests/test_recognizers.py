import sys

import pytest
from wavs import silence, tone, wav_bytes

from talentatalk_ai.config import Settings
from talentatalk_ai.pronunciation import (
    HeuristicRecognizer,
    PhonemeScorer,
    Wav2Vec2Recognizer,
    build_recognizer,
)
from talentatalk_ai.pronunciation import wav2vec2 as wav2vec2_module
from talentatalk_ai.pronunciation.audio import decode_wav

TARGET = ["θ", "ɪ", "ŋ", "k"]


def test_heuristic_hears_all_phonemes_in_a_tone():
    clip = decode_wav(wav_bytes(tone(800)))
    assert HeuristicRecognizer().recognize(clip, TARGET) == TARGET


def test_heuristic_marks_silent_windows_missing():
    clip = decode_wav(wav_bytes(tone(400) + silence(400)))
    assert HeuristicRecognizer().recognize(clip, TARGET) == ["θ", "ɪ"]
    outcome = PhonemeScorer(HeuristicRecognizer()).score(wav_bytes(tone(400) + silence(400)), "", "", "θɪŋk")
    assert outcome.score == 50.0
    assert [p.status.value for p in outcome.phonemes] == ["correct", "correct", "missing", "missing"]
    assert outcome.model_version == "heuristic-energy-v1"


def test_heuristic_is_deterministic():
    audio = wav_bytes(silence(200) + tone(600))
    scorer = PhonemeScorer(HeuristicRecognizer())
    assert scorer.score(audio, "audio/wav", "think", "/θɪŋk/") == scorer.score(
        audio, "audio/wav", "think", "/θɪŋk/"
    )


def test_build_recognizer_defaults_to_heuristic():
    assert isinstance(build_recognizer(Settings(_env_file=None)), HeuristicRecognizer)
    selected = build_recognizer(Settings(_env_file=None, scorer_provider="wav2vec2"))
    assert isinstance(selected, Wav2Vec2Recognizer)
    assert selected.model_version == "wav2vec2:bookbot/wav2vec2-ljspeech-gruut"


def test_wav2vec2_is_lazy(monkeypatch):
    recognizer = Wav2Vec2Recognizer("bookbot/wav2vec2-ljspeech-gruut")
    assert "torch" not in sys.modules and "transformers" not in sys.modules

    def missing(name):
        raise ImportError(name)

    monkeypatch.setattr(wav2vec2_module.importlib, "import_module", missing)
    with pytest.raises(RuntimeError, match="uv sync --extra wav2vec2"):
        recognizer.load()
    with pytest.raises(RuntimeError, match="load"):
        recognizer.recognize(decode_wav(wav_bytes(tone(300))), TARGET)
