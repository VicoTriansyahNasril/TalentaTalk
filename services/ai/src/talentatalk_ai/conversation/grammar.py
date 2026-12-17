"""A small rule set for common learner mistakes.

Used by the deterministic `fake` LLM provider (development, CI, E2E). It is not a grammar
checker; the real provider asks the LLM for structured feedback instead.
"""

import re
from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class GrammarIssue:
    excerpt: str
    message: str
    suggestion: str


_LOWER_I = re.compile(r"(?<![\w'])i(?=\s|'m\b|'ve\b|'ll\b|'d\b|[,.!?]|$)")
_REPEATED = re.compile(r"\b(\w+)\s+\1\b", re.IGNORECASE)
_BE_AGREE = re.compile(r"\b(am|is|are)\s+agree\b", re.IGNORECASE)
_THIRD_DONT = re.compile(r"\b(he|she|it)\s+don't\b", re.IGNORECASE)
_THIRD_HAVE = re.compile(r"\b(he|she|it)\s+have\b(?!\s+(been|to)\b)", re.IGNORECASE)


def check_grammar(text: str) -> list[GrammarIssue]:
    """Issues in reading order (at most one per rule and position)."""
    text = text.strip()
    if not text:
        return []
    found: list[tuple[int, GrammarIssue]] = []
    first = next((c for c in text if c.isalpha()), "")
    if first and first.islower() and not _LOWER_I.match(text):
        word = text.split()[0]
        found.append(
            (0, GrammarIssue(word, "Awali kalimat dengan huruf kapital", word[:1].upper() + word[1:]))
        )
    for m in _LOWER_I.finditer(text):
        found.append(
            (m.start(), GrammarIssue("i", "Kata ganti 'I' selalu ditulis dengan huruf kapital", "I"))
        )
    for m in _REPEATED.finditer(text):
        found.append((m.start(), GrammarIssue(m.group(0), "Ada kata yang berulang", m.group(1))))
    for m in _BE_AGREE.finditer(text):
        found.append(
            (
                m.start(),
                GrammarIssue(m.group(0), "'Agree' adalah kata kerja, tidak memakai am/is/are", "agree"),
            )
        )
    for m in _THIRD_DONT.finditer(text):
        found.append(
            (
                m.start(),
                GrammarIssue(
                    m.group(0), "Subjek orang ketiga tunggal memakai doesn't", f"{m.group(1)} doesn't"
                ),
            )
        )
    for m in _THIRD_HAVE.finditer(text):
        found.append(
            (
                m.start(),
                GrammarIssue(m.group(0), "Subjek orang ketiga tunggal memakai has", f"{m.group(1)} has"),
            )
        )
    if text[-1].isalnum():
        last = text.split()[-1]
        found.append((len(text), GrammarIssue(last, "Akhiri kalimat dengan tanda baca (. ? !)", f"{last}.")))
    found.sort(key=lambda pair: pair[0])
    return [issue for _, issue in found]
