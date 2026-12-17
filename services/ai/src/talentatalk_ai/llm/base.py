from collections.abc import AsyncIterator
from dataclasses import dataclass
from typing import Literal, Protocol


@dataclass(frozen=True, slots=True)
class ChatTurn:
    role: Literal["user", "assistant", "system"]
    text: str


class LlmProvider(Protocol):
    """Stateless chat completion. Callers pass the full history every time."""

    name: str
    model: str

    def stream_reply(self, turns: list[ChatTurn]) -> AsyncIterator[str]:
        """Yield the assistant reply as text deltas."""
        ...
