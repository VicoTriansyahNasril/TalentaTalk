# M5 Percakapan & Wawancara — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A talent holds a turn-based English conversation about a professional topic (picked by level) or a mock job interview (the organization's ordered interview questions). Each turn is spoken (WAV, transcribed by the AI service, WPM measured) or typed; the assistant reply streams token by token to the app over a WebSocket, every user turn gets structured grammar feedback, and ending the session produces a stored summary (average WPM, grammar issues, interview feedback). The WebSocket also pushes pronunciation/exam scoring results (deferred from M3/M4), with polling kept as the fallback.

**Architecture:** `POST /v1/conversations` snapshots the topic (or up to 5 interview questions) and creates a templated opening assistant turn (no AI call). `POST /v1/conversations/{id}/turns` (multipart `audio` or `text`) stores the user turn (+ audio) and a `conversation.reply` job in one transaction and answers 202. The job runner (M3) handles the job as the session owner: transcribe (`ai.v1.Speech/Transcribe`) when the turn is audio, then `ai.v1.Conversation/Reply` (server streaming) with the full history; each text delta is published to the user's Redis channel and forwarded by `GET /v1/ws` to the user's open sockets; the final chunk carries grammar feedback. The assistant turn is inserted with `reply_to = user turn` (unique → idempotent). `POST …/end` moves the session to `summarizing` and queues `conversation.summary`, which aggregates WPM and grammar issues in Rust and asks `ai.v1.Conversation/Summarize` (new, additive RPC) for the feedback text. In the AI service, `LlmProvider` gets a deterministic **`fake`** provider (default) and `Speech` a deterministic **`fake`** transcriber (default); Gemini/Ollama/Whisper stay unimplemented/lazy until real services are connected after M7.

**Tech Stack:** Rust (Axum 0.8 `ws`, redis pub/sub, tonic streaming client, SQLx), Python 3.13 (grpc.aio server streaming, stdlib only for the fakes), Flutter (`dart:io` `WebSocket`, flutter_bloc, `record`), React admin (schema regeneration only).

**Spec:** `docs/superpowers/specs/2026-12-17-talentatalk-design.md` (§5.4 step 5 WebSocket event, §5.5 alur percakapan/wawancara, §5.6 provider LLM, §6.1 `conversation_sessions`/`conversation_turns`, §6.2 percakapan topik profesional, simulasi wawancara, §8 M5).

## Global Constraints

