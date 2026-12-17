# M4 Pre-test & Ujian — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** A talent is onboarded with a placement pre-test that sets a starting level, can take pronunciation exams built from the M2 exam sets (record every sentence, finish, get a result), and sees per-item scores, per-phoneme weaknesses and the history of all sessions. Owner requirement in the same milestone: every Flutter screen (M1–M4) is safe-area aware and responsive (small phone → tablet, portrait/landscape, text scale up to 2.0) with widget tests, and the React admin works from 360 px to desktop.

**Architecture:** An exam session (`exam_sessions`) snapshots the set's ordered items into `exam_answers` when it starts, so later material edits never change a running or finished exam. Answering a position uploads a WAV through the **M3 pipeline unchanged**: the API creates a `pronunciation_attempts` row (`origin = 'exam'`, `item_id NULL`, `kind = 'sentence'`, snapshot target), stores the audio and queues a `pronunciation.score` job in one transaction, and links the attempt to the answer. Finishing moves the session to `scoring`; the session is finalized (`completed`, score, level) by whichever comes last — the finish call or the score job of the last pending answer (`assessment::finalize_if_ready`, called with the session row locked `FOR UPDATE`, so two finishing jobs cannot both finalize). A placement pre-test is an exam session with `purpose = 'placement'` on the organization's (or else the global) exam set whose category is `placement`/`pre-test`; finalizing it writes a `placement_tests` row (baseline score + level). The Flutter app gets an `exams` feature (onboarding, pre-test, exam list, exam run, result, history); the admin gets no new pages, only the responsive audit.

**Tech Stack:** Rust (Axum 0.8, SQLx 0.9; reuses `practice::attempts`, `audio`, `jobs`, `scoring`), Flutter (flutter_bloc, go_router, dio, `record` through the M3 `AudioRecorderPort`), React 19 + MUI 9 (`useMediaQuery`, temporary `Drawer`, `TableContainer`), Vitest.

**Spec:** `docs/superpowers/specs/2026-12-17-talentatalk-design.md` (§6.1 `placement_tests`, `exam_sessions`, `exam_answers`; §6.2 onboarding dan pre-test, ujian pengucapan, riwayat; §8 M4).

## Global Constraints

