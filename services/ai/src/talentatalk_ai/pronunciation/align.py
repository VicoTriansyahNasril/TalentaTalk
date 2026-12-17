"""Edit-distance alignment of spoken phonemes against the target sequence."""

from dataclasses import dataclass
from enum import Enum


class Status(Enum):
    CORRECT = "correct"
    SUBSTITUTED = "substituted"
    MISSING = "missing"
    EXTRA = "extra"


@dataclass(frozen=True, slots=True)
class Aligned:
    expected: str
    spoken: str
    status: Status


def align(target: list[str], spoken: list[str]) -> list[Aligned]:
    """Levenshtein alignment. Among equally cheap alignments the one with the most exact matches
    wins, then substitution over deletion over insertion, so results are deterministic."""
    n, m = len(target), len(spoken)
    # cost[i][j] = (edits, -matches) for target[:i] vs spoken[:j]
    cost = [[(0, 0)] * (m + 1) for _ in range(n + 1)]
    for i in range(1, n + 1):
        cost[i][0] = (i, 0)
    for j in range(1, m + 1):
        cost[0][j] = (j, 0)
    for i in range(1, n + 1):
        for j in range(1, m + 1):
            same = target[i - 1] == spoken[j - 1]
            diag = cost[i - 1][j - 1]
            cost[i][j] = min(
                (diag[0] + (0 if same else 1), diag[1] - (1 if same else 0)),
                (cost[i - 1][j][0] + 1, cost[i - 1][j][1]),
                (cost[i][j - 1][0] + 1, cost[i][j - 1][1]),
            )

    out: list[Aligned] = []
    i, j = n, m
    while i > 0 or j > 0:
        if i > 0 and j > 0:
            same = target[i - 1] == spoken[j - 1]
            diag = cost[i - 1][j - 1]
            if cost[i][j] == (diag[0] + (0 if same else 1), diag[1] - (1 if same else 0)):
                status = Status.CORRECT if same else Status.SUBSTITUTED
                out.append(Aligned(target[i - 1], spoken[j - 1], status))
                i, j = i - 1, j - 1
                continue
        if i > 0 and cost[i][j] == (cost[i - 1][j][0] + 1, cost[i - 1][j][1]):
            out.append(Aligned(target[i - 1], "", Status.MISSING))
            i -= 1
        else:
            out.append(Aligned("", spoken[j - 1], Status.EXTRA))
            j -= 1
    out.reverse()
    return out


def score(aligned: list[Aligned]) -> float:
    """100 x correct / (target phonemes + extra phonemes), one decimal."""
    correct = sum(a.status is Status.CORRECT for a in aligned)
    total = len(aligned)  # every target phoneme once, plus each extra phoneme
    return round(100 * correct / total, 1) if total else 0.0
