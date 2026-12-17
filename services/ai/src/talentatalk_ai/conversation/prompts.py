"""Versioned prompts. Bump PROMPT_VERSION whenever the wording or the JSON contract changes."""

from talentatalk_ai.llm.base import ChatTurn

PROMPT_VERSION = "conv-v1"

MAX_HISTORY_TURNS = 40

_CONVERSATION = (
    "You are a friendly English conversation partner for Indonesian professionals practising "
    "spoken English. Reply in simple, natural English in at most three sentences and end with one "
    "follow-up question. Never correct grammar in the reply itself."
)
_INTERVIEW = (
    "You are a professional job interviewer running a mock interview in English. Acknowledge the "
    "candidate's answer in one short sentence, then ask the next question exactly as given. If there "
    "is no next question, thank the candidate and close the interview."
)
_GRAMMAR = (
    "You check one utterance of an English learner. Return only JSON: "
    '{"issues": [{"excerpt": str, "message": str, "suggestion": str}], "comment": str}. '
    "Write message and comment in Indonesian, excerpt and suggestion in English. Ignore missing "
    "punctuation and capitalisation of spoken transcripts only when the text has none at all."
)
_SUMMARY = (
    "You review a finished English practice session. Return only JSON: "
    '{"comment": str, "strengths": [str], "improvements": [str]} written in Indonesian, '
    "at most three strengths and three improvements. For interviews, judge the content of the "
    "answers (structure, examples, relevance) as well as the English."
)


def reply_messages(
    kind: str, context: str, level: str, history: list[ChatTurn], user_text: str, next_question: str
) -> list[ChatTurn]:
    if kind == "interview":
        system = f"{_INTERVIEW}\nInterview context: {context}\n"
        system += f"Next question: {next_question}" if next_question else "Next question: (none - close)"
    else:
        system = f"{_CONVERSATION}\nTopic: {context}"
    if level:
        system += f"\nLevel: {level}"
    turns = [ChatTurn("system", system), *history[-MAX_HISTORY_TURNS:]]
    turns.append(ChatTurn("user", user_text))
    return turns


def grammar_messages(user_text: str) -> list[ChatTurn]:
    return [ChatTurn("system", _GRAMMAR), ChatTurn("user", user_text)]


def summary_messages(kind: str, context: str, history: list[ChatTurn], avg_wpm: float) -> list[ChatTurn]:
    lines = [f"Session kind: {kind}", f"Context: {context}", f"Average WPM: {avg_wpm:.1f}", "Transcript:"]
    for turn in history:
        speaker = "Talent" if turn.role == "user" else "Partner"
        lines.append(f"{speaker}: {turn.text}")
    return [ChatTurn("system", _SUMMARY), ChatTurn("user", "\n".join(lines))]
