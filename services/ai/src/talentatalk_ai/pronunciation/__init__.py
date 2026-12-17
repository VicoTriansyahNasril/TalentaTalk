"""Pronunciation scoring: IPA tokenizer, alignment, WAV decoding and phoneme recognizers.

Recognizers sit behind one interface (`PhonemeRecognizer`) and are chosen with SCORER_PROVIDER,
like the LLM providers: `heuristic` (default, deterministic, no model) or `wav2vec2` (real model,
optional extra, imported lazily).
"""

from talentatalk_ai.config import Settings
from talentatalk_ai.pronunciation.base import PhonemeRecognizer
from talentatalk_ai.pronunciation.heuristic import HeuristicRecognizer
from talentatalk_ai.pronunciation.scorer import InvalidScoreInputError, PhonemeScorer, ScoreOutcome
from talentatalk_ai.pronunciation.wav2vec2 import Wav2Vec2Recognizer

__all__ = [
    "HeuristicRecognizer",
    "InvalidScoreInputError",
    "PhonemeRecognizer",
    "PhonemeScorer",
    "ScoreOutcome",
    "Wav2Vec2Recognizer",
    "build_recognizer",
]


def build_recognizer(settings: Settings) -> PhonemeRecognizer:
    """Builds (does not load) the configured recognizer."""
    if settings.scorer_provider == "wav2vec2":
        return Wav2Vec2Recognizer(model_name=settings.wav2vec2_model, device=settings.wav2vec2_device)
    return HeuristicRecognizer(silence_rms=settings.heuristic_silence_rms)
