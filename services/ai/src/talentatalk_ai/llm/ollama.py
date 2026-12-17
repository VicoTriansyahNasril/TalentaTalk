from collections.abc import AsyncIterator

from talentatalk_ai.llm.base import ChatTurn, JsonTask


class OllamaProvider:
    """Local Ollama server (development). Connected after M7; use LLM_PROVIDER=fake until then."""

    name = "ollama"

    def __init__(self, base_url: str, model: str) -> None:
        self.base_url = base_url.rstrip("/")
        self.model = model

    async def stream_reply(self, turns: list[ChatTurn]) -> AsyncIterator[str]:
        raise NotImplementedError("Ollama provider is not connected yet (after M7)")
        yield ""  # pragma: no cover - makes this an async generator

    async def complete_json(self, turns: list[ChatTurn], task: JsonTask) -> str:
        raise NotImplementedError("Ollama provider is not connected yet (after M7)")
