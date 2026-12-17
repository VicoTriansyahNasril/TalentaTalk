from collections.abc import AsyncIterator
from dataclasses import dataclass
from typing import Literal, Protocol

JsonTask = Literal["grammar", "summary"]


@dataclass(frozen=True, slots=True)
class ChatTurn:
    role: Literal["user", "assistant", "system"]
    text: str


class LlmUnavailableError(RuntimeError):
    """The LLM backend cannot be reached (maps to gRPC UNAVAILABLE, so the caller retries later)."""


class LlmProvider(Protocol):
    """Stateless chat completion. Callers pass the full history every time."""

    name: str
    model: str

    def stream_reply(self, turns: list[ChatTurn]) -> AsyncIterator[str]:
        """Yield the assistant reply as text deltas."""
        ...

    async def complete_json(self, turns: list[ChatTurn], task: JsonTask) -> str:
        """One non-streamed completion whose answer is a JSON object (see `conversation.prompts`)."""
        ...