- Everything from M1–M4 still holds (UUIDv7, `timestamptz`, problem+json, 422 `errors[]`, cursor pagination newest first, Indonesian UI copy, English code/commits, no AI attribution, unique `operation_id`, only additive migrations/proto changes).
- Conversation sessions, turns and their audio belong to one user in one organization: RLS `organization_id = app_org_id() AND user_id = app_user_id()` on all three tables; every query also filters `user_id`; another user's session → **404**. Talents and org admins may converse; platform admins → 403 (same rule as practice).
- Starting: `kind = conversation` needs a visible topic (own org or global) → 404 otherwise; `kind = interview` needs ≥ 1 active interview question (own organization's list if it has active questions, else the global list) → 404 "Pertanyaan wawancara belum tersedia". The first 5 questions in list order are snapshotted.
- A turn: exactly one of `text` (1–1000 chars after trim) or `audio` (WAV PCM16 mono 8–48 kHz, 0.3–60 s, ≤ 2 MB → 413 above). Session must be `active` (409 "Sesi sudah selesai"); no other user turn may be waiting for its reply (409 "Tunggu balasan sebelumnya"); at most 20 user turns per session (409 "Batas giliran tercapai"). Rate limit 20 turns/min per user (429).
- Jobs reuse `claim_jobs`, leases, `jobs::decide` (AI unavailable does not consume retries; fails after 30 min). Handlers are idempotent: a user turn with a reply is skipped; a completed session is skipped.
- AI service stays stateless: the API sends the full history on every call. Proto changes are additive only (new fields/RPC).
- No paid/external AI and no model downloads anywhere: `LLM_PROVIDER=fake` and `SPEECH_PROVIDER=fake` are the defaults; their results carry `model_version` `fake-llm-v1` / `fake-stt-v1` so the app can label them "Mode uji".
- WebSocket: `GET /v1/ws` authenticated with the normal `Authorization: Bearer` access token (403/401 before upgrade); the server closes the socket (code 4001) when the token expires; clients reconnect with a fresh token. Events are hints — every state is also readable over REST (polling fallback).
- Flutter screens follow the M4 rules (safe area incl. keyboard, width caps, two panes ≥ 700 px, no overflow up to text scale 2.0) with device × scale tests via `test/support/devices.dart`.

## Decisions (made by the builder, recorded here)

1. **Reply generation runs as a job, not inside the HTTP request.** The turn upload returns 202 immediately; transcription and the LLM stream run in the job runner and are pushed over Redis pub/sub → WebSocket. A crashed API instance only delays the reply (lease expiry), and any API instance can serve the socket.
2. **Redis pub/sub per user** (`{ns}:events:user:{uuid}`) is the event bus. Publishing is best effort (logged on failure); the app re-reads state over REST after (re)connecting and on a slow poll, so a lost event never loses data.
3. **Opening turns are templates** (`model_version = template-v1`): a greeting with the topic, or the first interview question. No AI call is needed to start, so starting works while the AI service is down.
4. **Interview flow is driven by the API:** the API knows the question snapshot and passes `next_question` (new `ReplyRequest` field) to the LLM; after the last question the request carries an empty `next_question` and the assistant closes the interview. The talent may end the session at any time.
5. **Summary = Rust aggregation + LLM text.** Average WPM (spoken turns only), turn counts and grammar issues are computed in Rust; `Conversation/Summarize` (new RPC) returns `comment`, `strengths`, `improvements`. If the AI fails for good, the session still completes with the aggregates and `summary.feedback = null`.
6. **Fake providers are deterministic, rule-based placeholders.** The fake LLM replies with templates chosen from the topic/next question and the turn number, and reports grammar issues found by a small rule set (lower-case "i", repeated words, "i am agree", "he don't", missing final punctuation, sentence start lower-case). The fake transcriber measures speech seconds by energy and returns placeholder words (≈ 2.2 words/s); it is not speech recognition. Real Gemini/Ollama/faster-whisper wiring happens after M7 behind the same seams.
7. **Conversation audio** is kept in Postgres (`conversation_audio`) behind `conversation::audio`, like M3; the M7 move to object storage covers both tables.
8. **WebSocket auth by header only.** Both the mobile app (`dart:io` `WebSocket.connect(headers:)`) and tests can set headers; browser clients (admin) do not need realtime yet. A ticket flow for browsers is a later addition.
9. **Score events:** the score job publishes `attempt.updated` (practice and exam attempts) and `exam_session.completed` when it finalizes a session. The mobile practice screen and the exam result page react to them immediately and keep polling (slower) as the fallback.
10. **No admin pages in M5.** Admin views of conversation results come with the M6 progress pages; the admin receives only the regenerated `schema.d.ts`.

## Out of scope (M6+)

Admin views of talents' conversations (M6), history/statistics pages (M6), audio playback, full-duplex voice, Opus upload, browser WebSocket tickets, real LLM/STT providers (after M7), per-position interview filtering (§6.2 later improvement), moving audio to object storage (M7).

## Review Focus

1. Isolation: another talent cannot read, add turns to or end a session (API 404 and RLS alone) — `tests/conversations.rs::other_users_session_is_not_found`, `tests/rls.rs::conversation_rls_isolation`.
2. One reply per user turn even with at-least-once jobs and concurrent runners — `reply_job_is_idempotent`.
3. Turn rules: one pending reply at a time, turn cap, ended session, text/audio validation — `turn_rules`.
4. AI outage: turns stay queued without consuming retries; rejected audio fails the turn with `audio_invalid`; empty transcript → `no_speech` — `reply_job_failures`.
5. WebSocket: unauthenticated upgrade is 401, events reach only the owner's socket — `tests/realtime.rs`.
6. Proto compatibility: only new fields/RPCs; Python stubs regenerated; fake providers never touch the network (`tests/test_conversation_service.py`).

---

### Task 1: AI service — fake LLM, fake transcriber, Reply/Summarize/Transcribe

**Files:**
- Modify: `contracts/proto/ai/v1/conversation.proto` (`ReplyRequest.next_question = 5`, `ReplyRequest.level = 6`; `rpc Summarize(SummarizeRequest) returns (SummarizeResponse)`), regenerate `services/ai/src/talentatalk_ai/proto`.
- Create: `services/ai/src/talentatalk_ai/llm/fake.py`, `conversation/{__init__,prompts,grammar,feedback}.py`, `speech/{__init__,base,fake,whisper}.py`, `services/{conversation,speech}.py`; tests `tests/test_grammar.py`, `tests/test_fake_llm.py`, `tests/test_conversation_service.py`, `tests/test_speech.py`.
- Modify: `config.py` (`llm_provider` adds `fake`, default `fake`; `speech_provider` `fake|whisper`, default `fake`), `llm/{__init__,base}.py` (`complete_json(turns, task)`), `server.py` (wire services), `services/stubs.py` (removed), `tests/test_llm.py`, `README.md`.

**Interfaces:**
- `LlmProvider.stream_reply(turns) -> AsyncIterator[str]`; `LlmProvider.complete_json(turns, task: "grammar" | "summary") -> str`.
- `Transcriber.transcribe(data, mime) -> Transcript(text, speech_seconds, words_per_minute, model_version)`; `AudioError` → `INVALID_ARGUMENT`.
- Reply: deltas then one final `Feedback{grammar_issues, comment, model_version}`; provider errors → `UNAVAILABLE` (connection) / `INTERNAL`.
- Summarize: `SummarizeRequest{kind, context, history, avg_wpm}` → `SummarizeResponse{comment, strengths[], improvements[], model_version}`.

- [x] **Step 1:** Tests: grammar rules (each rule + clean sentence has no issue), fake LLM determinism and interview next-question/closing behaviour, conversation service over an in-process server (streamed deltas join to the reply, feedback last, summarize fields, empty user text → INVALID_ARGUMENT), fake transcriber (silence → empty text, tone → words and WPM), whisper provider lazy (no import at build), settings defaults are `fake`.
- [x] **Step 2:** FAIL → implement → PASS; `uv run ruff check . && uv run ruff format --check .`.
- [x] **Step 3:** Commit `feat(ai): add fake LLM and transcriber with streaming conversation replies`.

### Task 2: Conversation schema with RLS

**Files:** Create `services/api/migrations/20261217000007_conversations.sql`; modify `tests/rls.rs`.

**Interfaces:**
- `conversation_sessions(id, organization_id, user_id, kind conversation|interview, topic_id NULL → conversation_topics SET NULL, title, context, level NULL, questions jsonb array, status active|summarizing|completed, avg_wpm real NULL, summary jsonb NULL, started_at, ended_at, completed_at, updated_at)`; checks tie `ended_at`/`completed_at` to status; index `(organization_id, user_id, id DESC)`.
- `conversation_turns(id, session_id CASCADE, organization_id, user_id, seq > 0, role user|assistant, input text|audio NULL, status queued|processing|done|failed, text, reply_to NULL → conversation_turns CASCADE UNIQUE, wpm, speech_seconds, duration_ms, grammar_issues jsonb, model_version, error_code NULL audio_invalid|no_speech|ai_unavailable|reply_failed, created_at, updated_at)`; unique `(session_id, seq)`.
- `conversation_audio(turn_id PK CASCADE, organization_id, user_id, mime_type, data bytea, created_at)`.
- RLS: owner only (as `pronunciation_attempts`).

- [x] **Step 1:** `tests/rls.rs::conversation_rls_isolation` → FAIL → migration → PASS. **Step 2:** Commit `feat(api): add conversation session, turn and audio schema`.

### Task 3: Conversation AI seam (gRPC client)

**Files:** Create `services/api/src/conversation/ai.rs`; modify `src/state.rs` (`conversation_ai: Arc<dyn ConversationAi>`, `with_conversation_ai`), `src/scoring.rs` (shared `map_status`), `tests/scoring_grpc.rs` → also covers the conversation client (in-process fake gRPC server).

**Interfaces:** `trait ConversationAi { transcribe(TranscribeInput) -> Transcript; reply(ReplyInput) -> BoxStream<ReplyEvent>; summarize(SummaryInput) -> SummaryOutput }` with errors as `ScoreError` (Unavailable / Rejected / Transient); `ReplyEvent::Delta(String) | Feedback(TurnFeedback)`; `GrpcConversationAi` with per-call timeouts (transcribe 30 s, reply 60 s, summarize 30 s).

- [x] **Step 1:** Tests: transcribe maps fields; reply yields deltas then feedback; summarize; `UNAVAILABLE`/`INVALID_ARGUMENT` mapping; a stream without feedback is `Transient`.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): add conversation AI client seam`.

### Task 4: Event bus and WebSocket

**Files:** Create `services/api/src/realtime/{mod,events,ws}.rs`, `tests/realtime.rs`; modify `Cargo.toml` (axum `ws`; dev `tokio-tungstenite`), `src/lib.rs`, `src/practice/score_job.rs` (publish `attempt.updated`), `src/assessment/mod.rs` (`finalize_if_ready` reports completion → `exam_session.completed`), `src/openapi.rs` (`/v1/ws` documented, `RealtimeEvent` schema).

**Interfaces:** `realtime::publish(state, user, &Event)` (best effort); `Event` = tagged JSON (`type`): `attempt.updated{attempt_id,status,score}`, `exam_session.completed{session_id}`, `conversation.transcript{session_id,turn}`, `conversation.delta{session_id,reply_to,delta}`, `conversation.reset{session_id,reply_to}`, `conversation.reply{session_id,user_turn,assistant_turn}`, `conversation.failed{session_id,turn}`, `conversation.completed{session_id}`. `GET /v1/ws` → upgrade; server sends `{"type":"ready"}` first, pings every 25 s, closes 4001 at token expiry.

- [x] **Step 1:** Tests (real TCP server + tungstenite client): no token → 401; events published for user A reach A's socket and not B's; scoring an attempt with a socket open delivers `attempt.updated`; token expiry closes with 4001 (short-TTL token).
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): push scoring events over a WebSocket`.

