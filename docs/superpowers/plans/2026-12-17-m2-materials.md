# M2 Materi — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Learning content end to end: pronunciation items (phoneme/word/sentence), exam sets with ordered exam items, conversation topics and ordered interview questions — CRUD, active toggles, atomic reordering and Excel/CSV bulk import with templates in the API and the React admin, plus read-only catalog endpoints that the mobile app will use from M3.

**Architecture:** Four new tables, each with a nullable `organization_id`: `NULL` = global (platform-owned) content, readable by every organization; otherwise owned by one organization. RLS reads admit `organization_id IS NULL OR organization_id = app_org_id() OR app_is_platform()`; writes admit only `organization_id = app_org_id() OR app_is_platform()`, so an org admin can never modify global content even if the API had a bug. Handlers resolve an **owner scope** from the JWT: org admin → `Org(oid)` through `db::scoped`; platform admin → `Global` through `db::platform` (audited path). Every admin write writes an `audit_logs` row in the same transaction. Ordered lists (exam items of a set, interview questions of an owner) keep a dense `position` 1..n: every mutation of a list first takes a transaction-scoped advisory lock keyed on that list, and `UNIQUE (list, position) DEFERRABLE` lets a single `UPDATE … FROM unnest(ids) WITH ORDINALITY` permute positions. Reorder requests carry the full id list; a list that no longer matches the current members is rejected with 409 (stale client).

