import pytest

from talentatalk_ai.config import Settings
from talentatalk_ai.llm import FakeLlmProvider, GeminiProvider, OllamaProvider, build_provider


def test_defaults_to_fake():
    provider = build_provider(Settings(_env_file=None))
    assert isinstance(provider, FakeLlmProvider)
    assert provider.model == "fake-llm-v1"


def test_ollama_when_selected():
    assert isinstance(build_provider(Settings(_env_file=None, llm_provider="ollama")), OllamaProvider)


def test_gemini_requires_key():
    with pytest.raises(ValueError):
        build_provider(Settings(_env_file=None, llm_provider="gemini", gemini_api_key=""))


def test_gemini_with_key():
    provider = build_provider(Settings(_env_file=None, llm_provider="gemini", gemini_api_key="x"))
    assert isinstance(provider, GeminiProvider)
