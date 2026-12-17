from typing import Protocol

from talentatalk_ai.pronunciation.audio import Clip


class PhonemeRecognizer(Protocol):
    """Turns a clip into the phonemes that were actually spoken (IPA tokens).

    Implementations are loaded once at startup (`load`) and must be safe to call from worker
    threads. `target` is the expected sequence; real models ignore it, the heuristic needs it.
    """

    name: str
    model_version: str

    def load(self) -> None: ...

    def recognize(self, clip: Clip, target: list[str]) -> list[str]: ...
