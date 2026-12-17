"""Runtime configuration from environment variables (see repo `.env.example`)."""

from typing import Literal

from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    model_config = SettingsConfigDict(env_file=("../../.env", ".env"), extra="ignore")

    ai_grpc_addr: str = "0.0.0.0:50051"
    # LLM for conversation/interview: "fake" (deterministic placeholder, default), "ollama" or "gemini"
    # (both connected after M7).
    llm_provider: Literal["fake", "ollama", "gemini"] = "fake"
    fake_llm_delay_ms: int = 40
    ollama_url: str = "http://localhost:11434"
    ollama_model: str = "llama3.2"
    gemini_api_key: str = ""
    gemini_model: str = "gemini-flash-latest"
    # Speech-to-text: "fake" (placeholder, default) or "whisper" (faster-whisper, optional extra).
    speech_provider: Literal["fake", "whisper"] = "fake"
    whisper_model: str = "small"
    whisper_device: str = "cpu"
    # Pronunciation scoring: "heuristic" (placeholder, no model) or "wav2vec2" (real model, optional extra).
    scorer_provider: Literal["heuristic", "wav2vec2"] = "heuristic"
    wav2vec2_model: str = "bookbot/wav2vec2-ljspeech-gruut"
    wav2vec2_device: str = "cpu"
    heuristic_silence_rms: int = 500
    max_workers: int = 4
