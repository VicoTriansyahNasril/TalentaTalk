-- M2: learning materials. organization_id NULL = global (platform-owned) content that every
-- organization can read; otherwise the row belongs to one organization.
--
-- RLS: reads admit global + own organization (+ the platform role); writes admit only the own
-- organization or the platform role, so global content is never writable by an org admin.
-- Ordered lists (exam items per set, interview questions per owner) keep dense positions 1..n;
-- the API serializes list mutations with a transaction-scoped advisory lock and permutes
-- positions in one statement, which the DEFERRABLE unique constraints allow.

CREATE TABLE pronunciation_items (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    kind             text NOT NULL CHECK (kind IN ('phoneme', 'word', 'sentence')),
    -- Phoneme category (e.g. "æ") or contrast pair (e.g. "i-ɪ").
    category         text NOT NULL CHECK (length(category) BETWEEN 1 AND 50),
    text             text NOT NULL CHECK (length(text) BETWEEN 1 AND 500),
    ipa              text NOT NULL CHECK (length(ipa) BETWEEN 1 AND 500),
    meaning          text CHECK (length(meaning) <= 200),
    definition       text CHECK (length(definition) <= 1000),
    difficulty       text NOT NULL DEFAULT 'medium' CHECK (difficulty IN ('easy', 'medium', 'hard')),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX pronunciation_items_text_key
    ON pronunciation_items (organization_id, kind, lower(text)) NULLS NOT DISTINCT;
CREATE INDEX pronunciation_items_filter_idx
    ON pronunciation_items (organization_id, kind, category, id);

CREATE TABLE exam_sets (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    category         text NOT NULL CHECK (length(category) BETWEEN 1 AND 50),
    title            text NOT NULL CHECK (length(title) BETWEEN 1 AND 150),
    active           boolean NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX exam_sets_org_idx ON exam_sets (organization_id, id);

CREATE TABLE exam_items (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    exam_set_id      uuid NOT NULL REFERENCES exam_sets (id) ON DELETE CASCADE,
    -- Always equal to the set's organization (set by trigger); denormalized for RLS.
    organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    sentence         text NOT NULL CHECK (length(sentence) BETWEEN 1 AND 500),
    ipa              text NOT NULL CHECK (length(ipa) BETWEEN 1 AND 500),
    position         int NOT NULL CHECK (position > 0),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT exam_items_position_key UNIQUE (exam_set_id, position) DEFERRABLE INITIALLY IMMEDIATE
);
CREATE INDEX exam_items_org_idx ON exam_items (organization_id);

CREATE FUNCTION exam_items_inherit_org() RETURNS trigger LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF NEW.exam_set_id IS DISTINCT FROM OLD.exam_set_id
           OR NEW.organization_id IS DISTINCT FROM OLD.organization_id THEN
            RAISE EXCEPTION 'exam item cannot move between sets or organizations';
        END IF;
        RETURN NEW;
    END IF;
    -- Runs with the caller's RLS visibility: an invisible (foreign) set yields NULL, which the
    -- insert policy then rejects for org callers.
    NEW.organization_id := (SELECT s.organization_id FROM exam_sets s WHERE s.id = NEW.exam_set_id);
    RETURN NEW;
END
$$;
CREATE TRIGGER exam_items_inherit_org BEFORE INSERT OR UPDATE ON exam_items
    FOR EACH ROW EXECUTE FUNCTION exam_items_inherit_org();

CREATE TABLE conversation_topics (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    title            text NOT NULL CHECK (length(title) BETWEEN 1 AND 150),
    description      text CHECK (length(description) <= 2000),
    level            text NOT NULL CHECK (level IN ('beginner', 'intermediate', 'advanced')),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX conversation_topics_org_idx ON conversation_topics (organization_id, level, id);

CREATE TABLE interview_questions (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    question         text NOT NULL CHECK (length(question) BETWEEN 1 AND 1000),
    position_tag     text CHECK (length(position_tag) <= 50),
    active           boolean NOT NULL DEFAULT true,
    position         int NOT NULL CHECK (position > 0),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    -- One ordered list per organization plus one global list (NULLS NOT DISTINCT).
    CONSTRAINT interview_questions_position_key
        UNIQUE NULLS NOT DISTINCT (organization_id, position) DEFERRABLE INITIALLY IMMEDIATE
);

-- Row-level security: same shape for every materials table.
DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['pronunciation_items', 'exam_sets', 'exam_items',
                             'conversation_topics', 'interview_questions']
    LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format(
            'CREATE POLICY %I ON %I FOR SELECT
               USING (organization_id IS NULL OR organization_id = app_org_id() OR app_is_platform())',
            t || '_read', t);
        EXECUTE format(
            'CREATE POLICY %I ON %I FOR INSERT
               WITH CHECK (organization_id = app_org_id() OR app_is_platform())',
            t || '_insert', t);
        EXECUTE format(
            'CREATE POLICY %I ON %I FOR UPDATE
               USING (organization_id = app_org_id() OR app_is_platform())
               WITH CHECK (organization_id = app_org_id() OR app_is_platform())',
            t || '_update', t);
        EXECUTE format(
            'CREATE POLICY %I ON %I FOR DELETE
               USING (organization_id = app_org_id() OR app_is_platform())',
            t || '_delete', t);
    END LOOP;
END
$$;
