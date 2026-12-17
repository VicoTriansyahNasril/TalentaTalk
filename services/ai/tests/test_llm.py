import pytest

from talentatalk_ai.config import Settings
from talentatalk_ai.llm import GeminiProvider, OllamaProvider, build_provider


def test_defaults_to_ollama():
    provider = build_provider(Settings(_env_file=None))
    assert isinstance(provider, OllamaProvider)


def test_gemini_requires_key():
    with pytest.raises(ValueError):
        build_provider(Settings(_env_file=None, llm_provider="gemini", gemini_api_key=""))


def test_gemini_with_key():
    provider = build_provider(Settings(_env_file=None, llm_provider="gemini", gemini_api_key="x"))
    assert isinstance(provider, GeminiProvider)
