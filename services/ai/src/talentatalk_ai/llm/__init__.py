"""LLM providers behind one interface; chosen with LLM_PROVIDER."""

from talentatalk_ai.config import Settings
from talentatalk_ai.llm.base import ChatTurn, LlmProvider
from talentatalk_ai.llm.gemini import GeminiProvider
from talentatalk_ai.llm.ollama import OllamaProvider

__all__ = ["ChatTurn", "GeminiProvider", "LlmProvider", "OllamaProvider", "build_provider"]


def build_provider(settings: Settings) -> LlmProvider:
    if settings.llm_provider == "gemini":
        if not settings.gemini_api_key:
            raise ValueError("LLM_PROVIDER=gemini requires GEMINI_API_KEY")
        return GeminiProvider(api_key=settings.gemini_api_key, model=settings.gemini_model)
    return OllamaProvider(base_url=settings.ollama_url, model=settings.ollama_model)
