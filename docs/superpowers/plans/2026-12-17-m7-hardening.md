# M7 Pengerasan — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close the hardening items collected during M1–M6 before real AI services are connected: the bulk-import email oracle, recordings out of Postgres into S3-compatible object storage, a job runner that keeps every slot busy instead of waiting for the slowest job of a batch, retention for finished jobs and old recordings, basic metrics, a repeatable load test and a security review pass.

**Architecture:** A new `src/storage/` module defines the `ObjectStore` seam (`put`/`get`/`delete`/`check`) with an S3 implementation (path-style requests signed with AWS SigV4, hand-written over `reqwest` + the `hmac`/`sha2` crates already in the tree — no AWS SDK) and an in-memory implementation for tests. `practice::audio_store` and `conversation::audio` upload the clip to the store inside the request flow and keep only the object key in their (now index-only) Postgres rows; rows written before M7 still carry `data` and stay readable. The job runner (`src/jobs.rs`) becomes a continuous claimer: a semaphore bounds concurrency, every free slot claims the next job immediately, running jobs renew their lease (`extend_job_lease`) and shutdown drains in-flight jobs. A retention sweeper (`src/retention.rs`, in the runner process and as the CLI `purge-expired`) deletes finished jobs and expired recordings through SECURITY DEFINER functions (system actor, like `claim_jobs`). `GET /metrics` exposes queue gauges in Prometheus text format behind a token.

**Tech Stack:** Rust (Axum 0.8, SQLx 0.9, `reqwest` 0.13 with rustls, `hmac` 0.13, `sha2` 0.11), RustFS for the local E2E, Python 3 stdlib for the load-test script.

**Spec:** `docs/superpowers/specs/2026-12-17-talentatalk-design.md` (§5 object storage S3-compatible untuk audio, §5.4 job runner, §7 observabilitas, §8 M7 load test, observabilitas, review keamanan).

## Global Constraints

- Everything from M1–M6 still holds (problem+json, Indonesian copy, English code/commits, unique `operation_id`, additive migrations only, RLS + explicit filters, no AI attribution).
- No real cloud: tests use the in-memory store, the E2E uses a throwaway RustFS container without a volume. No AWS SDK (compile/disk cost). Credentials only from the environment; examples use `change-me`.
- Old rows keep working: recordings stored in Postgres before M7 are still served; no backfill is required (a migration script would be a later operational task).
- The AI service stays stateless and is not touched.
- Job handlers stay idempotent; lease renewal must never resurrect a job that another runner has already re-claimed.

## Decisions (made by the builder, recorded here)

1. **Email oracle.** Emails stay globally unique (one login per address), so any create/import can in principle tell an org admin that an address exists elsewhere. The fix removes the bulk oracle and bounds the rest:
   - `existing_emails()` (any organization) is dropped and replaced by `org_member_emails()` (SECURITY DEFINER, returns only addresses that are members of `app.org_id`). The import reports those rows as "Email sudah terdaftar di organisasi ini".
   - An address owned by another organization is only discovered by the insert itself; the import then answers one generic 409 without row numbers ("Sebagian email tidak dapat dipakai…"), and single create/patch answer 409 "Email tidak dapat dipakai".
   - Every such cross-organization conflict counts against a per-admin limit (`email-conflict`, 10 per hour, then 429) and is logged, so enumeration is slow and visible.