### Task 5: Conversation API and jobs

**Files:** Create `services/api/src/conversation/{mod,sessions,turns,reply_job,summary_job,audio}.rs`, `tests/conversations.rs`; modify `src/audio.rs` (`inspect_wav_max(bytes, max_ms)`), `src/jobs.rs` (dispatch new kinds), `src/lib.rs`, `src/openapi.rs`, `tests/common/mod.rs` (`FakeConversationAi`, `start_conversation`, `send_turn` helpers).

**Interfaces:**
- `POST /v1/conversations` `{kind, topic_id?}` → 201 `ConversationSession`.
- `GET /v1/conversations?kind&cursor&limit` → `Page<ConversationSummary>`.
- `GET /v1/conversations/{id}` → `ConversationSession` (`turns` ordered by `seq`).
- `POST /v1/conversations/{id}/turns` multipart `text` | `audio` → 202 `ConversationTurn`.
- `POST /v1/conversations/{id}/end` → 200 `ConversationSession` (idempotent; `summarizing` → `completed` by the job).
- `ConversationSummary { id, kind, topic_id?, title, level?, status, user_turns, avg_wpm?, started_at, ended_at?, completed_at? }`; `ConversationSession = summary + context + questions + turns: Vec<ConversationTurn { id, seq, role, input?, status, text, reply_to?, wpm?, grammar_issues?, model_version?, error_code?, created_at }> + summary?: SessionReport { avg_wpm?, user_turns, spoken_turns, grammar_issue_count, grammar_issues (newest 20), feedback?: { comment, strengths, improvements, model_version } }`.