- Everything from M1–M3 still holds (UUIDv7, `timestamptz`, problem+json, 422 `errors[]`, cursor pagination newest first, Indonesian UI copy, English code/commits, no AI attribution, unique `operation_id`).
- Exam sessions, answers and placement results belong to one user in one organization. RLS on all three: `organization_id = app_org_id() AND user_id = app_user_id()`; every query also filters `user_id`. Another user's session → **404**. Talents and org admins may take exams (same rule as practice); platform admins → 403.
- Only additive schema changes: `pronunciation_attempts.origin` gets `DEFAULT 'practice'`, old rows and old clients are unaffected. `GET /v1/pronunciation/attempts` keeps showing practice attempts only; exam attempts are still readable by id (the app polls them).
- Starting a session needs a visible, **active** set with ≥ 1 item (else 404). One in-progress session per user and set (`exam_sessions_open_key` partial unique index); starting again resumes it (200 instead of 201).
- Answering: session must be `in_progress` (409 "Sesi ujian sudah selesai"); the position must exist (404); audio rules and the 20/min rate limit are the M3 ones (shared Redis key). Re-recording a position replaces the answer's attempt.
- Finish is idempotent (a finished session is returned as is). Unanswered positions count 0 ("dilewati"); answers whose scoring **failed** are left out of the denominator (not the talent's fault); a session where nothing could be scored completes with `score = null`.
- Placement level from the score: `< 50` beginner, `< 75` intermediate, otherwise advanced (`TopicLevel`, so M5 can pick conversation topics by level). A placement with `score = null` writes no `placement_tests` row (the talent can retake). Retakes are allowed; the newest completed placement is the current level. Skipping records `status = 'skipped'` with level `beginner` and is rejected (409) once a placement was completed.
- Flutter: every screen is wrapped for notch/Dynamic Island, home indicator and gesture bars (bottom actions inside `SafeArea`), forms scroll when the keyboard is open, content width capped (960; lists 720; forms 420), two panes from 700 px, no overflow up to text scale 2.0 on 320×568, notched phone, tablet portrait/landscape. Widget tests reuse one shared device/scale helper.
- Admin: usable from 360 px — temporary navigation drawer below `md`, dialogs full-screen below `sm`, tables scroll horizontally inside `TableContainer`, page header toolbars wrap.

## Decisions (made by the builder, recorded here)

1. **Exam answers reuse `pronunciation_attempts`** (new column `origin practice|exam`) rather than a second attempts table: the job runner, AI call, retry policy, RLS and audio store stay the single M3 pipeline. `exam_answers.attempt_id` points at the newest attempt for that position.
2. **Snapshots at start.** `exam_answers` copies sentence + IPA (and `exam_item_id ON DELETE SET NULL`), `exam_sessions` copies title and category (`exam_set_id ON DELETE SET NULL`). A running session survives edits and deletes of its set.
3. **No per-item waiting during an exam.** Uploading an answer returns 202 and the app moves to the next sentence; scores are revealed on the result page, which polls the session (`scoring` → `completed`). Practice keeps its instant feedback.
4. **Finalization in two places** (finish endpoint and score job hook), guarded by the session row lock and `status = 'scoring'`, instead of a separate "finalize" job: no extra queue latency, and at-least-once job delivery is harmless because finalization is a no-op once `completed`.
5. **Score formula:** `round1(Σ done scores / (item_count − failed))`; skipped answers count 0. Weak phonemes = target phonemes (`expected` non-empty) not marked `correct`, aggregated over the session's scored answers, error rate = errors / occurrences, sorted by rate then errors, top 10; extras are ignored (they have no target phoneme).
6. **Placement set = exam set category `placement` / `pre-test` / `pretest`** (case-insensitive), own organization first, then global, newest first. No seed migration (seed content in migrations would break M2 tests that count catalog rows, and platform admins manage global content anyway); `GET /v1/placement` says `available: false` and the app lets the talent skip. The placement set is hidden from the mobile exam list.
7. **Onboarding = home gate, not a router redirect.** After login, the home screen loads the placement status; when it is `none`, the app opens the onboarding page once per app session (start pre-test or "Lewati dulu"). The level shows on the home screen afterwards. This avoids an async redirect in go_router and keeps login/splash unchanged.
8. **No admin pages in M4.** The spec's admin progress/analytics views are M6; M4 only regenerates `schema.d.ts` and does the responsive audit.
9. **Responsive helpers are shared test code**: `test/support/devices.dart` (device presets, `useDevice`, `textScales`, `expectWithinSafeArea`) replaces the private helpers in the M3 practice test.
10. **No WebSocket** (M5) — the result page polls `GET /v1/exam-sessions/{id}` every 2 s for up to 3 min.

## Implementation notes (recorded after the build)

- `ApiError::NotFoundDetail(String)` was added so `POST /v1/placement/start` can explain its 404
  ("Pre-test belum tersedia"); the plain `NotFound` stays detail-less.
- Mobile responsive audit findings: the splash had no label or safe area, home had no width cap
  and its action list did not adapt; login already scrolled with the keyboard (now covered by
  tests). Practice home/category lists are now tested on every device too. Home action cards
  stack their icon above the text on narrow screens at large text, and two-column grids fall back
  to one column above text scale 1.5 so no card is taller than a landscape phone screen.
- Admin audit findings: permanent drawer took 232 of 360 px, dialogs were cramped, the
  organization header and button rows did not wrap, the pronunciation dialog's field row did not
  stack, tables squeezed their columns. Fixed as listed in Task 7.
- E2E smoke (`/tmp` script, not committed): real API + heuristic AI on a throwaway database —
  pre-test 3 answers → `advanced` (85.2), exam with one skipped sentence → 47.6 with weak
  phonemes, 404/409 paths, history and practice-history separation; database dropped afterwards.

## Out of scope (M5+)

Admin views of talents' exam results and analytics (M6), aggregated weaknesses across sessions and practice recommendations (§6.2 later improvements), timed exams, exam randomization, WebSocket push, recording playback.

## Review Focus

1. A talent cannot see, answer or finish another talent's session (API 404, RLS alone) — `tests/exam_sessions.rs::other_users_session_is_not_found`, `tests/rls.rs::exam_rls_isolation`.
2. Finalization happens exactly once and only after the last pending answer is scored — `finish_waits_for_scoring_then_completes`, `failed_answers_are_left_out_of_the_score`, `finalize_is_idempotent`.
3. Snapshots: editing or deleting the set after start does not change the session — `session_survives_set_edits`.
4. Practice history excludes exam attempts — `practice_history_excludes_exam_attempts`.
5. Placement selection, level mapping, skip rules — `tests/placement.rs`, `assessment::level_for` unit tests.
6. No overflow / clipped actions on any screen at 320×568 × 2.0 and on tablets (`test/responsive/*`).

---

### Task 1: Exam and placement schema with RLS

**Files:**
- Create: `services/api/migrations/20261217000006_exams_placement.sql`
- Modify: `services/api/tests/rls.rs`

**Interfaces:**
- `ALTER TABLE pronunciation_attempts ADD COLUMN origin text NOT NULL DEFAULT 'practice' CHECK (origin IN ('practice','exam'))`; index `(organization_id, user_id, origin, id DESC)`.
- `exam_sessions(id, organization_id, user_id, exam_set_id NULL → exam_sets SET NULL, purpose exam|placement, title, category, status in_progress|scoring|completed, item_count > 0, score real 0..100 NULL, level beginner|intermediate|advanced NULL, started_at, finished_at, completed_at, updated_at)`; checks tie `finished_at`/`completed_at` to status; partial unique `(user_id, purpose, exam_set_id) WHERE status = 'in_progress'`; index `(organization_id, user_id, id DESC)`.
- `exam_answers(id, session_id → exam_sessions CASCADE, organization_id, user_id, position > 0, exam_item_id NULL → exam_items SET NULL, sentence, ipa, attempt_id NULL → pronunciation_attempts SET NULL, answered_at)`; unique `(session_id, position)`; index `(attempt_id)`.
- `placement_tests(id, organization_id, user_id, session_id UNIQUE NULL → exam_sessions CASCADE, status completed|skipped, score NULL, level NOT NULL, created_at)`; `(status = 'skipped') = (session_id IS NULL)`; index `(organization_id, user_id, id DESC)`.
- RLS policy on the three tables: own org and own user.

- [x] **Step 1:** `tests/rls.rs::exam_rls_isolation`: owner seeds sessions/answers/placements for T1, T2 (org A) and T3 (org B); as T1: sees only own rows in all three tables, cannot update T2's session, cannot insert rows for T2 or org B.
- [x] **Step 2:** FAIL → write migration → PASS. **Step 3:** Commit `feat(api): add exam session, answer and placement schema`.

### Task 2: Exam session API

**Files:**
- Create: `services/api/src/assessment/{mod.rs, sessions.rs, result.rs}`, `services/api/tests/exam_sessions.rs`
- Modify: `src/lib.rs`, `src/openapi.rs`, `src/practice/attempts.rs` (shared `enqueue_attempt`, `validated_audio`, `practising_org`, practice list filters `origin = 'practice'`), `src/practice/score_job.rs` (calls `assessment::finalize_for_attempt` after storing a result or failure), `tests/common/mod.rs` (`exam_set`, `start_exam`, `answer`, `run_jobs` helpers)

**Interfaces:**
- `POST /v1/exam-sessions` `{exam_set_id}` → 201 `ExamSession` (200 when resuming).
- `GET /v1/exam-sessions?purpose&cursor&limit` → `Page<ExamSessionSummary>` (newest first).
- `GET /v1/exam-sessions/{id}` → `ExamSession`.
- `POST /v1/exam-sessions/{id}/answers/{position}` multipart `audio` → 202 `Attempt`.
- `POST /v1/exam-sessions/{id}/finish` → 200 `ExamSession`.
- `ExamSessionSummary { id, exam_set_id?, purpose, title, category, status, item_count, answered_count, score?, level?, started_at, finished_at?, completed_at? }`; `ExamSession = summary + answers: Vec<ExamAnswer { position, sentence, ipa, outcome: unanswered|pending|scored|failed, attempt?: Attempt }> + result?: ExamResult { score?, level?, scored, skipped, failed, weak_phonemes: Vec<WeakPhoneme { phoneme, errors, occurrences, error_rate }> }` (`result` only when completed).
- `result::compute(answers) -> Computed` and `result::weak_phonemes(...)` are pure (unit tests).

- [x] **Step 1:** Unit tests (`result.rs`): `score_skips_failed_and_counts_unanswered_as_zero`, `all_failed_has_no_score`, `weak_phonemes_rank_by_error_rate`, `level_thresholds`.
- [x] **Step 2:** Integration tests: `start_snapshots_items_and_resumes`, `inactive_empty_or_foreign_set_is_not_found`, `platform_admin_cannot_take_exams`, `answer_queues_attempt_and_links_it`, `answer_validates_position_audio_and_status`, `finish_waits_for_scoring_then_completes`, `failed_answers_are_left_out_of_the_score`, `finish_without_answers_completes_with_zero`, `finalize_is_idempotent`, `session_survives_set_edits`, `other_users_session_is_not_found`, `history_lists_own_sessions`, `practice_history_excludes_exam_attempts`.
- [x] **Step 3:** FAIL → implement → PASS. **Step 4:** Commit `feat(api): add exam sessions with scoring through the attempt pipeline`.

### Task 3: Placement pre-test API

**Files:**
- Create: `services/api/src/assessment/placement.rs`, `services/api/tests/placement.rs`
- Modify: `src/assessment/mod.rs`, `src/openapi.rs`

**Interfaces:**
- `GET /v1/placement` → `PlacementStatus { status: none|completed|skipped, available: bool, level?, score?, taken_at?, session_id?, pending_session_id? }` (`pending_session_id` = own placement session still `in_progress` or `scoring`).
- `POST /v1/placement/start` → 201/200 `ExamSession` (`purpose = placement`); 404 "Pre-test belum tersedia" when no placement set.
- `POST /v1/placement/skip` → 200 `PlacementStatus`; 409 when a completed placement exists; idempotent when already skipped.
- Finalizing a placement session inserts `placement_tests` (completed, score, level) when the score is not null.

- [x] **Step 1:** Tests: `status_is_none_until_taken`, `start_prefers_org_set_over_global`, `start_without_placement_set_is_404`, `completed_placement_sets_level` (also the `purpose=placement` history filter), `skip_records_beginner_and_is_rejected_after_completion`, `retake_uses_newest_result`, `unscorable_placement_records_no_level`.
- [x] **Step 2:** FAIL → implement → PASS. **Step 3:** Commit `feat(api): add placement pre-test with starting level`.

### Task 4: Contract regeneration

- [x] **Step 1:** `just gen-api`; only `contracts/openapi.json` + `apps/admin/src/api/schema.d.ts` change; admin typecheck/lint/test/build stay green.
- [x] **Step 2:** Commit `chore: regenerate API contract for exams and placement`.

### Task 5: Responsive audit of the existing Flutter screens

**Files:**
- Create: `apps/mobile/test/support/devices.dart`, `apps/mobile/test/responsive/existing_screens_test.dart`
- Modify: `apps/mobile/test/features/practice/practice_pages_test.dart` (use shared helpers), `lib/features/auth/presentation/login_page.dart`, `lib/app/splash_page.dart`, `lib/features/home/presentation/home_page.dart`, `lib/features/practice/presentation/layout.dart` (shared `kMaxFormWidth`, `ResponsiveColumns`)

**Checks (each at small phone, notched phone, tablet portrait, tablet landscape × text scale 1.0/1.3/2.0):** no overflow exception; key actions inside the safe area; login: with the keyboard open (`viewInsets.bottom` 300) the form scrolls and the submit button can be scrolled into view; home: actions in two columns from 700 px, width capped; splash: centered indicator plus label.

- [x] **Step 1:** Write the tests → FAIL where screens break → fix → PASS.
- [x] **Step 2:** Commit `fix(mobile): make login, splash and home safe-area aware and responsive`.

### Task 6: Mobile exams, pre-test and onboarding

**Files:**
- Create: `apps/mobile/lib/features/exams/data/{models.dart, exam_repository.dart}`, `presentation/{placement_cubit.dart, exam_run_cubit.dart, onboarding_page.dart, exam_list_page.dart, exam_run_page.dart, exam_result_page.dart, exam_history_page.dart, weak_phonemes.dart}`; tests `test/features/exams/{exam_repository_test.dart, exam_run_cubit_test.dart, placement_cubit_test.dart, exam_pages_test.dart, support.dart}`
- Modify: `lib/app/app.dart`, `lib/app/router.dart` (`/onboarding`, `/exams`, `/exams/history`, `/exams/session/:id`, `/exams/result/:id`), `lib/main.dart`, `lib/features/home/presentation/home_page.dart` (pre-test card / level chip, exam and history entries, onboarding gate), `lib/features/practice/data/models.dart` (`SessionClosed`, `NotAvailable` failures), `test/widget_test.dart`

**Interfaces:**
- `ExamRepository(Dio)`: `examSets()` (catalog, placement categories filtered out), `start(setId)`, `session(id)`, `answer(sessionId, position, path)`, `finish(id)`, `history({cursor})`, `placement()`, `startPlacement()`, `skipPlacement()`.
- `PlacementCubit`: `load()`, `skip()`, `onboardingSeen` flag; states loading / loaded(status) / error.
- `ExamRunCubit`: one sentence at a time; `startRecording`, `stopRecording` (upload → mark answered → advance), `goTo(index)`, `finish()`; auto-stop at 15 s; state `ExamRunState { session, index, phase idle|recording|uploading|finishing|finished, elapsed, answered, message }`.
- `ExamResultPage` polls the session every 2 s (max 90 polls) until `completed`; shows score, level (placement), weak phonemes, per-item score + phoneme chips (reuses `PhonemeFeedback`).

- [x] **Step 1:** Tests: repository (parse session + result, answer multipart to the position URL, 409/404 mapping, placement status), cubits (record → upload → advance; finish → finished; permission denied; placement skip), pages (onboarding start/skip; exam list hides placement sets; run page progress and record button; result page score, weak phonemes and per-item list after polling; history list), responsive group over all new pages × devices × scales, two-pane checks.
- [x] **Step 2:** FAIL → implement → PASS; `flutter analyze` clean. **Step 3:** Commit `feat(mobile): add onboarding pre-test, exams, results and history`.

### Task 7: Admin responsive audit

**Files:**
- Modify: `apps/admin/src/app/Layout.tsx` (temporary drawer + menu button below `md`, title shortening, main width), `src/components/ResponsiveDialog.tsx` (new: `Dialog` with `fullScreen` below `sm`), all dialogs (`*Dialog.tsx`, `ConfirmDialog`, `ImportDialog`, organization dialogs), pages with tables (`TableContainer` `overflowX: auto`, minimum table width), header toolbars (`flexWrap`), `PronunciationDialog` field row stacks on xs.
- Create: `src/test/viewport.ts` (`setViewport(width)` → `matchMedia` stub), `src/app/Layout.test.tsx`, `src/components/ResponsiveDialog.test.tsx`

- [x] **Step 1:** Tests: at 360 px the permanent drawer is absent, the menu button opens the navigation and a click navigates and closes it; at 1280 px the navigation is visible without a button; dialogs are full-screen at 360 px and not at 1280 px; tables sit in a horizontally scrollable container.
- [x] **Step 2:** FAIL → implement → PASS; `npm run typecheck && npm run lint && npm test && npm run build`. **Step 3:** Commit `fix(admin): make layout, dialogs and tables usable from 360 px`.

### Task 8: Docs and end-to-end verification

**Files:** `README.md`, `CLAUDE.md`, this plan.

- [x] **Step 1:** Full suites: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked` with `TEST_DATABASE_URL`/`TEST_REDIS_URL` (0 "skipped"), admin tsc/oxlint/vitest/build, `flutter analyze`, `flutter test`.
- [x] **Step 2:** E2E smoke on a throwaway database: AI service (heuristic) + API (runner on) → seed org, talent, placement set and exam set → login → placement status `none` → start pre-test → answer all items with generated WAVs → finish → poll until `completed` with level → `GET /v1/placement` shows the level → regular exam with one skipped item → result has weak phonemes and history lists both → drop the database.
- [x] **Step 3:** Commit `docs: document M4 pre-test and exams`, push once, confirm CI.
