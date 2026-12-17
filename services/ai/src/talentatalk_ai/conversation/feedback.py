"""Parses the JSON the LLM returns for grammar feedback and session summaries (defensively)."""

import json
import re
from dataclasses import dataclass, field

from talentatalk_ai.conversation.grammar import GrammarIssue

MAX_ISSUES = 10
MAX_ITEMS = 3
MAX_TEXT = 500

_FENCE = re.compile(r"^```(?:json)?\s*|\s*```$")


@dataclass(frozen=True, slots=True)
class ParsedFeedback:
    issues: list[GrammarIssue] = field(default_factory=list)
    comment: str = ""


@dataclass(frozen=True, slots=True)
class ParsedSummary:
    comment: str = ""
    strengths: list[str] = field(default_factory=list)
    improvements: list[str] = field(default_factory=list)


def _load(raw: str) -> dict:
    try:
        data = json.loads(_FENCE.sub("", raw.strip()))
    except (json.JSONDecodeError, TypeError):
        return {}
    return data if isinstance(data, dict) else {}


def _text(value: object) -> str:
    return value.strip()[:MAX_TEXT] if isinstance(value, str) else ""


def parse_feedback(raw: str) -> ParsedFeedback:
    data = _load(raw)
    issues = []
    for item in data.get("issues") or []:
        if not isinstance(item, dict):
            continue
        issue = GrammarIssue(
            _text(item.get("excerpt")), _text(item.get("message")), _text(item.get("suggestion"))
        )
        if issue.message:
            issues.append(issue)
    return ParsedFeedback(issues=issues[:MAX_ISSUES], comment=_text(data.get("comment")))


def parse_summary(raw: str) -> ParsedSummary:
    data = _load(raw)

    def items(key: str) -> list[str]:
        values = data.get(key)
        if not isinstance(values, list):
            return []
        return [t for t in (_text(v) for v in values) if t][:MAX_ITEMS]

    return ParsedSummary(
        comment=_text(data.get("comment")), strengths=items("strengths"), improvements=items("improvements")
    )
