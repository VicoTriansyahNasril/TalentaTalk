from collections.abc import AsyncIterator

from talentatalk_ai.llm.base import ChatTurn


class OllamaProvider:
    """Local Ollama server (development). Implemented in M5."""

    name = "ollama"

    def __init__(self, base_url: str, model: str) -> None:
        self.base_url = base_url.rstrip("/")
        self.model = model

    async def stream_reply(self, turns: list[ChatTurn]) -> AsyncIterator[str]:
        raise NotImplementedError("Ollama provider is implemented in milestone M5")
        yield ""  # pragma: no cover - makes this an async generator
