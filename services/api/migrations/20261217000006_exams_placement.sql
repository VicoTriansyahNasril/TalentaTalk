-- M4: exam sessions, their answers, and placement (pre-test) results.
--
-- A session snapshots its set (title, category) and the set's ordered items (sentence, IPA) when
-- it starts, so edits and deletes of the material never change a running or finished exam.
-- Answers are scored by the M3 pipeline: each answer points at a pronunciation attempt with
-- origin 'exam'. All three tables belong to one user in one organization; RLS admits only that
-- user, like pronunciation_attempts. Admin read access (M6) = an additional permissive policy.

ALTER TABLE pronunciation_attempts
    ADD COLUMN origin text NOT NULL DEFAULT 'practice' CHECK (origin IN ('practice', 'exam'));
CREATE INDEX pronunciation_attempts_origin_idx
    ON pronunciation_attempts (organization_id, user_id, origin, id DESC);

CREATE TABLE exam_sessions (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    exam_set_id      uuid REFERENCES exam_sets (id) ON DELETE SET NULL,
    purpose          text NOT NULL CHECK (purpose IN ('exam', 'placement')),
    title            text NOT NULL,
    category         text NOT NULL,
    status           text NOT NULL DEFAULT 'in_progress'
                     CHECK (status IN ('in_progress', 'scoring', 'completed')),
    item_count       int NOT NULL CHECK (item_count > 0),
    score            real CHECK (score BETWEEN 0 AND 100),
    level            text CHECK (level IN ('beginner', 'intermediate', 'advanced')),
    started_at       timestamptz NOT NULL DEFAULT now(),
    finished_at      timestamptz,
    completed_at     timestamptz,
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CHECK ((status = 'in_progress') = (finished_at IS NULL)),
    CHECK ((status = 'completed') = (completed_at IS NOT NULL))
);
CREATE INDEX exam_sessions_user_idx ON exam_sessions (organization_id, user_id, id DESC);
CREATE INDEX exam_sessions_set_idx ON exam_sessions (exam_set_id);
-- One running session per user and set: starting again resumes it.
CREATE UNIQUE INDEX exam_sessions_open_key
    ON exam_sessions (user_id, purpose, exam_set_id) WHERE status = 'in_progress';

CREATE TABLE exam_answers (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    session_id       uuid NOT NULL REFERENCES exam_sessions (id) ON DELETE CASCADE,
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    position         int NOT NULL CHECK (position > 0),
    exam_item_id     uuid REFERENCES exam_items (id) ON DELETE SET NULL,
    sentence         text NOT NULL,
    ipa              text NOT NULL,
    -- Newest recording for this position (re-recording replaces it).
    attempt_id       uuid REFERENCES pronunciation_attempts (id) ON DELETE SET NULL,
    answered_at      timestamptz,
    CONSTRAINT exam_answers_position_key UNIQUE (session_id, position)
);
CREATE INDEX exam_answers_attempt_idx ON exam_answers (attempt_id);
CREATE INDEX exam_answers_item_idx ON exam_answers (exam_item_id);
CREATE INDEX exam_answers_owner_idx ON exam_answers (organization_id, user_id);

-- Baseline per user: the newest completed row is the talent's current level.
CREATE TABLE placement_tests (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    session_id       uuid UNIQUE REFERENCES exam_sessions (id) ON DELETE CASCADE,
    status           text NOT NULL CHECK (status IN ('completed', 'skipped')),
    score            real CHECK (score BETWEEN 0 AND 100),
    level            text NOT NULL CHECK (level IN ('beginner', 'intermediate', 'advanced')),
    created_at       timestamptz NOT NULL DEFAULT now(),
    CHECK ((status = 'skipped') = (session_id IS NULL))
);
CREATE INDEX placement_tests_user_idx ON placement_tests (organization_id, user_id, id DESC);

DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['exam_sessions', 'exam_answers', 'placement_tests'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format(
            'CREATE POLICY %I ON %I
               USING (organization_id = app_org_id() AND user_id = app_user_id())
               WITH CHECK (organization_id = app_org_id() AND user_id = app_user_id())',
            t || '_own', t);
    END LOOP;
END $$;
