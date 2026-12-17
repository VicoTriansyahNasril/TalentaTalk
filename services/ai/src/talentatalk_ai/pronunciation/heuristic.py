"""Deterministic placeholder recognizer for development, CI and E2E checks (no model download).

It does NOT recognise speech. It splits the clip into one window per target phoneme and treats a
window as "spoken correctly" when it carries energy and as missing when it is silent. Results are
marked with `model_version = heuristic-energy-v1` so they can never be mistaken for real scores.
"""

import math

from talentatalk_ai.pronunciation.audio import Clip


class HeuristicRecognizer:
    name = "heuristic"
    model_version = "heuristic-energy-v1"

    def __init__(self, silence_rms: int = 500) -> None:
        self.silence_rms = silence_rms

    def load(self) -> None:
        """Nothing to load."""

    def recognize(self, clip: Clip, target: list[str]) -> list[str]:
        n, k = len(clip.samples), len(target)
        if not n or not k:
            return []
        spoken: list[str] = []
        for i, phoneme in enumerate(target):
            window = clip.samples[i * n // k : (i + 1) * n // k]
            if window and math.sqrt(sum(s * s for s in window) / len(window)) >= self.silence_rms:
                spoken.append(phoneme)
        return spoken