2. **Object keys** are `audio/pronunciation/{org}/{user}/{attempt}.wav` and `audio/conversation/{org}/{user}/{turn}.wav`. Upload happens inside the request before commit; if the transaction fails the object is deleted best effort. An object missing at read time is treated like a missing recording (404 / job fails as `audio_invalid`).
3. **Hand-written SigV4** (≈150 lines) instead of `aws-sdk-s3`/`object_store`: three verbs on one bucket do not justify the compile size on this machine. Correctness is checked by unit tests on the canonical request and by the E2E against RustFS (which verifies signatures).
4. **Config:** `STORAGE_PROVIDER` (`s3` default, `memory` for local experiments), `S3_ENDPOINT` (default `http://localhost:9200`), `S3_REGION` (`us-east-1`), `S3_BUCKET` (`talentatalk-audio`), `S3_ACCESS_KEY`, `S3_SECRET_KEY`. CLI `talentatalk-api create-bucket` creates the bucket idempotently. `/ready` also checks the store.
5. **Runner:** `JOB_CONCURRENCY` permits; the loop waits for a free permit, claims as many jobs as there are free permits, spawns each with its permit, and is woken by new submissions, finished jobs or the 1 s poll. A running job renews its lease every 20 s through `extend_job_lease(id, attempts, lease)` (matches the claim's attempt number, so a stale runner cannot extend a newer claim). Shutdown stops claiming and waits up to 30 s for in-flight jobs. `run_once` stays for deterministic tests.
6. **Retention defaults:** done jobs 7 days, failed/dead jobs 30 days (`JOB_RETENTION_DAYS`, `FAILED_JOB_RETENTION_DAYS`), recordings 90 days (`AUDIO_RETENTION_DAYS`, `0` = keep forever). Only recordings whose attempt is no longer pending are removed; scores, transcripts and history stay. Objects are deleted before the transaction that deletes their rows commits. The sweeper runs hourly in processes with the runner enabled; `purge-expired` runs it once.
7. **Metrics:** `GET /metrics` (Prometheus text) with jobs by status/kind, the oldest due queued job age and the build version; enabled only when `METRICS_TOKEN` is set and requires `Authorization: Bearer <token>` (404 when unset). No metrics crate.
8. **Load test** is a stdlib Python script (`scripts/loadtest.py`): N talents log in, then mixed catalog/progress reads and practice submissions for a fixed time; prints throughput, p50/p95/p99 and errors. It is run against the local API in the E2E (small numbers on this laptop) and the numbers are recorded below; no Redis cache is added unless the numbers demand it.

## Out of scope (after M7)

Real AI providers (wav2vec2, Whisper, Gemini/Ollama), production S3 and its lifecycle rules, backfilling old Postgres recordings to S3, orphan-object sweeps by bucket listing, browser WebSocket tickets, audio playback for admins, Opus uploads, analytics caching, OpenTelemetry tracing export.

## Review Focus

1. No endpoint reveals which addresses exist in another organization in bulk; cross-org conflicts are generic and rate limited — `tests/talents_import.rs::import_does_not_reveal_other_org_emails`, `tests/talents.rs::email_conflicts_are_rate_limited`.
2. Recordings are written to and read from the store, never to `data`; old `data` rows still served; the store failing makes the submission fail without a stray attempt or job — `tests/attempts.rs::audio_goes_to_object_store`, `tests/conversations.rs::turn_audio_goes_to_object_store`.
3. A slow job does not hold back other jobs; lease renewal only applies to the matching claim — `tests/jobs.rs::slow_job_does_not_block_others`, `tests/jobs.rs::lease_renewal_matches_claim`.
4. Retention deletes only what it should (age, status, pending jobs untouched) in every organization, and objects go with their rows — `tests/retention.rs::*`.
5. `/metrics` is closed without the token — `tests/health.rs::metrics_requires_token`.

---

### Task 1: Close the email oracle

**Files:** Create `services/api/migrations/20261217000009_org_member_emails.sql`; modify `src/talents/{import,routes,mod}.rs`, `src/users.rs`, `tests/talents_import.rs`, `tests/talents.rs`; admin import dialog copy if needed.

- [x] **Step 1:** Tests: an address of another organization in an import → 409 generic, no row numbers, nothing inserted; an address of the own organization → 422 row "Email sudah terdaftar di organisasi ini"; create/patch with another org's address → 409 "Email tidak dapat dipakai"; the 11th cross-org conflict in an hour → 429 → FAIL.
- [x] **Step 2:** Migration (new function, drop `existing_emails`), handlers → PASS. Commit `fix(api): stop revealing emails registered in other organizations`.

### Task 2: Object store seam

**Files:** Create `services/api/src/storage/{mod,memory,s3,sigv4}.rs`; modify `Cargo.toml`, `config.rs`, `state.rs`, `main.rs` (`create-bucket`), `routes/health.rs`, `tests/common/mod.rs`.

- [x] **Step 1:** Unit tests: canonical request/headers/scope formatting, URI encoding of keys, memory store put/get/delete; readiness reports the store → FAIL.
- [x] **Step 2:** Implement → PASS. Commit `feat(api): add an S3-compatible object store`.

### Task 3: Recordings in object storage

**Files:** Create `services/api/migrations/20261217000010_audio_objects.sql`; modify `src/practice/{audio_store,attempts,score_job}.rs`, `src/conversation/{audio,submit,reply_job}.rs`, tests.

- [x] **Step 1:** Tests: practice/exam/conversation audio land in the store with the documented key and `data IS NULL`; GET audio and the score/reply jobs read from the store; a pre-M7 row with `data` is still served; a failing store → 503 and no attempt/job row → FAIL.
- [x] **Step 2:** Implement → PASS. Commit `feat(api): store recordings in object storage`.

### Task 4: Continuous job runner

**Files:** Create `services/api/migrations/20261217000011_job_lease.sql`; modify `src/jobs.rs`, `main.rs`, `tests/jobs.rs`.

- [x] **Step 1:** Tests: with concurrency 2 and one job blocked, the other jobs finish; `extend_job_lease` extends only the matching running claim; shutdown waits for the in-flight job → FAIL.
- [x] **Step 2:** Implement → PASS. Commit `feat(api): keep every job slot busy and renew leases`.

### Task 5: Retention

**Files:** Create `services/api/migrations/20261217000012_retention.sql`, `src/retention.rs`, `tests/retention.rs`; modify `config.rs`, `jobs.rs`/`main.rs` (sweeper + `purge-expired`).

- [x] **Step 1:** Tests: old done/failed jobs deleted, young or queued/running kept; old recordings of finished attempts deleted in two organizations together with their objects, pending ones and young ones kept; `AUDIO_RETENTION_DAYS=0` keeps all; audio endpoint answers 404 afterwards while the attempt keeps its score → FAIL.
- [x] **Step 2:** Implement → PASS. Commit `feat(api): purge finished jobs and expired recordings`.

### Task 6: Metrics

**Files:** Create `src/routes/metrics.rs`; modify `lib.rs`, `config.rs`, migration with `job_stats()` (in Task 5's or its own file), `tests/health.rs`.

- [x] **Step 1:** Tests: 404 without `METRICS_TOKEN`, 401 with a wrong token, gauges present with the right token → FAIL.
- [x] **Step 2:** Implement → PASS. Commit `feat(api): expose job queue metrics`.

### Task 7: Load test script

**Files:** Create `scripts/loadtest.py`; modify `justfile`.

- [x] Script with `--base-url --talents --duration --concurrency` and a WAV generator; `python3 -m py_compile` + `--help`. Commit `chore: add a load test script`.

### Task 8: Security review pass

- [x] Review auth, RLS policies, SECURITY DEFINER grants, upload limits, CORS/cookies, rate limits, error bodies and logs for secrets; fix findings with tests; record the checklist in the implementation notes. Commit per fix.

### Task 9: Contract, verification, docs

- [x] **Step 1:** `just gen-api` (metrics/ready changes), admin typecheck/lint/test/build.
- [x] **Step 2:** Full suites (Rust fmt/clippy/test with 0 skipped, pytest + ruff, admin, flutter analyze/test).
- [x] **Step 3:** E2E on a throwaway database (role `tt_test_app`) + throwaway RustFS: create bucket → practice + conversation audio land in the bucket and are served → import with another org's email is generic → retention CLI with a short window removes audio objects → metrics with token → load test → drop database, stop container.
- [x] **Step 4:** README/CLAUDE.md status and env vars, plan notes. Commit `docs: document M7 hardening`, push once, confirm CI.

## Implementation notes

- Task 1 needed no new SECURITY DEFINER function: an org admin's scoped transaction already sees
  the users of its own organization under RLS, so `talents::email_conflict::own_org_emails` is a
  plain query and the migration only drops `existing_emails()`. The conflict limiter is
  `rate_limit::blocked` + `rate_limit::record` (only conflicts count, checked before hashing).
  Keeping a talent's own address in a PATCH is not a conflict. Admin test for the generic import
  message added; the admin shows the problem `detail` as before.
- Task 2: `reqwest` 0.13 (`rustls`) is the only new crate (+ `hmac`, already in the tree). The
  SigV4 unit tests pin canonical forms and HMAC (RFC 4231 case 2); AWS's published example keys
  are deliberately not committed. `tests/s3_store.rs` (ignored by default) was run against a
  throwaway RustFS 1.0.7 container: create/head bucket, put/get/delete with a key containing a
  space, and a wrong secret is rejected. RustFS answers a second bucket PUT with 200, so
  `create_bucket` checks with HEAD first. `/ready` gained `storage`; `Config` gained `storage`.
- Task 3: `storage::Upload` is the commit guard (drop without `keep()` deletes the object in the
  background); `attempts::enqueue` returns `(Attempt, Upload)`. Migration `..._audio_objects.sql`
  adds `object_key`, makes `data` nullable and requires one of them.
- Task 4: the runner tracks in-flight jobs in a `JoinSet` (no separate semaphore) and waits on
  "a job finished / submission / 1 s poll / stop". The 20 s lease renewal is covered by the
  `extend_job_lease` test, not by a 20 s test run. `main` now drains for 30 s on shutdown
  (verified in the E2E: "job runner stopped" then "shut down cleanly").
- Task 5: `RetentionConfig` lives in `config.rs`; `purge_audio` deletes at most 500 rows per table
  per round; pre-M7 inline rows are purged by the same rule (no object to delete).
- Task 6: `job_stats()` got its own migration (`..._job_stats.sql`); `/metrics` compares SHA-256
  digests of the tokens. `TestCtx::with_config` rebuilds state and router.
- Task 7: the script reports server-side scoring time (`scored_at - created_at`); the first
  version measured from submission to the poll after the load phase, which overstated it.
- Task 8 (security review checklist): SECURITY DEFINER functions all pin `search_path` and are
  granted to `app_runtime` only; JWT validation pins ES256; refresh cookie HttpOnly + Secure +
  SameSite=Strict on `/v1/auth`; uploads are bounded (`DefaultBodyLimit` + streamed size checks
  for turns) and rate limited before parsing; WebSocket auth is header-only (no cross-site
  socket); internal errors and readiness never expose hosts; `/metrics` closed by default.
  Fixes: security headers on every response; `Config` `Debug` redacts URL passwords, the JWT
  private key, the S3 secret and the metrics token (`tests/health.rs`); `cargo audit` (one
  allowed warning: chrono unmaintained, no fix available) and `npm audit --omit=dev` (0
  vulnerabilities) added to CI.
- Load-test finding, fixed: the rate limiters opened a new Redis connection per request; under
  ~1,800 req/s some connects timed out and the limiter failed open (11 warnings, more uploads
  accepted than allowed). They now use the shared `ConnectionManager`; the rerun accepted exactly
  200 uploads (10 talents × 20/min) with no warnings.
- Load test (debug build on the development laptop, API + heuristic AI + RustFS + Postgres +
  Redis in OrbStack, 10 talents, 20 workers, 30 s, no think time): ~1,660 req/s, 0 server
  errors; p50/p95/p99 catalog 7.5/12.5/19 ms, history 8.9/14.7/24 ms, progress
  16.5/27.7/218 ms, submit 3.7/10/37 ms (202 or 429); 200 attempts scored, queue + scoring p50
  1.15 s, p95 1.9 s. No Redis cache added; the progress p99 is the candidate if a cache is
  needed later.
- E2E (throwaway database, role `tt_test_app`, throwaway RustFS without a volume, heuristic
  scorer, fake LLM/STT): `create-bucket` twice (created, then "already exists"); `/ready` all ok
  including storage; org A creating or importing an address of org B → generic 409 (import
  without rows), own duplicate in an import → 422 row "Email sudah terdaftar di organisasi
  ini"; practice attempt scored, audio served byte-identical from the bucket (`data IS NULL`,
  object present in RustFS); spoken conversation turn transcribed and answered from the bucket;
  `/metrics` 401 without token and gauges with it; security headers present; after ageing rows
  91 days `purge-expired` deleted 2 jobs and 2 recordings, the bucket was empty, the audio
  endpoint answered 404 and the history kept the score. API, AI, database, Redis test index and
  RustFS container removed afterwards.