- [x] **Step 1:** Tests: `start_conversation_snapshots_topic`, `start_interview_uses_org_questions_then_global`, `interview_without_questions_is_404`, `platform_admin_cannot_converse`, `text_turn_gets_streamed_reply_and_feedback`, `audio_turn_is_transcribed_with_wpm`, `interview_asks_next_question_then_closes`, `turn_rules`, `reply_job_is_idempotent`, `reply_job_failures`, `end_produces_summary`, `end_without_ai_still_completes`, `other_users_session_is_not_found`, `history_lists_own_sessions`.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): add conversations and interviews with streamed replies and summaries`.

### Task 6: Contract regeneration

- [x] `just gen-api`; admin typecheck/lint/test/build stay green. Commit `chore: regenerate API contract for conversations and realtime`.

### Task 7: Mobile realtime client and live scoring

**Files:** Create `apps/mobile/lib/core/realtime/{realtime_client.dart, events.dart}`, `test/core/realtime_client_test.dart`; modify `lib/main.dart`, `lib/app/app.dart` (provide `RealtimeClient`), `lib/features/practice/presentation/attempt_cubit.dart`, `lib/features/exams/presentation/exam_result_cubit.dart` (react to events, keep polling as fallback), their tests.

**Interfaces:** `RealtimeClient` (abstract) with `Stream<RealtimeEvent> get events`, `connect()`, `close()`; `IoRealtimeClient` uses `dart:io` `WebSocket.connect(url, headers: {Authorization})`, reconnects with backoff (1→30 s) and a fresh token from `Session`; `RealtimeEvent.parse(json)`.

- [x] **Step 1:** Tests: event parsing; attempt cubit refreshes immediately on a matching `attempt.updated`; exam result cubit reloads on `exam_session.completed`; unrelated events are ignored.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(mobile): receive scoring results over a WebSocket`.

