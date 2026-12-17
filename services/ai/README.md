# services/ai

Service inferensi AI TalentaTalk (Python 3.13, gRPC, **stateless**: tidak punya akses database).

- `uv sync` lalu `uv run talentatalk-ai` (port `AI_GRPC_ADDR`, default 50051)
- `uv run pytest`, `uv run ruff check . && uv run ruff format --check .`
- Stub gRPC di `src/talentatalk_ai/proto` dihasilkan dari `contracts/proto`: `./scripts/gen_proto.sh`
