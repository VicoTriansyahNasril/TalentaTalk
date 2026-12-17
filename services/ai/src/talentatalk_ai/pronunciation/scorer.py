"""PhonemeScorer = recognizer (pluggable) + IPA tokenizer + alignment."""

from dataclasses import dataclass

from talentatalk_ai.pronunciation.align import Aligned, align, score
from talentatalk_ai.pronunciation.audio import AudioError, decode_wav
from talentatalk_ai.pronunciation.base import PhonemeRecognizer
from talentatalk_ai.pronunciation.ipa import tokenize

WAV_MIME_TYPES = {"", "audio/wav", "audio/x-wav", "audio/wave", "audio/vnd.wave"}


class InvalidScoreInputError(ValueError):
    """The request cannot be scored (bad audio or target); maps to INVALID_ARGUMENT."""


@dataclass(frozen=True, slots=True)
class ScoreOutcome:
    score: float
    spoken_ipa: str
    target_ipa: str
    phonemes: list[Aligned]
    model_version: str


class PhonemeScorer:
    def __init__(self, recognizer: PhonemeRecognizer) -> None:
        self.recognizer = recognizer

    def score(self, audio: bytes, mime_type: str, target_text: str, target_ipa: str) -> ScoreOutcome:
        if mime_type.lower() not in WAV_MIME_TYPES:
            raise InvalidScoreInputError(f"unsupported audio type {mime_type!r}; send audio/wav")
        target = tokenize(target_ipa)
        if not target:
            # G2P from target_text (gruut) is not available yet; callers send the item IPA.
            raise InvalidScoreInputError("target_ipa is required")
        try:
            clip = decode_wav(audio)
        except AudioError as err:
            raise InvalidScoreInputError(str(err)) from err
        spoken = self.recognizer.recognize(clip, target)
        aligned = align(target, spoken)
        return ScoreOutcome(
            score=score(aligned),
            spoken_ipa=" ".join(spoken),
            target_ipa=" ".join(target),
            phonemes=aligned,
            model_version=self.recognizer.model_version,
        )