### Task 8: Mobile conversation and interview

**Files:** Create `apps/mobile/lib/features/conversation/data/{models.dart, conversation_repository.dart}`, `presentation/{conversation_home_page.dart, conversation_cubit.dart, conversation_page.dart, conversation_summary_page.dart, turn_bubble.dart}`; tests `test/features/conversation/{support.dart, conversation_repository_test.dart, conversation_cubit_test.dart, conversation_pages_test.dart}`; modify `lib/app/router.dart` (`/conversation`, `/conversation/:id`, `/conversation/:id/summary`), `lib/app/app.dart`, `lib/main.dart`, `lib/features/home/presentation/home_page.dart` (entries), `test/widget_test.dart`.

**Interfaces:**
- `ConversationRepository(Dio)`: `topics({level})`, `start(kind, {topicId})`, `session(id)`, `sendText(id, text)`, `sendAudio(id, path)`, `end(id)`, `history({cursor})`.
- `ConversationCubit`: loads session, applies realtime events (`transcript`, `delta`, `reset`, `reply`, `failed`, `completed`), polls every 3 s while a reply is pending (fallback), records (auto-stop 60 s) and uploads, sends text, ends.
- Pages: home with tabs "Topik" (filtered by the placement level, chip to change) and "Wawancara"; chat with bubbles (streaming assistant bubble, user bubble with WPM + grammar issues), bottom composer (text field + record button) inside `SafeArea` and above the keyboard; summary page (avg WPM, issues, feedback; "Mode uji" label for fake models). Two panes ≥ 700 px on the chat page (chat + session info/feedback).

- [x] **Step 1:** Tests: repository (multipart/text, parse session with turns and summary), cubit (send text → pending → delta → reply; reset clears partial; failed turn shows message; end → summarizing → completed), pages (topic list by level, interview start, chat composer, streaming bubble, summary), responsive group over all pages × devices × scales incl. keyboard open.
- [x] **Step 2:** FAIL → implement → PASS; `flutter analyze` clean. **Step 3:** Commit `feat(mobile): add conversation and interview practice with live replies`.

### Task 9: Docs and end-to-end verification

**Files:** `README.md`, `CLAUDE.md`, `services/ai/README.md`, this plan.

- [x] **Step 1:** Full suites (Rust fmt/clippy/test with 0 "skipped", pytest + ruff, admin tsc/oxlint/vitest/build, flutter analyze/test).
- [x] **Step 2:** E2E on a throwaway database: AI service (fake LLM/STT, heuristic scorer) + API (runner on) → talent opens `/v1/ws` (websocat-free: a small Python client) → start conversation → text turn → deltas + reply on the socket → audio turn → transcript with WPM → end → summary; interview with 2 questions → asks Q2 then closes; practice attempt → `attempt.updated` on the socket → drop the database.
- [x] **Step 3:** Commit `docs: document M5 conversation and interview`, push once, confirm CI.

## Implementation notes

- Conversation gRPC client tests live in `services/api/tests/conversation_grpc.rs` (not
  `scoring_grpc.rs`); the turn endpoint and its limits are in `src/conversation/submit.rs`.
- The realtime event enum is `realtime::RealtimeEvent` (re-exported as `realtime::Event`) and is
  part of the OpenAPI schema so clients can see every shape.
- Mobile got a `ConflictFailure` (409) next to the other `PracticeFailure`s; the chat cubit
  re-reads the session on 409 instead of showing stale state.
- Chat layout: on narrow app bars the "Mode uji" chip becomes an icon with a tooltip; the composer
  sits in a height-capped scroll view so it stays usable in landscape with the keyboard open, and
  its hint is one line.
- `end_produces_summary` accepts both orderings of the reply and summary jobs (they can be claimed
  in the same batch); the summary job refunds its retry while replies are pending.
- E2E (throwaway database, role `tt_test_app`, fake LLM/STT, heuristic scorer, Python WebSocket
  client): text turn → 12 deltas joined to the reply + grammar issue; audio turn → transcript
  event + WPM 140; end → summary (2 turns, avg WPM, feedback); interview with 2 questions → 2
  replies + summary; history lists both; practice attempt → `attempt.updated`; org admin gets
  404 for the talent's session. Database dropped afterwards.
- `.env.example` was not touched (agents may not read `.env*` files); the new AI variables are
  documented in `README.md` and `services/ai/README.md` and all default to the fakes.
