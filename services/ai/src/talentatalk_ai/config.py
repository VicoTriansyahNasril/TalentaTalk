"""Runtime configuration from environment variables (see repo `.env.example`)."""

from typing import Literal

from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    model_config = SettingsConfigDict(env_file=("../../.env", ".env"), extra="ignore")

    ai_grpc_addr: str = "0.0.0.0:50051"
    llm_provider: Literal["ollama", "gemini"] = "ollama"
    ollama_url: str = "http://localhost:11434"
    ollama_model: str = "llama3.2"
    gemini_api_key: str = ""
    gemini_model: str = "gemini-flash-latest"
    whisper_model: str = "small"
    max_workers: int = 4
