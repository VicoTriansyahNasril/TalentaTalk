# M6 Profil, Riwayat, Dashboard — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Talents see their own progress (average pronunciation score, exam results, speaking speed, activity over the last days, placement level) and one history of every session on the mobile profile. Organization admins get an analytics dashboard (totals of talents and materials, activity, recent activity, top active learners, highest scoring) and a progress page per talent with that talent's history, exam results and conversation transcripts.

**Architecture:** A new API module `src/progress/` computes statistics and the unified history with SQL over the M3–M5 tables (`pronunciation_attempts`, `exam_sessions`, `placement_tests`, `conversation_sessions`). The same functions serve the talent (`/v1/me/progress`, `/v1/me/history`) and the admin (`/v1/talents/{id}/progress|history|exam-sessions/{sid}|conversations/{sid}`); `src/progress/analytics.rs` serves `/v1/analytics/overview`. Admin reads are allowed in Postgres by one new **permissive `FOR SELECT` policy per owner-only table** that admits an active org admin of the row's organization (checked by a SECURITY DEFINER function against `org_memberships`, not by a client-controlled setting). Writes keep the owner-only policies. Mobile gets a profile page and a history page; the admin gets a dashboard page, a talent progress page, an exam result page and a conversation transcript page.

**Tech Stack:** Rust (Axum, SQLx), Postgres RLS, React 19 + MUI 9 + TanStack Query, Flutter (flutter_bloc, go_router).

**Spec:** `docs/superpowers/specs/2026-12-17-talentatalk-design.md` (§6.2 profil dengan statistik, riwayat semua sesi; dashboard analitik admin, detail progres; §8 M6).

## Global Constraints

- Everything from M1–M5 still holds (UUIDv7 cursors newest first, problem+json, Indonesian UI copy, English code/commits, unique `operation_id`, additive migrations only, no AI attribution).
- Admin read access is **read-only and same-organization only**: an org admin may read rows of talents in their own organization; another organization's talent (or an unknown id) is **404**; talents never read other users' rows; writes stay owner-only. Audio tables (`pronunciation_audio`, `conversation_audio`) get **no** admin policy.
- Every query keeps an explicit `organization_id` and `user_id` filter (RLS is the second line). Existing owner endpoints (practice, exams, conversations) must not start returning other users' rows to an org admin who also practises — covered by a test.
- Statistics count **talents only** on the dashboard (org admins who practise are excluded); per-day buckets use the `Asia/Jakarta` time zone.
- Mobile screens follow the M4 rules (safe area, width caps, two panes ≥ 700 px, no overflow up to text scale 2.0, device × scale tests via `test/support/devices.dart`); the admin is usable from 360 px (cards wrap, tables scroll sideways, `setViewport` tests).

## Decisions (made by the builder, recorded here)

