# CLAUDE.md

Project context for AI agents working in this repository.

## Overview
TalentaTalk v2: AI-assisted English practice (pronunciation + conversation/interview) for "talents",
organised in organizations. Rebuild of a Flutter + React + FastAPI v1. Design source of truth:
`docs/superpowers/specs/2026-12-17-talentatalk-design.md` (Indonesian). M1 (orgs & auth) done (`docs/superpowers/plans/2026-12-17-m1-orgs-auth.md`). M2 (materials) done
(`docs/superpowers/plans/2026-12-17-m2-materials.md`; DB-backed API tests and the E2E curl check pass).
M3 (pronunciation scoring) done (`docs/superpowers/plans/2026-12-17-m3-pronunciation-scoring.md`).
M4 (pre-test & exams) done (`docs/superpowers/plans/2026-12-17-m4-pretest-exams.md`).
M5 (conversation & interview) done (`docs/superpowers/plans/2026-12-17-m5-conversation-interview.md`).
M6 (profile, history, dashboard) done (`docs/superpowers/plans/2026-12-17-m6-profile-history-dashboard.md`).
M7 (hardening) done (`docs/superpowers/plans/2026-12-17-m7-hardening.md`). All §8 milestones are done;
next is wiring real AI providers and production S3 (still fakes/placeholders).

## Architecture
- `apps/mobile` — Flutter talent app. Feature-first: `lib/features/<feature>/{data,presentation}`,
  state with flutter_bloc (Cubit/Bloc), routing go_router, HTTP dio, tokens in flutter_secure_storage.
- `apps/admin` — React 19 + TS + Vite + MUI admin. Server state with TanStack Query, forms RHF + Zod,
  typed HTTP via openapi-fetch using `src/api/schema.d.ts` generated from `contracts/openapi.json`.
- `services/api` — Rust (Axum 0.8, Tokio, SQLx/Postgres 18, tonic client). Owns ALL data, auth,
  the job queue (`jobs` table, `FOR UPDATE SKIP LOCKED`) and calls the AI service over gRPC.
- `services/ai` — Python 3.13 gRPC server (grpc.aio). Stateless inference only:
  Pronunciation.Score (`PhonemeScorer` = pluggable `PhonemeRecognizer` + IPA tokenizer + alignment;
  `SCORER_PROVIDER=heuristic` placeholder by default, `wav2vec2` via the optional extra),
  Speech.Transcribe (faster-whisper),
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
- Rust toolchain lives under `/opt/homebrew/opt/rustup/bin` (rustup via Homebrew); `build.rs` needs
  `protoc` (`/opt/homebrew/bin`) on PATH.
- `just gen-api` = `cargo run -- export-openapi` (static, no DB/server) + `openapi-typescript`.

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
- Materials (M2, `src/materials/`, `src/catalog.rs`): `organization_id NULL` = global content.
  Org admins write only their own org's rows (via `db::scoped`) and see global rows read-only;
  platform admins write only global rows (via `db::platform`). Every admin write is audited in the
  same transaction (`materials::Ctx::audit`). A foreign or global id in an org-admin write is 404,
  never 403. RLS (migration `..._materials.sql`) enforces the same split. Talents read only through
  `/v1/catalog/*`.
- Ordered lists (exam items per set, interview questions per owner) keep dense positions 1..n.
  Every list mutation first takes `materials::List::lock` (transaction advisory lock), before any
  row lock, then appends/compacts/reorders. Reorder takes the full id list (`PUT …/order`); a
  missing/extra/duplicate id is 409 "Urutan sudah berubah, muat ulang". The position unique
  constraints are `DEFERRABLE` so one `UPDATE … FROM unnest(ids) WITH ORDINALITY` can permute.
- Migrations are owned by `services/api/migrations` (sqlx). Only additive changes once released
  (old mobile versions stay in the wild). Never edit an applied migration.
- The AI service must stay stateless: no DB access, no credentials besides the LLM key, no session
  memory (callers send full history).
- Secrets only via environment (`.env` is git-ignored). Gemini free tier is rate limited and its data
  is used by Google — not for production.
- Audio uploads: enforce size/duration/MIME limits at the API before storing or forwarding
  (`src/audio.rs`: WAV PCM16 mono 8–48 kHz, 0.3–15 s, ≤ 1.5 MB).
- Pronunciation attempts (M3, `src/practice/`): RLS admits only the owner
  (`organization_id = app.org_id AND user_id = app.user_id`); queries also filter `user_id`;
  another user's attempt is 404. Admin read access later = an additional permissive policy.
- Recordings (M7, `src/storage/`, `practice::audio_store`, `conversation::audio`): bytes live in
  S3-compatible object storage (`ObjectStore` trait: hand-written SigV4 `S3Store`, `MemoryStore`
  in tests via `TestCtx::store`); `pronunciation_audio`/`conversation_audio` keep the key, owner and
  RLS (`data` only for pre-M7 rows, still served). Upload happens before commit and returns a
  `storage::Upload` guard — call `keep()` after `commit()`, otherwise the object is deleted. A
  store outage is 503 (`ApiError::Unavailable`). The bucket must be private. `tests/s3_store.rs`
  is an ignored round trip against a real server (`TEST_S3_*`).
