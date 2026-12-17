from collections.abc import AsyncIterator

from talentatalk_ai.llm.base import ChatTurn


class GeminiProvider:
    """Google Gemini via the `google-genai` SDK. Implemented in M5."""

    name = "gemini"

    def __init__(self, api_key: str, model: str) -> None:
        self._api_key = api_key
        self.model = model

    async def stream_reply(self, turns: list[ChatTurn]) -> AsyncIterator[str]:
        raise NotImplementedError("Gemini provider is implemented in milestone M5")
        yield ""  # pragma: no cover - makes this an async generator
