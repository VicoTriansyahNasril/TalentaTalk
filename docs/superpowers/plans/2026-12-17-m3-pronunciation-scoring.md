# M3 Penilaian Pengucapan — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pronunciation practice end to end: a talent picks a phoneme/word/sentence item in the Flutter app, records a short WAV, uploads it; the Rust API validates and stores the audio, queues a scoring job in Postgres, a Tokio job runner calls the stateless Python AI service (`ai.v1.Pronunciation/Score`) over gRPC, and the app polls the attempt until it shows a total score and per-phoneme feedback (correct / substituted / missing / extra).

**Architecture:** `POST /v1/pronunciation/attempts` (multipart: `item_id` + `audio`) validates the WAV header (PCM 16-bit, mono, 8–48 kHz, 0.3–15 s, ≤ 1.5 MB) before anything is stored, then in one org-scoped transaction inserts `pronunciation_attempts` (status `queued`, snapshot of the item's text and IPA), its audio bytes in `pronunciation_audio`, and a `jobs` row (`kind = pronunciation.score`), and answers `202`. The job runner (Tokio task in the API process, semaphore-bounded) claims jobs through a `SECURITY DEFINER` function `claim_jobs(n, lease)` (`FOR UPDATE SKIP LOCKED`, also reclaims rows whose lease expired), then processes each job inside an RLS-scoped transaction for the job's organization and user (`db::as_user`). The AI call goes through a `Scorer` trait (`GrpcScorer` in production, fakes in tests). A pure `decide()` maps the call outcome to done / retry-with-backoff / failed. In Python, `PronunciationService` delegates to a `PhonemeScorer` = pluggable `PhonemeRecognizer` (provider seam, like `LlmProvider`) + IPA tokenizer + edit-distance alignment. The default provider is a deterministic energy heuristic (no model download); the real `wav2vec2` provider is selected by config and imported lazily.

**Tech Stack:** Rust (Axum 0.8 multipart, SQLx 0.9, tonic 0.14 client — server stubs enabled only so tests can run an in-process fake AI), Python 3.13 stdlib `wave`/`array` (no new runtime deps; `torch`/`transformers`/`numpy` only in the optional `wav2vec2` extra, not installed), Flutter + flutter_bloc + dio + `record` (already a dependency; WAV encoder).

**Spec:** `docs/superpowers/specs/2026-12-17-talentatalk-design.md` (§5.4 alur penilaian asinkron, §6.1 `pronunciation_attempts`, `jobs`, §6.2 latihan fonem/kata/kalimat, §7 khusus AI, §8 M3).

## Global Constraints

- Everything from M1/M2 still holds (UUIDv7, `timestamptz`, problem+json, 422 `errors[]`, cursor pagination newest first, Indonesian UI copy, English code/commits, no AI attribution, every `#[utoipa::path]` has a unique `operation_id`).
- Attempts belong to one user in one organization. Any user with an organization (talent or org admin) may practise; platform admins (no organization) get 403. Another user's attempt id → **404**.
- RLS on `pronunciation_attempts` and `pronunciation_audio`: `organization_id = app_org_id() AND user_id = app_user_id()` (the strictest useful predicate). Admin read access (M6) will be an additional permissive policy, not a change to this one.
- Item visibility at submit = catalog visibility (own org + global); an invisible or unknown item → 404. The attempt stores a snapshot of `target_text`/`target_ipa`, and `item_id` is `ON DELETE SET NULL`, so history survives material edits and deletes.
- Audio: WAV only (RIFF/WAVE, `fmt ` PCM format 1, 16-bit, 1 channel, 8 000–48 000 Hz), 300 ms ≤ duration ≤ 15 s, body ≤ 1.5 MB (413 above). Invalid audio → 422 `{field: "audio"}`; nothing stored.
- Rate limit: 20 submissions per user per minute (Redis, fails open like the login limiter) → 429 with `Retry-After`.
- Jobs: lease 60 s; per-call AI timeout 20 s; retry backoff `min(2^attempts, 60)` s. AI **unavailable** (connect error / `UNAVAILABLE`) does not consume an attempt, so an AI outage only delays the queue; a job older than 30 min while the AI is still unavailable fails with `ai_unavailable`. Other transient errors consume attempts (`max_attempts` 5) → `scoring_failed`. `INVALID_ARGUMENT` → fail at once with `audio_invalid`.
- Processing is at-least-once and idempotent: a job whose attempt is already `done`/`failed` is just marked done.
- Attempt `status ∈ queued|processing|done|failed`; `error_code ∈ audio_invalid|ai_unavailable|scoring_failed` (only when failed). `phonemes` is a JSON array of `{expected, spoken, status}` with `status ∈ correct|substituted|missing|extra`. `score` 0–100 (one decimal). `model_version` recorded on every result.
- AI service stays stateless (no DB, no credentials). Proto stays unchanged (it already has everything M3 needs).
- No ML model downloads, no paid/external AI API in tests or dev. Heavy deps only as the optional extra `wav2vec2`.

## Decisions (made by the builder, recorded here)

1. **Audio storage in Postgres (`pronunciation_audio.data bytea`) for M3**, behind the `audio_store` module. Clips are ≤ 1.5 MB and short-lived; this keeps one transaction for attempt + audio + job and needs no S3 SDK (large compile/disk cost). Moving to the RustFS/S3 bucket is an M7 hardening task (the module is the seam).
2. **WAV PCM16 only.** `record` produces WAV on Android and iOS; Ogg/Opus decoding would need ffmpeg/libopus in the AI image. Opus is a later, backwards-compatible addition (the proto already carries `mime_type`).
3. **Polling only** (`GET /v1/pronunciation/attempts/{id}`); the WebSocket event from §5.4 arrives with the WebSocket infrastructure in M5. The mobile app polls every second for up to 60 s.
4. **Job claiming through `claim_jobs()` (SECURITY DEFINER)** instead of the audited `app_platform` path: the runner is a system actor and auditing every claim would flood `audit_logs`; all actual reads/writes of attempts happen under RLS for the job's org and user.
5. **No admin pages in M3.** The spec's M3 row is talent practice only; admin progress/analytics views are M6. The admin only receives the regenerated `schema.d.ts`.
6. **Score formula:** `100 × correct / (len(target) + extra)`, rounded to one decimal; empty target is rejected.
7. **Heuristic provider = deterministic placeholder, not scoring.** It splits the clip into one window per target phoneme and marks a phoneme `missing` when its window is silent (RMS below a threshold), otherwise `correct`. It exists so dev, CI and the E2E smoke run without models; `model_version = "heuristic-energy-v1"` makes such results recognisable.
8. **Real provider = `transformers` Wav2Vec2ForCTC** with `bookbot/wav2vec2-ljspeech-gruut` (the v1 model, ~380 MB download). The ONNX export mentioned in §5.1 is a later optimisation behind the same `PhonemeRecognizer` seam. `target_ipa` is required (the API always sends the item IPA); G2P from text (gruut) is deferred.
9. **Responsive/safe-area UI (owner requirement during M3):** every practice screen respects notch/Dynamic Island, home indicator and gesture bars (record bar in `SafeArea`), caps content width (960, lists 720), shows item and result side by side from 700 px, and has no overflow up to text scale 2.0; widget tests pump small phone, notched phone, tablet portrait/landscape at scales 1.0/1.3/2.0.
10. **New env vars are documented in the READMEs**, not `.env.example` (the builder's tooling could not read that file); add `JOB_RUNNER_ENABLED`, `JOB_CONCURRENCY`, `SCORER_PROVIDER`, `WAV2VEC2_MODEL`, `WAV2VEC2_DEVICE` there when convenient — all have safe defaults.
11. **No recording playback in the mobile app yet** (avoids an audio-player plugin); the API already exposes `GET …/{id}/audio` for it.

## Out of scope (M4+)

Exam sessions and placement tests (M4), WebSocket push (M5), Ogg/Opus, S3 storage, audio retention/cleanup jobs, G2P from text, ONNX export, admin progress views and statistics (M6), load tests (M7), recording playback in the app.

## Review Focus

1. A talent cannot read, list or download another talent's attempt (same org or other org) — API 404 (`tests/attempts.rs::other_users_attempt_is_not_found`) and RLS alone (`tests/rls.rs::attempts_rls_isolation`).
2. Malformed audio (not RIFF, stereo, 8-bit, too short/long, truncated header, > 1.5 MB) never reaches storage or the AI service (unit tests in `src/audio.rs`, API tests `invalid_audio_is_rejected_and_nothing_stored`, `oversized_audio_is_413`).
3. Concurrent runners never score one job twice and reclaim expired leases (`tests/jobs.rs::concurrent_runners_process_each_job_once`, `expired_lease_is_reclaimed`).
4. An AI outage leaves attempts queued without consuming retries, then fails them after 30 min; `INVALID_ARGUMENT` fails at once (`jobs::decide` unit tests + `tests/jobs.rs::ai_unavailable_keeps_attempt_queued`).
5. Alignment correctness: substitutions vs. insertions/deletions, empty spoken sequence, multi-character IPA symbols (`tests/test_align.py`, `tests/test_ipa.py`).
6. The real model is never imported in tests or at default config (`tests/test_recognizers.py::wav2vec2_is_lazy`).

---

### Task 1: Attempts schema, job claiming and RLS

**Files:**
- Create: `services/api/migrations/20261217000005_pronunciation_attempts.sql`
- Modify: `services/api/tests/rls.rs`

**Interfaces:**
- `pronunciation_attempts(id uuid PK DEFAULT uuidv7(), organization_id uuid NOT NULL → organizations CASCADE, user_id uuid NOT NULL → users CASCADE, item_id uuid NULL → pronunciation_items SET NULL, kind text CHECK phoneme|word|sentence, target_text text, target_ipa text, status text CHECK queued|processing|done|failed DEFAULT queued, score real NULL CHECK 0..100, spoken_ipa text, phonemes jsonb, model_version text, error_code text CHECK (…), duration_ms int NOT NULL, created_at, scored_at timestamptz NULL, updated_at)`; indexes `(organization_id, user_id, id DESC)`, `(user_id, item_id, id DESC)`, `(item_id)`.
- `pronunciation_audio(attempt_id uuid PK → pronunciation_attempts CASCADE, organization_id, user_id, mime_type text, data bytea NOT NULL, created_at)`; index `(organization_id, user_id)`.
- `ALTER TABLE jobs ADD COLUMN locked_until timestamptz`; index `jobs_lease_idx (locked_until) WHERE status = 'running'`.
- `claim_jobs(p_limit int, p_lease_seconds int) RETURNS TABLE (id, organization_id, kind, payload, attempts, max_attempts, created_at)` — SECURITY DEFINER, `SET search_path = public`: picks `queued AND run_after <= now()` or `running AND locked_until < now()`, oldest `run_after` first, `FOR UPDATE SKIP LOCKED`, sets `status = running`, `attempts + 1`, `locked_until = now() + lease`. EXECUTE granted to `app_runtime` only.
- RLS on both new tables: `USING / WITH CHECK (organization_id = app_org_id() AND user_id = app_user_id())`.

- [x] **Step 1:** `tests/rls.rs::attempts_rls_isolation`: seed (owner) org A with talents T1, T2 and org B with T3, one attempt+audio each. As T1 in A: sees 1 attempt and 1 audio row; updating T2's attempt affects 0 rows; inserting an attempt for T2 or for org B fails with an RLS violation. `claim_jobs` callable by the runtime role and claims a queued job exactly once across two concurrent connections.
- [x] **Step 2:** `cargo test --test rls` → FAIL (tables missing).
- [x] **Step 3:** Write the migration. **Step 4:** rerun → PASS.
- [x] **Step 5:** Commit `feat(api): add pronunciation attempts, audio and job claiming schema`.

### Task 2: WAV validation

**Files:**
- Create: `services/api/src/audio.rs`
- Modify: `services/api/src/lib.rs`

**Interfaces:**
- `pub const MAX_AUDIO_BYTES: usize = 1_536_000;` `MIN_DURATION_MS = 300`, `MAX_DURATION_MS = 15_000`.
- `pub struct WavInfo { sample_rate: u32, duration_ms: u32 }`; `pub fn inspect_wav(bytes: &[u8]) -> Result<WavInfo, AudioError>` walks RIFF chunks (skips `LIST` etc., handles odd-size padding); `AudioError` → Indonesian message via `message()`.

- [x] **Step 1:** Unit tests (WAVs generated in the test): `accepts_pcm16_mono_wav`, `skips_unknown_chunks`, `rejects_non_riff`, `rejects_stereo_and_8_bit`, `rejects_out_of_range_sample_rate`, `rejects_too_short_and_too_long`, `rejects_truncated_data`.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): validate uploaded WAV audio`.

### Task 3: Scorer seam and gRPC client

**Files:**
- Create: `services/api/src/scoring.rs`, `services/api/tests/scoring_grpc.rs`
- Modify: `services/api/build.rs` (`build_server(true)` for test fakes), `src/state.rs` (`scorer: Arc<dyn Scorer>`, `jobs_wake: Arc<Notify>`), `src/lib.rs`

**Interfaces:**
- `ScoreInput { audio: Vec<u8>, mime_type, target_text, target_ipa }`; `ScoreResult { score: f32, spoken_ipa, target_ipa, phonemes: Vec<PhonemeScore { expected, spoken, status: PhonemeStatus }>, model_version }`.
- `enum ScoreError { Unavailable(String), Rejected(String), Transient(String) }`.
- `trait Scorer: Send + Sync { fn score(&self, input: ScoreInput) -> BoxFuture<'_, Result<ScoreResult, ScoreError>>; }`
- `GrpcScorer::new(Channel, timeout)`: maps `UNAVAILABLE`/transport errors → `Unavailable`, `INVALID_ARGUMENT`/`FAILED_PRECONDITION` → `Rejected`, everything else (incl. `DEADLINE_EXCEEDED`, `INTERNAL`, `UNIMPLEMENTED`) → `Transient`; unknown enum → `substituted` never silently `correct` (unspecified → error).

- [x] **Step 1:** `tests/scoring_grpc.rs`: in-process tonic server (generated server stub) → `grpc_scorer_maps_response`, `grpc_status_codes_map_to_errors`, `unreachable_ai_is_unavailable`.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): add scorer seam with gRPC client for the AI service`.

### Task 4: Attempt endpoints

**Files:**
- Create: `services/api/src/practice/{mod.rs, attempts.rs, audio_store.rs}`, `services/api/tests/attempts.rs`
- Modify: `src/lib.rs` (router), `src/openapi.rs`, `src/auth/rate_limit.rs` (generic per-user window helper), `tests/common/mod.rs` (`TestCtx::with_scorer`, `wav()` generator)

**Interfaces:**
- `POST /v1/pronunciation/attempts` multipart `item_id` (uuid text) + `audio` (file) → 202 `Attempt`.
- `GET /v1/pronunciation/attempts?item_id&cursor&limit` → `Page<Attempt>` (own, newest first).
- `GET /v1/pronunciation/attempts/{id}` → `Attempt` (404 when not own).
- `GET /v1/pronunciation/attempts/{id}/audio` → `audio/wav` bytes (own only).
- `Attempt { id, item_id?, kind, target_text, target_ipa, status, score?, spoken_ipa?, phonemes?: Vec<PhonemeScore>, model_version?, error_code?, duration_ms, created_at, scored_at? }`.
- Submit wakes the runner (`state.jobs_wake.notify_one()`).

- [x] **Step 1:** Tests: `submit_queues_attempt_and_job`, `invalid_audio_is_rejected_and_nothing_stored`, `oversized_audio_is_413`, `unknown_or_foreign_item_is_not_found`, `global_item_can_be_practised`, `platform_admin_cannot_submit`, `other_users_attempt_is_not_found` (detail, audio), `history_lists_own_attempts_by_item`, `audio_download_returns_original_bytes`, `submissions_are_rate_limited`.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): add pronunciation attempt upload, history and audio download`.

### Task 5: Job runner

**Files:**
- Create: `services/api/src/jobs.rs`, `services/api/tests/jobs.rs`
- Modify: `src/main.rs` (spawn runner unless `JOB_RUNNER_ENABLED=false`), `src/config.rs` (`job_runner_enabled`, `job_concurrency` default 4), `.env.example`

**Interfaces:**
- `jobs::decide(err: &ScoreError, attempts: i32, max_attempts: i32, age: Duration) -> Decision { Retry { delay, refund }, Fail(error_code) }` (pure).
- `jobs::run_once(state: &AppState, limit: i64) -> anyhow::Result<usize>` claims ≤ `limit` jobs and processes them concurrently.
- `jobs::spawn(state, concurrency) -> JoinHandle` loop: `run_once`, then wait for `jobs_wake` or 1 s.
- Processing: scoped tx (job org + payload user) → load attempt + audio (`FOR UPDATE`), skip if finished, set `processing`, commit; call scorer; second scoped tx → store result (`done`) or decision; mark the job `done`/`queued`(run_after)/`failed`.

- [x] **Step 1:** Unit tests for `decide` (`unavailable_refunds_until_max_age`, `transient_consumes_attempts`, `rejected_fails_immediately`, `backoff_is_capped`). Integration: `runner_scores_attempt`, `ai_unavailable_keeps_attempt_queued`, `rejected_audio_fails_attempt`, `transient_errors_exhaust_to_failed`, `concurrent_runners_process_each_job_once`, `expired_lease_is_reclaimed`, `finished_attempt_job_is_idempotent`.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): add Postgres job runner for pronunciation scoring`.

### Task 6: Contract regeneration

- [x] **Step 1:** `just gen-api`; diff only `contracts/openapi.json` + `apps/admin/src/api/schema.d.ts`. Admin `npm run typecheck && npm run lint && npm test && npm run build` stay green.
- [x] **Step 2:** Commit `chore: regenerate API contract for pronunciation attempts`.

### Task 7: AI service — IPA, alignment, audio decoding

**Files:**
- Create: `services/ai/src/talentatalk_ai/pronunciation/{__init__.py, ipa.py, align.py, audio.py}`, `services/ai/tests/{test_ipa.py, test_align.py, test_audio.py}`, `services/ai/tests/wavs.py` (in-memory WAV generator)

**Interfaces:**
- `ipa.tokenize(text: str) -> list[str]`: strips `/ [ ]`, stress `ˈ ˌ`, syllable dots, tie bars; space-separated input is taken as-is; otherwise greedy longest match over affricates (`tʃ dʒ`), diphthongs (`aɪ aʊ eɪ oʊ ɔɪ əʊ ɪə eə ʊə`), length mark `ː` attached to its vowel, `ɝ ɚ` single symbols.
- `align.align(target, spoken) -> list[Aligned(expected, spoken, status)]` (Levenshtein, substitution preferred on ties, deterministic); `align.score(aligned) -> float`.
- `audio.decode_wav(data: bytes) -> Clip(samples: array('h'), sample_rate)`; raises `AudioError` (non-WAV, not 16-bit, empty). Stereo is down-mixed (the API only sends mono, but the AI does not trust callers).

- [x] **Step 1:** Tests first (`uv run pytest`) → FAIL → implement → PASS; `ruff format --check`, `ruff check`.
- [x] **Step 2:** Commit `feat(ai): add IPA tokenizer, phoneme alignment and WAV decoding`.

### Task 8: AI service — recognizer providers and Score RPC

**Files:**
- Create: `pronunciation/base.py` (`PhonemeRecognizer` Protocol: `name`, `model_version`, `load()`, `recognize(clip, target) -> list[str]`), `pronunciation/heuristic.py`, `pronunciation/wav2vec2.py`, `pronunciation/scorer.py` (`PhonemeScorer.score(audio, mime, target_text, target_ipa) -> ScoreOutcome`), `services/pronunciation.py`; tests `test_recognizers.py`, `test_pronunciation_service.py`
- Modify: `config.py` (`scorer_provider: Literal["heuristic","wav2vec2"] = "heuristic"`, `wav2vec2_model`, `wav2vec2_device`), `server.py` (build + `load()` the recognizer before SERVING; inference in a bounded thread pool), `services/stubs.py` (drop Pronunciation), `tests/test_server.py`, `pyproject.toml` (optional extra `wav2vec2 = ["numpy", "torch", "transformers"]`, `uv lock` only — not installed), `README.md` (how to enable the real model)

- [x] **Step 1:** Tests: `heuristic_hears_all_phonemes_in_a_tone`, `heuristic_marks_silent_windows_missing`, `heuristic_is_deterministic`, `build_recognizer_defaults_to_heuristic`, `wav2vec2_is_lazy` (constructing it imports nothing heavy; `load()` without torch raises a message naming `uv sync --extra wav2vec2`), `score_rpc_returns_per_phoneme_results`, `score_rpc_rejects_bad_audio` / `…_missing_ipa` (`INVALID_ARGUMENT`).
- [x] **Step 2:** FAIL → implement → PASS + ruff. **Step 3:** Commit `feat(ai): score pronunciation through pluggable phoneme recognizers`.

### Task 9: Mobile practice flow

**Files:**
- Create: `apps/mobile/lib/features/practice/data/{models.dart, practice_repository.dart, audio_recorder.dart}`, `presentation/{practice_home_page.dart, category_items_page.dart, practice_item_page.dart, attempt_cubit.dart, phoneme_feedback.dart}`; tests `test/features/practice/{practice_repository_test.dart, attempt_cubit_test.dart, practice_pages_test.dart}`
- Modify: `lib/app/app.dart` + `router.dart` (routes `/practice`, `/practice/:kind/:category`, `/practice/item/:id` with the item passed as `extra`), `lib/main.dart` (authed Dio), `home_page.dart` (entry button), `test/widget_test.dart`

**Interfaces:**
- `PracticeRepository(Dio)`: `categories(kind)`, `items(kind, category, {cursor})`, `submit(itemId, path)` (multipart, `audio/wav`), `attempt(id)`; failures as `PracticeFailure` (`InvalidAudio(message)`, `TooManyAttempts(retryAfter)`, `PracticeNetworkFailure`).
- `AudioRecorderPort` (`hasPermission`, `start()`, `stop() → path?`, `cancel`, `dispose`) with `RecordAudioRecorder` (record: WAV, 16 kHz, mono, file in `Directory.systemTemp`).
- `AttemptCubit` states: `AttemptIdle`, `AttemptRecording(elapsed)`, `AttemptUploading`, `AttemptScoring`, `AttemptScored(attempt)`, `AttemptFailed(message)`; auto-stop at 15 s; poll every 1 s (injectable) up to 60 polls; deletes the temp file after upload.
- UI (Indonesian): tabs Fonem / Kata / Kalimat → categories → items → practice page (text, IPA, arti, tombol "Rekam"/"Berhenti", skor besar, chip per fonem: hijau benar, oranye salah ucap, merah terlewat, abu-abu tambahan, plus "Coba lagi").

- [x] **Step 1:** Tests: repository (`parses categories and items`, `submit sends multipart with item id`, `maps 422 and 429`), cubit (`record → stop → upload → poll until done`, `failed attempt shows error code message`, `permission denied`, `auto-stops at 15 seconds`), widgets (`home lists categories per kind`, `practice page shows score and phoneme chips`).
- [x] **Step 2:** FAIL → implement → PASS; `flutter analyze` clean. **Step 3:** Commit `feat(mobile): add pronunciation practice with recording and phoneme feedback`.

### Task 10: Docs and end-to-end verification

**Files:**
- Modify: `README.md`, `CLAUDE.md`, `.env.example`, `services/ai/README.md`

- [x] **Step 1:** Full suites: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` with `TEST_DATABASE_URL`/`TEST_REDIS_URL` (0 "skipped"), `uv run pytest`, ruff, admin checks, `flutter analyze`, `flutter test`.
- [x] **Step 2:** E2E smoke on a throwaway database: AI service (heuristic) + API (runner on) → seed org, talent, item → login → upload a generated WAV → poll → `done` with phonemes → drop the database.
- [x] **Step 3:** Commit `docs: document M3 pronunciation scoring`, push once, confirm CI.
