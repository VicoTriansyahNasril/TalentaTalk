# docker build -t talentatalk-ai services/ai
FROM python:3.13-slim AS base
COPY --from=ghcr.io/astral-sh/uv:latest /uv /usr/local/bin/uv
ENV UV_COMPILE_BYTECODE=1 UV_LINK_MODE=copy PYTHONUNBUFFERED=1
WORKDIR /app
COPY pyproject.toml uv.lock .python-version README.md ./
RUN uv sync --locked --no-dev --no-install-project
COPY src ./src
RUN uv sync --locked --no-dev && useradd --system --uid 10001 app
USER app
ENV AI_GRPC_ADDR=0.0.0.0:50051
EXPOSE 50051
CMD ["/app/.venv/bin/talentatalk-ai"]