- Job runner (`src/jobs.rs`): claims via the SECURITY DEFINER `claim_jobs(n, lease)` (SKIP LOCKED +
  60 s lease; expired leases are reclaimed), then works in `db::as_user` for the job's org/user.
  `spawn` keeps `JOB_CONCURRENCY` jobs in flight (claims whenever a slot frees), renews leases
  every 20 s via `extend_job_lease(id, attempts, lease)` (the attempt number pins the claim) and
  `Runner::shutdown(grace)` drains in-flight jobs; `run_once` is the deterministic test entry.
- Retention (M7, `src/retention.rs`, CLI `purge-expired`, hourly next to the runner): SECURITY
  DEFINER `purge_jobs`/`purge_audio` (system actor); objects are deleted before the row deletion
  commits. Only finished attempts/turns lose their recording.
- Email uniqueness is global, so talent create/patch/import must not reveal other
  organizations' addresses (M7, `talents::email_conflict`): own-org duplicates are reported,
  cross-org conflicts are generic 409s counted per admin (429 after 10/hour). Do not add
  lookups across organizations.
- `/metrics` (Prometheus text, `job_stats()`) is off unless `METRICS_TOKEN` is set. `Config`'s
  `Debug` redacts URLs/keys — keep it that way when adding fields (`storage::Secret`).
- Rate limiters share the process-wide Redis `ConnectionManager` (`realtime::Publisher`); never
  open a connection per request (under load that failed open).
  At-least-once: handlers must be idempotent. `decide()` owns retry policy (AI unavailable does not
  consume retries; fails after 30 min). The scorer is the `scoring::Scorer` trait (gRPC in prod,
  fakes in tests via `TestCtx::with_scorer`).
- Never download ML models in tests/CI; heavy deps (torch, transformers) stay in the `wav2vec2`
  extra and are imported lazily in `Wav2Vec2Recognizer.load()`.
- Exams (M4, `src/assessment/`): a session snapshots the set (title, category, sentences) at start;
  answers are pronunciation attempts with `origin = 'exam'` (practice history filters
  `origin = 'practice'`). `assessment::finalize_if_ready` (session row `FOR UPDATE`, only from
  `scoring`) is called by the finish endpoint AND the score job; keep both. RLS on
  `exam_sessions`, `exam_answers`, `placement_tests` = owner only, like attempts. Placement set =
  exam set category `placement`/`pre-test`/`pretest`.
- Conversations (M5, `src/conversation/`): `conversation_sessions`, `conversation_turns`,
  `conversation_audio` have owner-only RLS like attempts. A user turn is answered by the
  `conversation.reply` job (transcribe → stream reply → store assistant turn + feedback); the
  assistant turn has a unique `reply_to`, so a retried job never answers twice. Only one pending
  user turn per session (409). `end` enqueues `conversation.summary`, which waits (refunded
  retries) until replies are done. The AI is the `conversation::ai::ConversationAi` trait (gRPC in
  prod, `FakeConversationAi` in tests). Default AI providers are deterministic fakes
  (`model_version` `fake-*` = "test mode" in the apps).
- Admin read access (M6, migration `..._admin_read.sql`): `*_org_admin_read` policies are
  `FOR SELECT` only, on attempts, exam sessions/answers, placement tests, conversation
  sessions/turns (never audio), gated by `app_is_org_admin()` (SECURITY DEFINER lookup of an
  active `org_admin` membership in `app.org_id`). Consequence: an org admin's transaction can SEE
  other members' rows, so owner endpoints MUST keep their explicit `user_id` filters
  (`tests/progress.rs::admin_own_lists_stay_private`). Admin views go through
  `progress::routes::talent_tx` (role check + talent membership → 404 otherwise).
- Progress (M6, `src/progress/`): stats and the unified history (`UNION ALL`, UUIDv7 id cursor
  across tables) serve both `/v1/me/*` and `/v1/talents/{id}/*`; day buckets use Asia/Jakarta;
  the analytics overview counts talents only.
- Realtime (`src/realtime/`): per-user Redis channel `{ns}:events:user:{uuid}`; publish only after
  the DB commit, best effort (clients also poll). `GET /v1/ws` needs a Bearer header, sends
  `{"type":"ready"}`, pings every 25 s and closes with 4001 when the token expires. Event shapes
  are `realtime::RealtimeEvent` (in the OpenAPI schema); add variants, never change existing ones.
- Flutter screens: SafeArea for notch/home indicator (bottom actions inside `SafeArea`), max
  content width (`lib/core/ui/layout.dart`) + two panes ≥ 700 px, no overflow up to text scale
  2.0. Every screen has device × text-scale widget tests via `test/support/devices.dart`
  (`forEachDeviceAndScale`, `expectWithinSafeArea`).
- Admin: dialogs use `components/ResponsiveDialog` (full-screen below `sm`), tables get
  `minWidth: TABLE_MIN_WIDTH` inside `TableContainer`, navigation is a temporary drawer below
  `md`. Vitest has a `matchMedia` stub (`src/test/viewport.ts`, `setViewport(px)`).

## How agents should work here
- Discovery-first: read the design doc and the relevant component before changing code.
- Keep changes in scope; state what is out of scope; verify end-to-end (`just test`, `just lint`, and
  run the affected service).
- Prefer the smallest viable change.