**Tech Stack:** Same as M1 (Rust Axum 0.8 / SQLx 0.9 / calamine / rust_xlsxwriter; React 19 + MUI 9 + TanStack Query + RHF/Zod + openapi-fetch). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-17-talentatalk-design.md` (§5.2 materi global vs organisasi, §6.1 `pronunciation_items`, `exam_sets`/`exam_items`, `conversation_topics`, `interview_questions`, §6.2 admin "CRUD materi … dengan pengurutan dan aktif/nonaktif, plus impor massal dengan template", §7, §8 M2).

## Global Constraints

- Everything from M1 still holds (UUIDv7, `timestamptz`, problem+json, 422 `errors[]`, cursor pagination `?cursor&limit` newest first, Indonesian UI copy, English code/commits, no AI attribution).
- Ownership: `organization_id NULL` = global. Org admins manage only their own organization's rows and *see* global rows read-only (`scope` = `global|organization` in responses). Platform admins manage only global rows, always through `db::platform` + `db::audit`. Talents never write.
- Another organization's id, or a global id in an org-admin write → **404, never 403**.
- Enumerations are `text` + `CHECK` (additive changes stay cheap): `kind ∈ phoneme|word|sentence`, `difficulty ∈ easy|medium|hard`, `level ∈ beginner|intermediate|advanced`.
- Validation (trimmed): `text` 1–500, `ipa` 1–500 (IPA must be non-empty; auto-fill from G2P is out of scope until the AI service exists), `category` 1–50, `meaning` ≤ 200, `definition` ≤ 1000, exam `title` 1–150, exam `category` 1–50, `sentence` 1–500, topic `title` 1–150, `description` ≤ 2000, `question` 1–1000, `position_tag` ≤ 50.
- Duplicate pronunciation text per owner and kind (case-insensitive) → 409 on create/update, row error on import.
- Ordered lists: positions are dense 1..n per list, never duplicated or gapped. Create appends, delete compacts, reorder takes the complete id list (`PUT …/order { ids }`); a list with missing/extra/duplicate ids → 409 "Urutan sudah berubah, muat ulang".
- Imports: the M1 rules (`.xlsx`/`.csv`, ≤ 5 MB, ≤ 1000 rows, header row 1, BOM stripped, blank rows skipped, case-insensitive headers, row-level 422 report, nothing inserted on any error).
- Indexes on every FK and on every filter column used by list endpoints.

## Review Focus

1. Org admin of A cannot read, update, delete or reorder B's content, and cannot update or delete global content: all 404 (API test `cross_org_and_global_writes_are_not_found`); RLS alone also blocks it (`tests/rls.rs::materials_rls_isolation`).
2. Global content is visible to every organization's admins and talents but only writable by a platform admin, and those writes are audited (API tests `global_items_visible_to_all_orgs_writable_only_by_platform`, `platform_material_writes_are_audited`).
3. Concurrent appends to one exam set and a reorder racing an append never produce duplicate or gapped positions; a stale reorder is a 409 (API tests `concurrent_appends_keep_dense_positions`, `stale_reorder_is_conflict`, `reorder_is_atomic_permutation`).
4. Import edge cases: BOM, blank rows, wrong headers, invalid kind/difficulty, empty IPA, duplicates within the file and against existing rows → one 422 report, nothing inserted (unit tests in `materials/import.rs`, API tests in `tests/materials_import.rs`).
5. Talent catalog shows only active exam sets/questions and own-org + global content (API test `catalog_shows_global_and_own_org_only`).

---

### Task 1: Materials migration and RLS

**Files:**
- Create: `services/api/migrations/20261217000004_materials.sql`
- Modify: `services/api/tests/rls.rs`

**Interfaces:**
- Produces tables (all with `id uuid PK DEFAULT uuidv7()`, `organization_id uuid NULL REFERENCES organizations ON DELETE CASCADE`, `created_at`, `updated_at`):
  - `pronunciation_items(kind, category, text, ipa, meaning, definition, difficulty)`; unique index `(organization_id, kind, lower(text)) NULLS NOT DISTINCT`; index `(organization_id, kind, category, id)`.
  - `exam_sets(category, title, active bool default true)`; index `(organization_id, id)`.
  - `exam_items(exam_set_id uuid NOT NULL REFERENCES exam_sets ON DELETE CASCADE, organization_id, sentence, ipa, position int > 0)`; constraint `UNIQUE (exam_set_id, position) DEFERRABLE INITIALLY IMMEDIATE`; index `(organization_id)`. A trigger copies `organization_id` from the parent set on insert (and rejects changing `exam_set_id`), so an item can never be owned differently from its set.
  - `conversation_topics(title, description, level)`; index `(organization_id, id)`.
  - `interview_questions(question, position_tag, active bool default true, position int > 0)`; constraint `UNIQUE NULLS NOT DISTINCT (organization_id, position) DEFERRABLE INITIALLY IMMEDIATE`.
- RLS on all five: `FOR SELECT USING (organization_id IS NULL OR organization_id = app_org_id() OR app_is_platform())`; `FOR INSERT WITH CHECK (organization_id = app_org_id() OR app_is_platform())`; `FOR UPDATE USING/WITH CHECK` and `FOR DELETE USING` the same write predicate.
- Privileges come from M1's `ALTER DEFAULT PRIVILEGES` (new tables are granted to `app_runtime`/`app_platform` automatically).

- [ ] **Step 1:** Write `tests/rls.rs::materials_rls_isolation`: seed (as owner) one global row and one row each for orgs A and B in every table. Under `app.org_id = A`: each table shows global + A (2 rows); `UPDATE`/`DELETE` of the global and B rows affect 0 rows; inserting with `organization_id = B` or `NULL` fails with an RLS violation. Under `app_platform`: all 3 rows visible and the global row is updatable.
- [ ] **Step 2:** Run `cargo test --test rls`. Expected: FAIL (tables missing).
- [ ] **Step 3:** Write the migration.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5:** Commit `feat(api): add materials schema with global/org row-level security`.

### Task 2: Shared sheet reader and owner scope

**Files:**
- Create: `src/sheet.rs` (cells from csv/xlsx, header lookup, `RowError`, `ImportResult`, `ImportReport`, `report()`, `read_upload(multipart)`), `src/materials/mod.rs` (scope + ordering helpers)
- Modify: `src/talents/import.rs` (use `sheet`), `src/lib.rs`, `src/openapi.rs`

**Interfaces:**
- `sheet::read_cells(bytes, filename) -> Result<Vec<Vec<String>>, RowError>`; `sheet::Header::find(&cells, &[(&field, &[aliases])]) -> Result<(header_row_idx, Vec<usize>), Vec<RowError>>`; `sheet::read_upload(Multipart) -> Result<Option<(String, Vec<u8>)>, ApiError>` (enforces 5 MB → 413). `RowError`, `ImportResult { created }`, `ImportReport` keep their M1 schema names.
- `materials::Owner = Option<Uuid>` (`None` = global) and `materials::Ctx { tx, owner, actor }` from `materials::begin(&state, &auth) -> Result<Ctx, ApiError>`: org admin → `db::scoped`, platform admin → `db::platform`, others → 403.
- `Ctx::audit(action, target_type, target_id, metadata)`.
- `materials::lock_list(tx, list: &str, key: Option<Uuid>)` = `pg_advisory_xact_lock(hashtextextended(list || ':' || coalesce(key::text,'global'), 0))`.
- `materials::reorder(tx, table, list_filter, ids) -> Result<(), ApiError>` validates the id set and permutes positions in one statement.
- `Scope { Global, Organization }` (serde snake_case) computed from `organization_id`.

- [ ] **Step 1:** Move M1's import unit tests' helpers; add `sheet::tests::{finds_header_aliases_case_insensitively, reports_missing_columns_by_name}`.
- [ ] **Step 2:** FAIL → implement → `cargo test` (all M1 tests stay green).
- [ ] **Step 3:** Commit `refactor(api): extract shared spreadsheet reader for imports`.

### Task 3: Pronunciation items API

**Files:**
- Create: `src/materials/pronunciation.rs`, `tests/materials.rs`, `tests/common` helper `material_admins()`
- Modify: `src/lib.rs`, `src/openapi.rs`

**Interfaces:**
- `PronunciationItem { id, scope, kind, category, text, ipa, meaning?, definition?, difficulty, created_at, updated_at }`.
- `GET /v1/pronunciation-items?kind&category&scope&q&cursor&limit` → `Page<PronunciationItem>` (org admin: own + global, `scope` narrows; platform: global only). `q` ILIKE on text/ipa/meaning.
- `POST /v1/pronunciation-items` `{kind, category, text, ipa, meaning?, definition?, difficulty?=medium}` → 201.
- `GET|PATCH|DELETE /v1/pronunciation-items/{id}` → 200/200/204 (writes only on own scope, else 404).
- Audit actions `pronunciation_item.{created,updated,deleted}`.

- [ ] **Step 1:** Tests: `org_admin_crud_pronunciation_item`, `list_filters_by_kind_category_and_scope`, `validation_requires_ipa_and_known_kind`, `duplicate_text_is_409`, `global_items_visible_to_all_orgs_writable_only_by_platform`, `cross_org_and_global_writes_are_not_found`, `talent_cannot_manage_materials` (403), `platform_material_writes_are_audited`.
- [ ] **Step 2:** FAIL → implement → PASS (`cargo test --test materials`).
- [ ] **Step 3:** Commit `feat(api): add pronunciation item management`.

### Task 4: Exam sets, ordered exam items

**Files:**
- Create: `src/materials/exams.rs`, `tests/exams.rs`

**Interfaces:**
- `ExamSet { id, scope, category, title, active, item_count, created_at }`, `ExamSetDetail { …ExamSet, items: Vec<ExamItem> }`, `ExamItem { id, sentence, ipa, position }`.
- `GET /v1/exam-sets?q&scope&cursor&limit`, `POST /v1/exam-sets {category, title, active?}`, `GET|PATCH|DELETE /v1/exam-sets/{id}` (PATCH accepts `active` for the toggle).
- `POST /v1/exam-sets/{id}/items {sentence, ipa}` → 201 `ExamItem` (appended), `PATCH|DELETE /v1/exam-sets/{id}/items/{item_id}` (delete compacts), `PUT /v1/exam-sets/{id}/items/order {ids}` → 200 `ExamSetDetail`.
- Every item mutation: verify the set is writable (404 otherwise), `lock_list("exam_items", set_id)`, mutate, audit.

- [ ] **Step 1:** Tests: `exam_set_crud_and_toggle`, `items_append_delete_compact`, `reorder_is_atomic_permutation`, `stale_reorder_is_conflict` (missing, extra, duplicate ids), `concurrent_appends_keep_dense_positions` (20 parallel appends → positions 1..20), `reorder_racing_append_never_gaps` (parallel reorder + append; afterwards positions are 1..n and the reorder either applied or got 409), `cross_org_exam_set_is_not_found`.
- [ ] **Step 2:** FAIL → implement → PASS.
- [ ] **Step 3:** Commit `feat(api): add exam sets with atomically ordered items`.

### Task 5: Conversation topics and interview questions

**Files:**
- Create: `src/materials/topics.rs`, `src/materials/interview.rs`, `tests/conversation_materials.rs`

**Interfaces:**
- `ConversationTopic { id, scope, title, description?, level, created_at }`; `GET /v1/conversation-topics?level&scope&q&cursor&limit`, `POST`, `GET|PATCH|DELETE /{id}`.
- `InterviewQuestion { id, scope, question, position_tag?, active, position }`; `GET /v1/interview-questions?scope` → `Vec<InterviewQuestion>` ordered by position (one owner's list: org admin defaults to `organization`, `scope=global` shows the read-only global list; platform: global); `POST` (appended), `PATCH|DELETE /{id}` (delete compacts), `PUT /v1/interview-questions/order {ids}` (the caller's own list).

- [ ] **Step 1:** Tests: `topic_crud_and_level_filter`, `interview_questions_append_toggle_reorder`, `interview_reorder_stale_is_conflict`, `org_and_global_question_lists_are_independent`, `cross_org_question_is_not_found`.
- [ ] **Step 2:** FAIL → implement → PASS.
- [ ] **Step 3:** Commit `feat(api): add conversation topics and ordered interview questions`.

### Task 6: Material imports and templates

**Files:**
- Create: `src/materials/import.rs`, `tests/materials_import.rs`

**Interfaces:**
- `GET /v1/pronunciation-items/import/template` (columns `kind, category, text, ipa, meaning, definition, difficulty`, one example per kind) and `POST /v1/pronunciation-items/import`.
- `GET /v1/exam-sets/import/template` (`sentence, ipa`) and `POST /v1/exam-sets/{id}/items/import` (appended in file order after the current last position).
- `GET /v1/interview-questions/import/template` (`question, position_tag, active`) and `POST /v1/interview-questions/import` (appended).
- Responses as M1: 200 `ImportResult`, 422 `ImportReport`, 413. Existing-duplicate check for pronunciation runs inside the owner's visibility (same owner + kind + lower(text)).
- Pure parsers: `parse_pronunciation`, `parse_exam_items`, `parse_questions` → `Result<Parsed<T>, Vec<RowError>>`.

- [ ] **Step 1:** Unit tests: `pronunciation_csv_with_bom_and_blank_rows`, `pronunciation_rejects_missing_headers`, `pronunciation_reports_bad_kind_difficulty_and_empty_ipa`, `pronunciation_reports_duplicates_within_file`, `questions_parse_active_flags`, `templates_round_trip_through_parsers`.
- [ ] **Step 2:** Integration tests: `import_pronunciation_xlsx_creates_items`, `import_with_existing_text_reports_row_and_inserts_nothing`, `import_exam_items_appends_in_file_order`, `import_questions_appends_after_existing`, `platform_import_creates_global_items`, `material_templates_download`.
- [ ] **Step 3:** FAIL → implement → PASS.
- [ ] **Step 4:** Commit `feat(api): add material imports with templates and row-level reports`.

### Task 7: Talent catalog (read-only)

**Files:**
- Create: `src/catalog.rs`, `tests/catalog.rs`

**Interfaces:**
- Any authenticated user (talent, org admin, platform admin) via `db::scoped` — RLS yields own org + global.
- `GET /v1/catalog/pronunciation/categories?kind` → `Vec<CategorySummary { kind, category, item_count }>` (sorted by kind, category).
- `GET /v1/catalog/pronunciation?kind&category&cursor&limit` → `Page<PronunciationItem>` (oldest first: `id > cursor`).
- `GET /v1/catalog/exam-sets` → `Vec<ExamSet>` active sets with ≥ 1 item; `GET /v1/catalog/exam-sets/{id}` → `ExamSetDetail` (404 when inactive or foreign).
- `GET /v1/catalog/conversation-topics?level` → `Vec<ConversationTopic>`.

- [ ] **Step 1:** Tests: `catalog_shows_global_and_own_org_only`, `catalog_hides_inactive_and_empty_exam_sets`, `catalog_categories_count_items`, `catalog_paginates_oldest_first`.
- [ ] **Step 2:** FAIL → implement → PASS.
- [ ] **Step 3:** Commit `feat(api): add read-only material catalog for talents`.

### Task 8: Contract regeneration

**Files:**
- Modify: `contracts/openapi.json`, `apps/admin/src/api/schema.d.ts`

- [ ] **Step 1:** `just gen-api` (or the two underlying commands). Expected: diff only in those two files.
- [ ] **Step 2:** `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` with test env vars. Expected: all pass.
- [ ] **Step 3:** Commit `chore: regenerate API contract for materials`, push.

### Task 9: Admin: materials pages

**Files:**
- Create: `src/components/ImportDialog.tsx` (generic; talents dialog becomes a thin wrapper), `src/components/ScopeChip.tsx`, `src/features/materials/{api.ts, PronunciationPage.tsx, PronunciationDialog.tsx, ExamSetsPage.tsx, ExamSetDialog.tsx, ExamSetDetailPage.tsx, ExamItemDialog.tsx, TopicsPage.tsx, TopicDialog.tsx, InterviewQuestionsPage.tsx, InterviewQuestionDialog.tsx, reorder.ts}` and tests `{PronunciationPage.test.tsx, ExamSetDetailPage.test.tsx, InterviewQuestionsPage.test.tsx, TopicsPage.test.tsx}`
- Modify: `src/app/router.tsx`, `src/app/Layout.tsx` (nav "Materi Pengucapan", "Set Ujian", "Topik Percakapan", "Pertanyaan Wawancara" for org and platform admins), `src/features/talents/ImportDialog.tsx`

**Interfaces:**
- Hooks per resource (`usePronunciationItems(filters)` infinite query, `useExamSets`, `useExamSet(id)`, `useTopics`, `useInterviewQuestions(scope)`, create/update/delete mutations, `useReorderExamItems`, `useReorderQuestions` with optimistic update and rollback + refetch on 409).
- `moveItem(ids, index, delta) -> string[]` pure helper (unit tested).
- Global rows show a "Global" chip and no edit/delete/reorder controls for org admins.

- [ ] **Step 1:** Tests:
  - `PronunciationPage`: `lists items and filters by kind` (request has `kind=word`), `create dialog requires IPA`, `global items are read-only for org admins`, `import shows row errors table`.
  - `ExamSetDetailPage`: `moves an item down and sends the full order`, `toggles active`, `stale order shows conflict message and refetches`.
  - `InterviewQuestionsPage`: `reorders and toggles active`.
  - `TopicsPage`: `creates a topic with level`.
  - `reorder.test.ts`: `moveItem swaps neighbours and clamps at edges`.
- [ ] **Step 2:** FAIL → implement → PASS (`npm test`), then `npm run lint && npm run typecheck && npm run build`.
- [ ] **Step 3:** Commit `feat(admin): add pronunciation, exam, topic and interview material pages`, push.

### Task 10: Docs and end-to-end verification

**Files:**
- Modify: `README.md`, `CLAUDE.md` (M2 done, ownership rules, ordering approach)

- [ ] **Step 1:** E2E: compose up (inline env) → run API (runtime role + migration URL) → seed platform admin → curl: platform admin creates a global word; org admin sees it read-only, creates own items, imports a CSV, creates an exam set, appends items, reorders; talent reads the catalog. Admin `npm run build`.
- [ ] **Step 2:** Commit `docs: document M2 materials, ownership and ordering`, push, confirm CI is green.

## Out of scope (M3+)

Pronunciation scoring, the AI service, IPA auto-fill (G2P), attempts, exam sessions, conversations, per-position interview flows. Flutter browse screens are deferred to M3, where they are built together with the practice flow that consumes `/v1/catalog/*`.
