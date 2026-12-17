"""LLM providers behind one interface; chosen with LLM_PROVIDER (default `fake`)."""

from talentatalk_ai.config import Settings
from talentatalk_ai.llm.base import ChatTurn, JsonTask, LlmProvider, LlmUnavailableError
from talentatalk_ai.llm.fake import FakeLlmProvider
from talentatalk_ai.llm.gemini import GeminiProvider
from talentatalk_ai.llm.ollama import OllamaProvider

__all__ = [
    "ChatTurn",
    "FakeLlmProvider",
    "GeminiProvider",
    "JsonTask",
    "LlmProvider",
    "LlmUnavailableError",
    "OllamaProvider",
    "build_provider",
]


def build_provider(settings: Settings) -> LlmProvider:
    if settings.llm_provider == "gemini":
        if not settings.gemini_api_key:
            raise ValueError("LLM_PROVIDER=gemini requires GEMINI_API_KEY")
        return GeminiProvider(api_key=settings.gemini_api_key, model=settings.gemini_model)
    if settings.llm_provider == "ollama":
        return OllamaProvider(base_url=settings.ollama_url, model=settings.ollama_model)
    return FakeLlmProvider(delay_ms=settings.fake_llm_delay_ms)
