# CLAUDE.md

Project context for AI agents working in this repository.

## Overview
TalentaTalk v2: AI-assisted English practice (pronunciation + conversation/interview) for "talents",
organised in organizations. Rebuild of a Flutter + React + FastAPI v1. Design source of truth:
`docs/superpowers/specs/2026-12-17-talentatalk-design.md` (Indonesian). Current milestone: M1 (orgs & auth) done; plan in `docs/superpowers/plans/2026-12-17-m1-orgs-auth.md`.

## Architecture
- `apps/mobile` — Flutter talent app. Feature-first: `lib/features/<feature>/{data,presentation}`,
  state with flutter_bloc (Cubit/Bloc), routing go_router, HTTP dio, tokens in flutter_secure_storage.
- `apps/admin` — React 19 + TS + Vite + MUI admin. Server state with TanStack Query, forms RHF + Zod,
  typed HTTP via openapi-fetch using `src/api/schema.d.ts` generated from `contracts/openapi.json`.
- `services/api` — Rust (Axum 0.8, Tokio, SQLx/Postgres 18, tonic client). Owns ALL data, auth,
  the job queue (`jobs` table, `FOR UPDATE SKIP LOCKED`) and calls the AI service over gRPC.
- `services/ai` — Python 3.13 gRPC server (grpc.aio). Stateless inference only:
  Pronunciation.Score (Wav2vec2 ONNX + gruut), Speech.Transcribe (faster-whisper),
  Conversation.Reply (LLM via `LlmProvider`: Gemini or Ollama).
- `contracts/` — `openapi.json` (exported from utoipa; do not hand-edit) and `proto/ai/v1/*.proto`.
- `infra/docker-compose.yml` — Postgres 18 (:55433), Redis 8 (:56380), RustFS S3 (:9200/:9201),
  optional Ollama (`llm` profile). Compose project name is always `talentatalk`.

## Conventions
- Code identifiers and commit messages in English (Conventional Commits); docs/UI copy in Indonesian.
- NEVER add Co-Authored-By or any AI attribution to commits.
- API: versioned under `/v1`, errors as RFC 9457 problem+json, cursor pagination, UUIDv7 ids
  (`uuidv7()` default), `timestamptz` everywhere.
- Every endpoint authenticated except `/health`, `/ready`, login, refresh and logout.
- Auth: ES256 access JWT (15 min; `sub`, `oid`, `role` = talent | org_admin | platform_admin).
  Refresh tokens are opaque, stored as SHA-256, rotated on every use; reuse of a rotated token revokes
  the whole family. Mobile sends/receives them in the JSON body (`X-Client: mobile`, the default);
  web uses the HttpOnly `tt_refresh` cookie (Path=/v1/auth) with `X-Client: web`.
- Every `#[utoipa::path]` needs a unique `operation_id` (a test enforces it); generated clients key on it.
- After changing API routes/schemas: `just gen-api` and commit `contracts/openapi.json` + admin schema.
- After changing `.proto`: `just gen-proto`; proto changes must be backward compatible.

## Build, run, test
- `cp .env.example .env`, `just gen-jwt-key` (paste into .env), then `just up`, `just dev-ai`,
  `just dev-api`, `just dev-admin`, `just dev-mobile`. `just seed-admin` creates the first platform admin.
- API integration tests need Postgres + Redis (`just up`); each test creates its own database and uses
  login role `tt_test_app`. Override with `TEST_DATABASE_URL` / `TEST_REDIS_URL`.
- `just test` (cargo test, pytest, vitest, flutter test) and `just lint` (clippy -D warnings, ruff,
  oxlint + tsc, flutter analyze). Run both before committing.
- Rust toolchain lives under `/opt/homebrew/opt/rustup/bin` (rustup via Homebrew).

## Risky / sensitive areas
- Multi-tenancy: every org-owned row has `organization_id`; isolation is enforced in the API (JWT
  `oid` claim) AND by Postgres Row-Level Security. Never bypass either.
  - The API connects as `talentatalk_app` (member of `app_runtime`; not owner, no BYPASSRLS).
    Migrations run as the owner via `MIGRATION_DATABASE_URL`. Roles come from `infra/postgres/roles.sql`.
  - Org-scoped work goes through `db::scoped(pool, &auth)` which sets `app.org_id`/`app.user_id`
    transaction-locally. Cross-org (platform admin) work goes through `db::platform(...)`, which does
    `SET LOCAL ROLE app_platform`, and MUST write an `audit_logs` row via `db::audit`.
  - Pre-auth lookups (login, refresh, email uniqueness) use the SECURITY DEFINER functions in the
    migrations; don't add new ones without a reason, and never return password hashes to callers
    other than login.
- Migrations are owned by `services/api/migrations` (sqlx). Only additive changes once released
  (old mobile versions stay in the wild). Never edit an applied migration.
- The AI service must stay stateless: no DB access, no credentials besides the LLM key, no session
  memory (callers send full history).
- Secrets only via environment (`.env` is git-ignored). Gemini free tier is rate limited and its data
  is used by Google — not for production.
- Audio uploads: enforce size/duration/MIME limits at the API before storing or forwarding.

## How agents should work here
- Discovery-first: read the design doc and the relevant component before changing code.
- Keep changes in scope; state what is out of scope; verify end-to-end (`just test`, `just lint`, and
  run the affected service).
- Prefer the smallest viable change.