1. **Admin read policy via `app_is_org_admin()`** (SECURITY DEFINER, `STABLE`): true when `app.user_id` has an active (`disabled_at IS NULL`) `org_admin` membership in `app.org_id`. A new `<table>_org_admin_read` policy `FOR SELECT USING (organization_id = app_org_id() AND app_is_org_admin())` is added to `pronunciation_attempts`, `exam_sessions`, `exam_answers`, `placement_tests`, `conversation_sessions`, `conversation_turns`. Using the membership table instead of a new `app.role` setting means a stale or forged role in a token can not widen reads beyond what the database says.
2. **One statistics shape for talent and admin** (`ProgressStats`): placement (status, level, score), practice (scored attempts, average score, best score), exams (completed, average, best, latest score), conversations (completed conversations, completed interviews, average WPM), activity (active days in the last 30, current streak in days, last activity time, 14 daily counts). Activity = practice attempts + exam sessions started + conversation sessions started.
3. **Unified history = `UNION ALL` ordered by id.** All ids are UUIDv7 (time ordered across tables), so the existing id cursor works for the merged feed. Kinds: `practice`, `exam`, `placement`, `conversation`, `interview`; filter `kind` optional. Exam answers are not listed separately (they belong to their exam).
4. **Dashboard numbers are computed on request** (a handful of indexed aggregates per organization); no Redis cache yet — added if the M7 load test shows a need.
5. **Highest scoring** = average practice score of the last 30 days, at least 3 scored attempts; **top active** = most activities in the last 30 days. Both top 5, talents only.
6. **Default placement set** is a CLI command, not a migration: `talentatalk-api seed-default-placement` creates a global, active set "Pre-test Bawaan" (category `placement`, 10 sentences with IPA) when no global placement set exists, audited as the platform. Migrations stay free of content so tests and deployments that bring their own sets are not affected.
7. **Platform admins** see a short dashboard (number of organizations) instead of analytics; `/v1/analytics/overview` is org-admin only (403 otherwise).
8. **Admin conversation view is the transcript plus report** (same `ConversationSession` shape as the talent's); no audio playback in M6.

## Out of scope (M7+)

Audio playback for admins, CSV export of progress, charts beyond daily activity, weak-phoneme analytics across practice, gamification/streak rewards, caching analytics in Redis (only if M7 load test needs it), platform-wide analytics.

## Review Focus

1. Isolation of the new policy: org admin of A reads A's talents' attempts/sessions/turns; admin of B, talents of A and disabled admins read nothing; no write through the new policy; audio tables untouched — `tests/rls.rs::org_admin_read_policy`.
2. Org admins who also practise still see only their own rows in owner endpoints — `tests/progress.rs::admin_own_lists_stay_private`.
3. Admin endpoints answer 404 for talents of another organization and for non-talent members — `tests/progress.rs::admin_progress_is_org_scoped`.
4. Statistic correctness (averages ignore failed/unscored rows, streak and day buckets in Asia/Jakarta) — `tests/progress.rs::stats_*`.
5. History merge/pagination across tables without duplicates or gaps — `tests/progress.rs::history_pages_across_kinds`.

---

### Task 1: Org-admin read policy

**Files:** Create `services/api/migrations/20261217000008_admin_read.sql`; modify `services/api/tests/rls.rs`.

- [x] **Step 1:** `org_admin_read_policy` test: admin of A sees A's talent rows in all six tables, not audio; admin of B sees none; a disabled admin sees none; a talent of A sees only own rows; an UPDATE through the admin context changes 0 rows → FAIL.
- [x] **Step 2:** Migration (function + six policies + activity indexes) → PASS. Commit `feat(api): let org admins read their talents' results`.

### Task 2: Progress statistics and history API

**Files:** Create `services/api/src/progress/{mod,stats,history,routes}.rs`, `services/api/tests/progress.rs`; modify `lib.rs`, `openapi.rs`, `tests/common/mod.rs`.

**Interfaces:** `GET /v1/me/progress` → `ProgressStats`; `GET /v1/me/history?kind&cursor&limit` → `Page<HistoryItem>`; `GET /v1/talents/{id}/progress`, `GET /v1/talents/{id}/history`, `GET /v1/talents/{id}/exam-sessions/{session_id}` → `ExamSession`, `GET /v1/talents/{id}/conversations/{session_id}` → `ConversationSession`.

- [x] **Step 1:** Tests: `stats_empty_user`, `stats_average_ignores_failed`, `stats_activity_and_streak`, `history_pages_across_kinds`, `history_filters_kind`, `admin_progress_is_org_scoped` (other org's talent, org admin id, unknown id → 404; talent caller → 403), `admin_reads_exam_and_conversation_detail`, `admin_own_lists_stay_private`, `platform_admin_has_no_progress` → FAIL.
- [x] **Step 2:** Implement → PASS. Commit `feat(api): add progress statistics and unified history`.

### Task 3: Analytics overview

**Files:** Create `services/api/src/progress/analytics.rs`, `services/api/tests/analytics.rs`.

**Interface:** `GET /v1/analytics/overview` → `AnalyticsOverview { totals, active_learners_7d, activity (14 days), recent (10), top_active (5), top_scoring (5) }`.

- [x] **Step 1:** Tests: totals count own + global visible materials and talents (active/total); org admins' own practice excluded; other organization's activity excluded; top lists order and the 3-attempt minimum; talent/platform admin → 403 → FAIL.
- [x] **Step 2:** Implement → PASS. Commit `feat(api): add organization analytics overview`.

### Task 4: Default placement set

**Files:** Create `services/api/src/assessment/default_set.rs`; modify `main.rs`, a test file.

- [x] **Step 1:** Tests: seeding creates one global active `placement` set with 10 items and an audit row; running again creates nothing; a talent without an org set sees placement available afterwards → FAIL.
- [x] **Step 2:** Implement CLI `seed-default-placement` → PASS. Commit `feat(api): add a default placement set command`.

### Task 5: Contract

- [x] `just gen-api`; admin typecheck/lint/test/build green. Commit `chore: regenerate API contract for progress and analytics`.

### Task 6: Admin dashboard and talent progress pages

**Files:** Create `apps/admin/src/features/analytics/{api.ts,DashboardPage.tsx,ActivityChart.tsx,DashboardPage.test.tsx}`, `apps/admin/src/features/talents/{progress.ts,TalentProgressPage.tsx,TalentExamPage.tsx,TalentConversationPage.tsx,TalentProgressPage.test.tsx}`; modify `app/router.tsx`, `app/Layout.tsx`, `features/talents/TalentsPage.tsx`.

- [x] **Step 1:** Tests: dashboard renders totals, activity, recent and both top lists; empty state; platform admin variant; talent progress page shows stats and history with kind filter and "Muat lagi"; exam result page lists answers and weak phonemes; conversation page shows transcript and report; 360 px viewport keeps content reachable → FAIL.
- [x] **Step 2:** Implement → PASS; typecheck, oxlint, build. Commit `feat(admin): add analytics dashboard and talent progress pages`.

### Task 7: Mobile profile and history

**Files:** Create `apps/mobile/lib/features/profile/{data/progress_repository.dart,data/models.dart,presentation/profile_page.dart,presentation/history_page.dart,presentation/activity_bars.dart}`, tests under `test/features/profile/`; modify `lib/app/router.dart`, `lib/app/app.dart`, `main.dart`, `home_page.dart`.

- [x] **Step 1:** Tests: repository parsing; profile shows stats, placement level, activity bars, logout; history paginates and filters, taps open exam result / conversation summary; responsive group (devices × scales) for both pages → FAIL.
- [x] **Step 2:** Implement → PASS; analyze/format. Commit `feat(mobile): add profile statistics and session history`.

### Task 8: Verification and docs

- [x] **Step 1:** Full suites (Rust fmt/clippy/test with 0 skipped, pytest + ruff, admin tsc/oxlint/vitest/build, flutter analyze/format/test).
- [x] **Step 2:** E2E on a throwaway database (role `tt_test_app`): seed default placement → talent does placement, practice, a conversation → `/v1/me/progress` and `/v1/me/history` reflect them → org admin reads `/v1/analytics/overview`, the talent's progress/history/exam/conversation → admin of another org gets 404 → drop the database.
- [x] **Step 3:** README/CLAUDE.md status, plan notes. Commit `docs: document M6 profile, history and dashboard`, push once, confirm CI.

## Implementation notes

- Tasks 2 and 3 landed in one commit (`feat(api): add progress statistics, unified history and
  analytics overview`): the analytics route lives in the same router, and its test
  (`analytics_overview_counts_own_talents`) is in `tests/progress.rs` rather than a separate
  `tests/analytics.rs`.
- `pronunciation_items` and `conversation_topics` have no `active` column, so the dashboard counts
  all visible rows for them; exam sets and interview questions count active rows only.
- Recent activity is ordered by event time (`at`), the history by id (both newest first).
- `PlacementState` gained `sqlx::Type` so stats can read `placement_tests.status` directly.
- Admin chart: plain MUI boxes (no chart library), categorical slots 1–3 of the default
  validated palette, legend + per-day tooltip + a visually hidden table for screen readers.
- Mobile profile/history live in `lib/features/profile/`; `ProgressRepository` is a new required
  argument of `TalentaTalkApp`. The data class for one history page is `HistoryFeed` (avoids a
  clash with the `HistoryPage` widget). Bug caught by the retry test: `setState` must not receive
  an arrow returning the new Future.
- E2E (throwaway database, role `tt_test_app`, fake LLM/STT, heuristic scorer): seeding twice
  creates one set; placement on the default set (10 answers) completes; 3 practice attempts and a
  spoken conversation show up in `/v1/me/progress` (today = 5 activities) and `/v1/me/history`;
  the org admin's overview, talent progress, filtered history, placement result and conversation
  report are correct; another organization's admin gets 404 on all four talent endpoints and an
  empty overview; talents get 403 on analytics. Database dropped afterwards.
