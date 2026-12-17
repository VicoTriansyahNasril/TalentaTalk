from collections.abc import AsyncIterator

from talentatalk_ai.llm.base import ChatTurn, JsonTask


class GeminiProvider:
    """Google Gemini via the `google-genai` SDK. Connected after M7; use LLM_PROVIDER=fake until then."""

    name = "gemini"

    def __init__(self, api_key: str, model: str) -> None:
        self._api_key = api_key
        self.model = model

    async def stream_reply(self, turns: list[ChatTurn]) -> AsyncIterator[str]:
        raise NotImplementedError("Gemini provider is not connected yet (after M7)")
        yield ""  # pragma: no cover - makes this an async generator

    async def complete_json(self, turns: list[ChatTurn], task: JsonTask) -> str:
        raise NotImplementedError("Gemini provider is not connected yet (after M7)")
