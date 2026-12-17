"""Deterministic LLM stand-in for development, CI and E2E checks (no network, no model).

Replies come from templates chosen by the session kind, the topic or next interview question
(read from the system prompt) and the number of user turns. Grammar feedback uses the rule set
in `conversation.grammar`. `model = fake-llm-v1` marks every result as a test-mode result.
"""

import asyncio
import json
import re
from collections.abc import AsyncIterator

from talentatalk_ai.conversation.grammar import check_grammar
from talentatalk_ai.llm.base import ChatTurn, JsonTask

_FOLLOW_UPS = (
    "What do you find most interesting about {topic}?",
    "Can you give me a concrete example from your work?",
    "How would you explain that to a new colleague?",
    "What challenges have you faced with {topic}?",
    "What would you like to improve next?",
)
_ACKS = ("Thanks for sharing.", "That makes sense.", "Interesting point.", "Good answer.")


def _field(system: str, name: str) -> str:
    m = re.search(rf"^{name}: (.*)$", system, re.MULTILINE)
    return m.group(1).strip() if m else ""


class FakeLlmProvider:
    name = "fake"
    model = "fake-llm-v1"

    def __init__(self, delay_ms: int = 0) -> None:
        self.delay = delay_ms / 1000

    def reply_text(self, turns: list[ChatTurn]) -> str:
        system = next((t.text for t in turns if t.role == "system"), "")
        user_turns = sum(1 for t in turns if t.role == "user")
        ack = _ACKS[(user_turns - 1) % len(_ACKS)]
        if "Interview context:" in system:
            question = _field(system, "Next question")
            if not question or question.startswith("(none"):
                return "Thank you, that was the last question. You can end the session to see your feedback."
            return f"{ack} Next question: {question}"
        topic = _field(system, "Topic").split(" - ")[0] or "this topic"
        follow_up = _FOLLOW_UPS[(user_turns - 1) % len(_FOLLOW_UPS)].format(topic=topic)
        return f"{ack} {follow_up}"

    async def stream_reply(self, turns: list[ChatTurn]) -> AsyncIterator[str]:
        words = self.reply_text(turns).split(" ")
        for i, word in enumerate(words):
            await asyncio.sleep(self.delay)
            yield word if i == len(words) - 1 else word + " "

    async def complete_json(self, turns: list[ChatTurn], task: JsonTask) -> str:
        text = turns[-1].text if turns else ""
        if task == "grammar":
            issues = check_grammar(text)
            comment = (
                "Bagus! Tidak ada kesalahan tata bahasa yang terdeteksi."
                if not issues
                else f"Ada {len(issues)} hal yang bisa diperbaiki."
            )
            return json.dumps(
                {
                    "issues": [
                        {"excerpt": i.excerpt, "message": i.message, "suggestion": i.suggestion}
                        for i in issues
                    ],
                    "comment": comment,
                }
            )
        return json.dumps(self._summary(text))

    @staticmethod
    def _summary(transcript: str) -> dict:
        answers = [line[len("Talent: ") :] for line in transcript.splitlines() if line.startswith("Talent: ")]
        wpm_match = re.search(r"^Average WPM: ([\d.]+)$", transcript, re.MULTILINE)
        avg_wpm = float(wpm_match.group(1)) if wpm_match else 0.0
        issues = sum(len(check_grammar(a)) for a in answers)
        words = sum(len(a.split()) for a in answers) / len(answers) if answers else 0
        strengths = [f"Menyelesaikan {len(answers)} giliran bicara"] if answers else []
        improvements = []
        if 100 <= avg_wpm <= 160:
            strengths.append(f"Kecepatan bicara sudah alami ({avg_wpm:.0f} WPM)")
        elif avg_wpm > 0:
            improvements.append(f"Latih kelancaran: kecepatan bicara {avg_wpm:.0f} WPM (target 100-160)")
        if answers and words < 12:
            improvements.append("Berikan jawaban yang lebih panjang dengan contoh konkret")
        if issues:
            improvements.append(f"Perhatikan tata bahasa: {issues} masalah ditemukan")
        elif answers:
            strengths.append("Tidak ada kesalahan tata bahasa yang terdeteksi")
        comment = (
            "Sesi selesai tanpa jawaban."
            if not answers
            else "Sesi latihan selesai. Lihat catatan di bawah ini."
        )
        return {"comment": comment, "strengths": strengths[:3], "improvements": improvements[:3]}
